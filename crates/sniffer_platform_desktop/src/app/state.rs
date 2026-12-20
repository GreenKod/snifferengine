use sniffer_core::dev_log;
use sniffer_core::physics::ScrollPhysics;
use sniffer_core::ui::data_map::DataMap;
use sniffer_core::ui::event::EventBus;
use sniffer_core::ui::style_map::StyleMap;
use sniffer_core::{Action, Point};
use sniffer_pkg::PackageRegistry;
use sniffer_plugin::registry::PluginRegistry;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};

pub struct KineticScroll {
    pub sv_id: u64,
    pub velocity_x: f32,
    pub velocity_y: f32,
}

#[derive(Default)]
pub struct FrameInputState {
    pub clicked_pos: Option<Point>,
    pub mouse_released: bool,
    pub mouse_moved: bool,
    pub scroll_events: Vec<(f32, f32)>,
    pub drag_events: Vec<(f32, f32)>,
}

#[allow(clippy::struct_excessive_bools)]
pub struct AppState {
    pub running: bool,
    pub window_focused: bool,
    pub is_mouse_down: bool,
    pub is_shift_down: bool,
    pub focused_input_id: Option<String>,
    pub last_mouse_pos: Point,
    pub mouse_down_pos: Option<Point>,
    pub total_drag_dist: f32,
    pub hovered_btn: Option<u64>,
    pub active_scrollview_drag: Option<u64>,
    pub active_scrollview_start_y: f32,
    pub last_drag_delta: (f32, f32),
    pub kinetic_scrolls: Vec<KineticScroll>,
    pub scroll_physics: HashMap<u64, ScrollPhysics>,
    pub scroll_coordinator: sniffer_core::physics::ScrollTickCoordinator,
    pub drag_history: VecDeque<(f32, f32, std::time::Instant)>,

    pub event_bus: EventBus,
    pub style_map: StyleMap,
    pub data_map: DataMap,
    pub action_queue: Arc<Mutex<Vec<Action>>>,
    pub plugin_registry: PluginRegistry,
    pub pkg_registry: Arc<RwLock<PackageRegistry>>,
    pub transition_manager: sniffer_core::anim::TransitionManager,
    pub cached_root_element: Arc<sniffer_core::types::Element>,
    pub cached_layout: Option<Arc<sniffer_core::layout::LayoutNode>>,
    pub last_ui_version: u64,
    pub layout_dirty: bool,
    pub cached_screen_size: (f32, f32),
    pub last_indicator_page: Option<f32>,
    #[cfg(feature = "devkit")]
    pub profiler: Arc<Mutex<sniffer_core::profiler::FrameProfiler>>,
}

#[must_use]
pub fn detect_desktop_theme() -> sniffer_core::vault::SystemTheme {
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        if let Ok(output) = Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if text.contains("0x1") {
                return sniffer_core::vault::SystemTheme::light();
            } else if text.contains("0x0") {
                return sniffer_core::vault::SystemTheme::dark();
            }
        }
    }
    sniffer_core::vault::SystemTheme::dark()
}

impl AppState {
    #[must_use]
    pub fn has_active_animation(&self) -> bool {
        self.is_mouse_down
            || self.active_scrollview_drag.is_some()
            || !self.kinetic_scrolls.is_empty()
            || self.transition_manager.is_animating()
            || self
                .scroll_physics
                .values()
                .any(sniffer_core::physics::ScrollPhysics::is_animating)
            || !self.event_bus.is_empty()
            || self.action_queue.lock().is_ok_and(|q| !q.is_empty())
    }

    #[must_use]
    pub fn new() -> Self {
        let mut plugin_registry = PluginRegistry::default();
        let action_queue = Arc::new(Mutex::new(Vec::new()));

        let theme = detect_desktop_theme();
        let _ = plugin_registry
            .vault()
            .set_json("system.theme", &theme, "system");

        if let Ok(apps) = crate::get_application_list() {
            let _ = plugin_registry
                .vault()
                .set_json("system.apps", &apps, "system");
        }

        let candidates = [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|dir| dir.join(".plugins"))),
            std::env::current_exe().ok().and_then(|p| {
                p.parent()
                    .and_then(|d| d.parent())
                    .map(|dir| dir.join(".plugins"))
            }),
            option_env!("CARGO_MANIFEST_DIR").map(|dir| std::path::Path::new(dir).join(".plugins")),
            Some(std::path::PathBuf::from(".plugins")),
        ];

        let plugins_dir = candidates
            .into_iter()
            .flatten()
            .find(|p| p.exists())
            .unwrap_or_else(|| std::path::PathBuf::from(".plugins"));

        dev_log!("Using plugins directory: {}", plugins_dir.display());

        plugin_registry
            .vault()
            .set_cache_dir(plugins_dir.join(obfstr::obfstr!(".cache")));

        #[cfg(feature = "devkit")]
        let profiler = Arc::new(Mutex::new(sniffer_core::profiler::FrameProfiler::new(120)));

        let perf_pkg = Arc::new(pkg_perfmon::PerfMonitorPackage::new());
        #[cfg(feature = "devkit")]
        perf_pkg.set_profiler(Arc::clone(&profiler));

        let mut pkg_reg = PackageRegistry::new(plugin_registry.vault());
        pkg_reg.register_service(perf_pkg);
        pkg_reg.register_widget(Arc::new(pkg_scroll::ScrollViewPackage::new()));

        #[cfg(feature = "dynamic-packages")]
        {
            if let Some(root) = dynamic_packages_root() {
                if root.is_dir() {
                    match sniffer_pkg::PackageDiscovery::load_all_from_dir(&root, &mut pkg_reg) {
                        Ok(loaded) => dev_log!(
                            "Dynamic package discovery: loaded {loaded} service(s) from {}",
                            root.display()
                        ),
                        Err(e) => dev_log!(
                            "Dynamic package discovery failed for {}: {e}",
                            root.display()
                        ),
                    }
                } else {
                    dev_log!("Dynamic packages root does not exist: {}", root.display());
                }
            }
        }

        let pkg_registry = Arc::new(RwLock::new(pkg_reg));
        plugin_registry.set_pkg_registry(Arc::clone(&pkg_registry));

        sniffer_plugin::PluginLoader::new(&plugins_dir)
            .register_all(&mut plugin_registry, &action_queue);

        let empty_root = Arc::new(sniffer_core::types::Element::Container {
            id: None,
            style: sniffer_core::style::Style::default(),
            children: vec![],
        });

        Self {
            running: true,
            window_focused: true,
            is_mouse_down: false,
            is_shift_down: false,
            focused_input_id: None,
            last_mouse_pos: Point::new(-9999.0, -9999.0),
            mouse_down_pos: None,
            total_drag_dist: 0.0,
            hovered_btn: None,
            active_scrollview_drag: None,
            active_scrollview_start_y: 0.0,
            last_drag_delta: (0.0, 0.0),
            kinetic_scrolls: Vec::new(),
            scroll_physics: HashMap::new(),
            scroll_coordinator: sniffer_core::physics::ScrollTickCoordinator::default(),
            drag_history: VecDeque::new(),

            event_bus: EventBus::default(),
            style_map: StyleMap::default(),
            data_map: DataMap::default(),
            action_queue,
            plugin_registry,
            pkg_registry,
            transition_manager: sniffer_core::anim::TransitionManager::default(),
            cached_root_element: empty_root,
            cached_layout: None,
            last_ui_version: 0,
            layout_dirty: true,
            cached_screen_size: (0.0, 0.0),
            last_indicator_page: None,
            #[cfg(feature = "devkit")]
            profiler,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Root directory for C ABI v1 service packages on desktop.
///
/// Explicit by design: the engine never scans arbitrary paths. Set
/// `SNIFFER_PACKAGES_DIR` to a directory whose subdirectories contain a
/// `PackageManifest.toml` and the matching shared library.
#[cfg(feature = "dynamic-packages")]
fn dynamic_packages_root() -> Option<std::path::PathBuf> {
    std::env::var_os("SNIFFER_PACKAGES_DIR").map(std::path::PathBuf::from)
}
