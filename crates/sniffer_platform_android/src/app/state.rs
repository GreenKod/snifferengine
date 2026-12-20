use super::physics_sync::ScrollPhysics;
use android_activity::AndroidApp;
use sniffer_core::ui::data_map::DataMap;
use sniffer_core::ui::event::EventBus;
use sniffer_core::ui::style_map::StyleMap;
use sniffer_core::{Action, Point};
use sniffer_pkg::{MemoryTrimLevel, PackageRegistry};
use sniffer_plugin::registry::PluginRegistry;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, RwLock};

pub struct KineticScroll {
    pub sv_id: u64,
    pub velocity_x: f32,
    pub velocity_y: f32,
}

pub use crate::input::gestures::GestureAxis;

/// Tracks touch interactions, active dragging, and gesture disambiguation.
pub struct InputState {
    pub gesture_axis: GestureAxis,
    pub touch_start_pos: Point,
    pub last_touch_pos: Point,
    pub hovered_btn: Option<u64>,
    pub active_scrollview_drag: Option<u64>,
    pub active_scrollview_start_y: f32,
    pub last_drag_delta: (f32, f32),
    pub drag_history: VecDeque<(f32, f32, std::time::Instant)>,
    pub total_touch_drag_distance: f32,
}

/// Manages active kinetic momentum and ScrollView spring/snap physics.
pub struct PhysicsState {
    pub kinetic_scrolls: Vec<KineticScroll>,
    pub scroll_physics: std::collections::HashMap<u64, ScrollPhysics>,
    pub scroll_coordinator: sniffer_core::physics::ScrollTickCoordinator,
    pub cached_max_scroll: std::collections::HashMap<u64, f32>,
    pub last_indicator_page: Option<f32>,
}

/// Caches layout trees, display metrics, safe-area insets, and virtualized pages.
pub struct LayoutCacheState {
    pub cached_safe_area: (f32, f32),
    pub system_insets: sniffer_core::math::EdgeInsets,
    pub cached_density: (f32, f32),
    pub cached_screen_size: (f32, f32),
    pub cached_layout: Option<Arc<sniffer_core::layout::LayoutNode>>,
    pub cached_root_element: Arc<sniffer_core::types::Element>,
    pub layout_dirty: bool,
    pub last_ui_version: u64,
    pub virtual_page_manager: sniffer_core::virtualization::VirtualPageManager,
    pub memory_pressure_pending: bool,
}

impl LayoutCacheState {
    /// Safe system bottom navigation / gesture exclusion height in physical pixels.
    #[must_use]
    pub fn bottom_nav_inset(&self) -> f32 {
        let density = self.cached_density.0.max(1.0);
        self.system_insets
            .bottom
            .max(self.cached_safe_area.1)
            .max(48.0 * density)
    }

    /// Determines whether a Y coordinate falls within the Android bottom gesture exclusion zone.
    #[must_use]
    pub fn is_in_bottom_system_nav(&self, y: f32) -> bool {
        let screen_h = self.cached_screen_size.1;
        screen_h > 0.0 && y >= (screen_h - self.bottom_nav_inset())
    }
}

/// Houses the plugin engine, package registry, animations, and IPC communication buses.
pub struct RuntimeServices {
    pub event_bus: EventBus,
    pub style_map: StyleMap,
    pub data_map: DataMap,
    pub action_queue: Arc<Mutex<Vec<Action>>>,
    pub plugin_registry: PluginRegistry,
    pub pkg_registry: Arc<RwLock<PackageRegistry>>,
    pub transition_manager: sniffer_core::anim::TransitionManager,
    pub cached_transition_snapshot: Arc<sniffer_core::anim::TransitionManager>,
    pub transition_dirty: bool,
}

/// Controls thread lifecycle, idle detection, frame pacing, and telemetry profiling.
pub struct EnginePacingState {
    pub running: bool,
    pub render_state_version: u64,
    pub profiler: Arc<Mutex<sniffer_core::profiler::FrameProfiler>>,
    pub idle_detector: crate::idle::IdleDetector,
    pub refresh_rate: f32,
    pub last_interaction_time: std::time::Instant,
    pub last_tick_time: std::time::Instant,
}

pub struct AppState {
    pub input: InputState,
    pub physics: PhysicsState,
    pub layout: LayoutCacheState,
    pub runtime: RuntimeServices,
    pub pacing: EnginePacingState,
}

impl AppState {
    #[must_use]
    pub fn new(app: &AndroidApp) -> Self {
        let mut plugin_registry = PluginRegistry::default();
        let action_queue = Arc::new(Mutex::new(Vec::new()));

        // Persist plugin-scoped vault data (onboarding state, preferences, ...)
        // in the app's private storage so it survives restarts. Without a cache
        // dir the vault stays in memory and every launch starts from scratch.
        if let Some(files_dir) = crate::jni::bridge::get_files_dir() {
            let vault_dir = files_dir.join("vault");
            let _ = std::fs::create_dir_all(&vault_dir);
            plugin_registry.vault().set_cache_dir(vault_dir);
        }

        let _ = plugin_registry.vault().set_json(
            "system.theme",
            &sniffer_core::vault::SystemTheme::default(),
            "system",
        );

        if let Ok(apps) = crate::jni::get_application_list() {
            if !apps.is_empty() {
                let pkg_names: Vec<String> = apps.iter().map(|a| a.package_name.clone()).collect();
                crate::jni::bridge::prefetch_app_icons(&pkg_names);
                let _ = plugin_registry
                    .vault()
                    .set_json("system.apps", &apps, "system");
            }
        }

        let profiler = Arc::new(Mutex::new(sniffer_core::profiler::FrameProfiler::default()));

        let perf_pkg = Arc::new(pkg_perfmon::PerfMonitorPackage::new());
        #[cfg(feature = "devkit")]
        perf_pkg.set_profiler(Arc::clone(&profiler));

        let mut pkg_reg = PackageRegistry::new(plugin_registry.vault());
        pkg_reg.register_service(perf_pkg);
        pkg_reg.register_widget(Arc::new(pkg_scroll::ScrollViewPackage::new()));

        let pkg_registry = Arc::new(RwLock::new(pkg_reg));
        plugin_registry.set_pkg_registry(Arc::clone(&pkg_registry));

        sniffer_plugin::PluginLoader::register_all_from_assets(
            &mut plugin_registry,
            &app.asset_manager(),
            &action_queue,
        );

        let refresh_rate = crate::jni::get_display_refresh_rate();
        let mut idle_detector = crate::idle::IdleDetector::default();
        idle_detector.set_refresh_rate(refresh_rate);
        let last_interaction_time = idle_detector.last_interaction_time();

        Self {
            input: InputState {
                gesture_axis: GestureAxis::Undetermined,
                touch_start_pos: Point::zero(),
                last_touch_pos: Point::zero(),
                hovered_btn: None,
                active_scrollview_drag: None,
                active_scrollview_start_y: 0.0,
                last_drag_delta: (0.0, 0.0),
                drag_history: VecDeque::new(),
                total_touch_drag_distance: 0.0,
            },
            physics: PhysicsState {
                kinetic_scrolls: Vec::new(),
                scroll_physics: std::collections::HashMap::new(),
                scroll_coordinator: sniffer_core::physics::ScrollTickCoordinator::default(),
                cached_max_scroll: std::collections::HashMap::new(),
                last_indicator_page: None,
            },
            layout: LayoutCacheState {
                cached_safe_area: (0.0, 0.0),
                system_insets: sniffer_core::math::EdgeInsets::zero(),
                cached_density: (1.0, 1.0),
                cached_screen_size: (0.0, 0.0),
                cached_layout: None,
                cached_root_element: Arc::new(sniffer_core::types::Element::Container {
                    id: None,
                    style: sniffer_core::style::Style::default(),
                    children: Vec::new(),
                }),
                layout_dirty: true,
                last_ui_version: 0,
                virtual_page_manager: sniffer_core::virtualization::VirtualPageManager::new(),
                memory_pressure_pending: false,
            },
            runtime: RuntimeServices {
                event_bus: EventBus::default(),
                style_map: StyleMap::default(),
                data_map: DataMap::default(),
                action_queue,
                plugin_registry,
                pkg_registry,
                transition_manager: sniffer_core::anim::TransitionManager::default(),
                cached_transition_snapshot: Arc::new(
                    sniffer_core::anim::TransitionManager::default(),
                ),
                transition_dirty: true,
            },
            pacing: EnginePacingState {
                running: true,
                render_state_version: 0,
                profiler,
                idle_detector,
                refresh_rate,
                last_interaction_time,
                last_tick_time: std::time::Instant::now(),
            },
        }
    }

    /// Handles system `onTrimMemory` / `onLowMemory` pressure events by instantly evicting LRU textures from GPU.
    pub fn trim_memory(&mut self, renderer: &mut sniffer_render::glow::GlowRenderer) {
        renderer.trim_memory();
        if let Ok(reg) = self.runtime.pkg_registry.read() {
            reg.trim_memory(MemoryTrimLevel::Critical);
        }
        self.layout.cached_layout = None;
        self.layout.layout_dirty = true;
        self.layout.memory_pressure_pending = false;
    }

    /// Marks user or system activity, resetting the idle state and updating the interaction timestamp.
    pub fn mark_interaction(&mut self) {
        self.pacing.idle_detector.mark_interaction();
        self.pacing.last_interaction_time = self.pacing.idle_detector.last_interaction_time();
    }

    /// Returns the duration elapsed since the last recorded interaction or activity.
    #[must_use]
    pub fn time_since_last_interaction(&self) -> std::time::Duration {
        self.pacing.idle_detector.time_since_last_interaction()
    }

    /// Returns `true` if the application has been determined to be idle.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.pacing.idle_detector.is_idle()
    }

    /// Evaluates and updates the idle state based on whether active work is currently underway.
    pub fn update_idle_state(&mut self, has_active_work: bool) -> bool {
        let is_idle = self.pacing.idle_detector.update(has_active_work);
        self.pacing.last_interaction_time = self.pacing.idle_detector.last_interaction_time();
        is_idle
    }

    /// Returns the recommended event polling timeout based on current idle state and active animations.
    #[must_use]
    pub fn recommended_poll_timeout(&self, has_active_animation: bool) -> std::time::Duration {
        self.pacing
            .idle_detector
            .recommended_poll_timeout(has_active_animation)
    }

    /// Returns the target frame pacing duration based on current idle state and active animations.
    #[must_use]
    pub fn target_frame_duration(&self, has_active_animation: bool) -> std::time::Duration {
        self.pacing
            .idle_detector
            .target_frame_duration(has_active_animation)
    }

    /// Evaluates whether periodic plugin and package registry ticks should execute.
    #[must_use]
    pub fn should_tick(&self, last_tick_time: std::time::Instant, has_active_event: bool) -> bool {
        self.pacing
            .idle_detector
            .should_tick(last_tick_time, has_active_event)
    }

    /// Returns the configured idle tick interval duration.
    #[must_use]
    pub fn idle_tick_interval(&self) -> std::time::Duration {
        self.pacing.idle_detector.idle_tick_interval()
    }

    #[must_use]
    pub fn get_max_scroll(&self, target_id: Option<u64>) -> f32 {
        target_id
            .and_then(|id| self.physics.cached_max_scroll.get(&id).copied())
            .unwrap_or(0.0)
    }
}

pub(crate) fn update_max_scroll_cache(
    physics: &mut PhysicsState,
    root_element: &sniffer_core::types::Element,
    layout_tree: &sniffer_core::layout::LayoutNode,
) {
    physics.cached_max_scroll.clear();
    let mut search = vec![(root_element, layout_tree)];
    while let Some((el, lay)) = search.pop() {
        if let sniffer_core::types::Element::ScrollView {
            id: Some(id_str), ..
        } = el
        {
            let sv_id = sniffer_core::ui::widget::fnv1a(id_str.as_bytes());
            let view_height = lay.rect.height;
            let mut min_y = f32::MAX;
            let mut max_y = f32::MIN;
            for child in &lay.children {
                if child.rect.y < min_y {
                    min_y = child.rect.y;
                }
                if child.rect.y + child.rect.height > max_y {
                    max_y = child.rect.y + child.rect.height;
                }
            }
            let max_scroll = if min_y <= max_y {
                (max_y - min_y - view_height).max(0.0)
            } else {
                0.0
            };
            physics.cached_max_scroll.insert(sv_id, max_scroll);
            if let Some(phys) = physics.scroll_physics.get_mut(&sv_id) {
                phys.max_y = Some(max_scroll);
            }
        }
        if let sniffer_core::types::Element::Container { children, .. }
        | sniffer_core::types::Element::ScrollView { children, .. } = el
        {
            for (child, child_lay) in children.iter().zip(lay.children.iter()) {
                search.push((child, child_lay));
            }
        }
    }
}
