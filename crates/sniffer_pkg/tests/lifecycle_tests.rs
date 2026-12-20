#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Lifecycle, panic-isolation, Z-order, memory-trim, and unload tests for
//! `sniffer_pkg::registry::{lifecycle, registration}`.

use sniffer_core::math::Rect;
use sniffer_core::render::Renderer;
use sniffer_core::style::ObjectFit;
use sniffer_core::vault::DataVault;
use sniffer_pkg::error::PackageError;
use sniffer_pkg::package::{
    LauncherPackage, MemoryTrimLevel, PackageKind, PackageMeta, WidgetPackage,
};
use sniffer_pkg::registry::PackageRegistry;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct DummyRenderer;
impl Renderer for DummyRenderer {
    fn clear(&mut self, _color: u32) {}
    fn draw_rect(&mut self, _r: Rect, _c: u32, _rad: f32, _bw: f32, _bc: Option<u32>) {}
    fn draw_rect_gradient(
        &mut self,
        _r: Rect,
        _ct: u32,
        _cb: u32,
        _rad: f32,
        _bw: f32,
        _bc: Option<u32>,
    ) {
    }
    fn draw_shadow(&mut self, _r: Rect, _rad: f32, _oy: f32, _sp: f32, _c: u32) {}
    fn draw_circle(&mut self, _cx: f32, _cy: f32, _rad: f32, _c: u32) {}
    fn draw_text(&mut self, _t: &str, _x: f32, _y: f32, _s: f32, _c: u32) {}
    fn begin_frame(&mut self, _w: f32, _h: f32) {}
    fn end_frame(&mut self) {}
    fn set_clip_rect(&mut self, _r: Rect) {}
    fn clear_clip_rect(&mut self) {}
    fn set_global_alpha(&mut self, _a: f32) {}
    fn load_image(&mut self, _id: &str, _px: &[u8], _w: u32, _h: u32) {}
    fn has_image(&self, _id: &str) -> bool {
        false
    }
    fn draw_image(&mut self, _id: &str, _r: Rect, _rad: f32, _fit: ObjectFit) {}
    fn measure_text(&self, _t: &str, _s: f32) -> f32 {
        0.0
    }
}

struct MockService {
    meta: PackageMeta,
    ticks: Arc<AtomicUsize>,
    trims: Arc<Mutex<Vec<MemoryTrimLevel>>>,
    unloaded: Arc<AtomicBool>,
    panic_on_tick: bool,
}

impl LauncherPackage for MockService {
    fn meta(&self) -> &PackageMeta {
        &self.meta
    }
    fn on_init(&mut self, _vault: Arc<DataVault>) -> Result<(), PackageError> {
        Ok(())
    }
    fn on_update(&self, _vault: &DataVault, _dt_secs: f32) {
        assert!(!self.panic_on_tick, "intentional service tick panic");
        self.ticks.fetch_add(1, Ordering::SeqCst);
    }
    fn on_memory_trim(&self, level: MemoryTrimLevel) {
        self.trims.lock().unwrap().push(level);
    }
    fn on_unload(&mut self) {
        self.unloaded.store(true, Ordering::SeqCst);
    }
    fn query_service(&self, method: &str, payload: &str) -> Result<String, PackageError> {
        if method == "echo" {
            Ok(payload.to_string())
        } else {
            Err(PackageError::UnsupportedMethod(method.into()))
        }
    }
}

struct MockWidget {
    meta: PackageMeta,
    z: i32,
    ticks: Arc<AtomicUsize>,
    trims: Arc<Mutex<Vec<MemoryTrimLevel>>>,
    unloaded: Arc<AtomicBool>,
    render_order: Arc<Mutex<Vec<&'static str>>>,
    panic_on_tick: bool,
    panic_on_render: bool,
}

impl WidgetPackage for MockWidget {
    fn meta(&self) -> &PackageMeta {
        &self.meta
    }
    fn z_index(&self) -> i32 {
        self.z
    }
    fn on_init(&mut self, _vault: Arc<DataVault>) -> Result<(), PackageError> {
        Ok(())
    }
    fn on_update(&self, _vault: &DataVault, _dt_secs: f32) {
        assert!(!self.panic_on_tick, "intentional widget tick panic");
        self.ticks.fetch_add(1, Ordering::SeqCst);
    }
    fn on_render(&self, _r: &mut dyn Renderer, _rect: Rect, _clip: Option<Rect>) {
        assert!(!self.panic_on_render, "intentional widget render panic");
        self.render_order.lock().unwrap().push(self.meta.id);
    }
    fn on_memory_trim(&self, level: MemoryTrimLevel) {
        self.trims.lock().unwrap().push(level);
    }
    fn on_unload(&mut self) {
        self.unloaded.store(true, Ordering::SeqCst);
    }
    fn apply_descriptor(&self, descriptor_json: &str) -> Result<(), PackageError> {
        if descriptor_json.is_empty() {
            Err(PackageError::InvalidDescriptor("empty".into()))
        } else {
            Ok(())
        }
    }
}

#[test]
fn registry_lifecycle_handles_panics_z_order_queries_trim_and_unload() {
    let vault = Arc::new(DataVault::new(None));
    let mut registry = PackageRegistry::new(vault);

    let svc_ticks = Arc::new(AtomicUsize::new(0));
    let svc_trims = Arc::new(Mutex::new(Vec::new()));
    let svc_unloaded = Arc::new(AtomicBool::new(false));
    registry.register_service(Arc::new(MockService {
        meta: PackageMeta {
            id: "svc.ok",
            version: (1, 0, 0),
            kind: PackageKind::Service,
        },
        ticks: Arc::clone(&svc_ticks),
        trims: Arc::clone(&svc_trims),
        unloaded: Arc::clone(&svc_unloaded),
        panic_on_tick: false,
    }));
    registry.register_service(Arc::new(MockService {
        meta: PackageMeta {
            id: "svc.panic",
            version: (1, 0, 0),
            kind: PackageKind::Service,
        },
        ticks: Arc::new(AtomicUsize::new(0)),
        trims: Arc::new(Mutex::new(Vec::new())),
        unloaded: Arc::new(AtomicBool::new(false)),
        panic_on_tick: true,
    }));

    let render_order = Arc::new(Mutex::new(Vec::new()));
    let w_ticks = Arc::new(AtomicUsize::new(0));
    let w_trims = Arc::new(Mutex::new(Vec::new()));
    let w_unloaded = Arc::new(AtomicBool::new(false));

    registry.register_widget(Arc::new(MockWidget {
        meta: PackageMeta {
            id: "w.low",
            version: (1, 0, 0),
            kind: PackageKind::Widget,
        },
        z: 1,
        ticks: Arc::clone(&w_ticks),
        trims: Arc::clone(&w_trims),
        unloaded: Arc::clone(&w_unloaded),
        render_order: Arc::clone(&render_order),
        panic_on_tick: false,
        panic_on_render: false,
    }));
    registry.register_widget(Arc::new(MockWidget {
        meta: PackageMeta {
            id: "w.high",
            version: (1, 0, 0),
            kind: PackageKind::Widget,
        },
        z: 10,
        ticks: Arc::new(AtomicUsize::new(0)),
        trims: Arc::new(Mutex::new(Vec::new())),
        unloaded: Arc::new(AtomicBool::new(false)),
        render_order: Arc::clone(&render_order),
        panic_on_tick: false,
        panic_on_render: false,
    }));
    registry.register_widget(Arc::new(MockWidget {
        meta: PackageMeta {
            id: "w.tick_panic",
            version: (1, 0, 0),
            kind: PackageKind::Widget,
        },
        z: 5,
        ticks: Arc::new(AtomicUsize::new(0)),
        trims: Arc::new(Mutex::new(Vec::new())),
        unloaded: Arc::new(AtomicBool::new(false)),
        render_order: Arc::clone(&render_order),
        panic_on_tick: true,
        panic_on_render: false,
    }));
    registry.register_widget(Arc::new(MockWidget {
        meta: PackageMeta {
            id: "w.render_panic",
            version: (1, 0, 0),
            kind: PackageKind::Widget,
        },
        z: 8,
        ticks: Arc::new(AtomicUsize::new(0)),
        trims: Arc::new(Mutex::new(Vec::new())),
        unloaded: Arc::new(AtomicBool::new(false)),
        render_order: Arc::clone(&render_order),
        panic_on_tick: false,
        panic_on_render: true,
    }));

    // Ticks isolate panicking service & widget; second tick skips them.
    registry.tick_all(0.016);
    registry.tick_all(0.016);
    assert_eq!(svc_ticks.load(Ordering::SeqCst), 2);
    assert_eq!(w_ticks.load(Ordering::SeqCst), 2);
    assert!(registry.faulted_ids().contains(&"svc.panic"));
    assert!(registry.faulted_ids().contains(&"w.tick_panic"));

    // render_widgets sorts by z_index DESC, skips missing rects, and isolates render panic.
    let mut rects = HashMap::new();
    let unit = Rect::new(0.0, 0.0, 10.0, 10.0);
    rects.insert("w.low", unit);
    rects.insert("w.high", unit);
    rects.insert("w.render_panic", unit);
    let mut renderer = DummyRenderer;
    registry.render_widgets(&mut renderer, &rects, None);
    assert_eq!(*render_order.lock().unwrap(), vec!["w.high", "w.low"]);
    assert!(registry.faulted_ids().contains(&"w.render_panic"));

    // clear_faulted clears both service and widget entries.
    assert!(registry.clear_faulted("svc.panic"));
    assert!(registry.clear_faulted("w.render_panic"));
    assert!(!registry.clear_faulted("nonexistent"));

    // trim_memory broadcasts to both services and widgets.
    registry.trim_memory(MemoryTrimLevel::Critical);
    assert_eq!(*svc_trims.lock().unwrap(), vec![MemoryTrimLevel::Critical]);
    assert_eq!(*w_trims.lock().unwrap(), vec![MemoryTrimLevel::Critical]);

    // query_service & apply_widget_descriptor (ok + NotFound).
    assert_eq!(
        registry.query_service("svc.ok", "echo", "hi").unwrap(),
        "hi"
    );
    assert!(matches!(
        registry.query_service("missing", "echo", "hi"),
        Err(PackageError::NotFound(_))
    ));
    assert!(registry.apply_widget_descriptor("w.low", "{}").is_ok());
    assert!(matches!(
        registry.apply_widget_descriptor("missing", "{}"),
        Err(PackageError::NotFound(_))
    ));

    // unload_all invokes on_unload and empties the registry.
    registry.unload_all();
    assert!(svc_unloaded.load(Ordering::SeqCst));
    assert!(w_unloaded.load(Ordering::SeqCst));
    assert!(registry.faulted_ids().is_empty());
}
