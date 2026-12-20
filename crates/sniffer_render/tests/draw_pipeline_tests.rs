#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Headless unit tests for `sniffer_render::draw::{mod, elements, culling}`
//! and pure CPU helpers in `sniffer_render::glow::batching`.

use sniffer_core::anim::TransitionManager;
use sniffer_core::layout::LayoutNode;
use sniffer_core::render::Renderer;
use sniffer_core::style::{ObjectFit, PointerEvents, Style, StyleOverride};
use sniffer_core::types::{Element, PageIndicatorOrientation};
use sniffer_core::ui::data_map::{DataMap, DataValue};
use sniffer_core::ui::style_map::StyleMap;
use sniffer_core::ui::widget::fnv1a;
use sniffer_core::{Point, Rect, ScreenMetrics};
use sniffer_render::draw::culling::{
    find_clicked_button, find_clicked_button_with_scroll, find_hovered_button,
    find_hovered_button_with_scroll, find_hovered_scrollview,
};
use sniffer_render::draw::draw_ui_with_physics;
use sniffer_render::draw::image_schemes::{ImageProtocolHandler, register_image_scheme};
use sniffer_render::glow::batching::{
    IDENTITY_TRANSFORM, QuadInstanceData, decompose_to_instance_transform,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct RecordingRenderer {
    rects: usize,
    gradients: usize,
    gradient_borders: usize,
    shadows: usize,
    elevation_shadows: usize,
    blurs: usize,
    texts: Vec<String>,
    images: Vec<String>,
    loaded_images: HashSet<String>,
    clips_pushed: usize,
    clips_popped: usize,
    transforms_pushed: usize,
    transforms_popped: usize,
    alphas: Vec<f32>,
}

impl Renderer for RecordingRenderer {
    fn clear(&mut self, _color: u32) {}

    fn draw_rect(
        &mut self,
        _rect: Rect,
        _color: u32,
        _radius: f32,
        _border_width: f32,
        _border_color: Option<u32>,
    ) {
        self.rects += 1;
    }

    fn draw_rect_gradient(
        &mut self,
        _rect: Rect,
        _color_top: u32,
        _color_bottom: u32,
        _radius: f32,
        _border_width: f32,
        _border_color: Option<u32>,
    ) {
        self.gradients += 1;
    }

    fn draw_rect_gradient_border(
        &mut self,
        _rect: Rect,
        _color_top: u32,
        _color_bottom: u32,
        _radius: f32,
        _border_width: f32,
        _border_top: u32,
        _border_bottom: u32,
    ) {
        self.gradient_borders += 1;
    }

    fn draw_shadow(
        &mut self,
        _rect: Rect,
        _radius: f32,
        _offset_y: f32,
        _spread: f32,
        _color: u32,
    ) {
        self.shadows += 1;
    }

    fn draw_elevation_shadow(
        &mut self,
        _rect: Rect,
        _radius: f32,
        _elevation: f32,
        _shadow_color: Option<u32>,
    ) {
        self.elevation_shadows += 1;
    }

    fn draw_circle(&mut self, _cx: f32, _cy: f32, _radius: f32, _color: u32) {}

    fn draw_text(&mut self, text: &str, _x: f32, _y: f32, _size: f32, _color: u32) {
        self.texts.push(text.to_string());
    }

    fn begin_frame(&mut self, _width: f32, _height: f32) {}
    fn end_frame(&mut self) {}

    fn set_clip_rect(&mut self, _rect: Rect) {
        self.clips_pushed += 1;
    }

    fn clear_clip_rect(&mut self) {
        self.clips_popped += 1;
    }

    fn push_transform(
        &mut self,
        _cx: f32,
        _cy: f32,
        _scale: f32,
        _rotate: f32,
        _tx: f32,
        _ty: f32,
    ) {
        self.transforms_pushed += 1;
    }

    fn pop_transform(&mut self) {
        self.transforms_popped += 1;
    }

    fn set_global_alpha(&mut self, alpha: f32) {
        self.alphas.push(alpha);
    }

    fn load_image(&mut self, id: &str, _rgba_pixels: &[u8], _width: u32, _height: u32) {
        self.loaded_images.insert(id.to_string());
    }

    fn has_image(&self, id: &str) -> bool {
        self.loaded_images.contains(id)
    }

    fn draw_image(&mut self, id: &str, _rect: Rect, _radius: f32, _object_fit: ObjectFit) {
        self.images.push(id.to_string());
    }

    fn draw_backdrop_blur(
        &mut self,
        _rect: Rect,
        _radius: f32,
        _blur_radius: f32,
        _tint: Option<u32>,
    ) {
        self.blurs += 1;
    }

    fn measure_text(&self, text: &str, size: f32) -> f32 {
        text.len() as f32 * size * 0.5
    }
}

fn metrics() -> ScreenMetrics {
    ScreenMetrics {
        physical_width: 800.0,
        physical_height: 600.0,
        scale_factor: 1.0,
        font_scale_factor: 1.0,
    }
}

fn leaf_layout(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    LayoutNode {
        node_id: 0,
        widget_id: None,
        rect: Rect::new(x, y, w, h),
        children: Vec::new(),
    }
}

fn container(id: &str, style: Style, children: Vec<Element>) -> Element {
    Element::Container {
        id: Some(id.to_string()),
        style,
        children,
    }
}

#[test]
fn draw_ui_covers_opacity_culling_transforms_shadows_and_borders() {
    let style_map = StyleMap::default();
    let data_map = DataMap::default();
    let tm = TransitionManager::default();

    // Near-zero opacity skips rendering completely.
    let mut r = RecordingRenderer::default();
    let invisible = container(
        "inv",
        Style {
            opacity: 0.001,
            background_color: Some(0xFFFF_0000),
            ..Style::default()
        },
        vec![],
    );
    assert_eq!(
        draw_ui_with_physics(
            &mut r,
            &invisible,
            &leaf_layout(10.0, 10.0, 100.0, 100.0),
            &metrics(),
            &style_map,
            &data_map,
            &tm,
            1.0,
            0.0,
            0.0,
            None,
            None
        ),
        0
    );

    // Offscreen node is culled.
    let mut r = RecordingRenderer::default();
    let offscreen = container(
        "off",
        Style {
            background_color: Some(0xFFFF_0000),
            ..Style::default()
        },
        vec![],
    );
    assert_eq!(
        draw_ui_with_physics(
            &mut r,
            &offscreen,
            &leaf_layout(5000.0, 5000.0, 100.0, 100.0),
            &metrics(),
            &style_map,
            &data_map,
            &tm,
            1.0,
            0.0,
            0.0,
            None,
            None
        ),
        0
    );

    // StyleMap override + NaN/Inf translate sanitization + matrix transform + elevation shadow.
    style_map.set(
        fnv1a(b"box"),
        StyleOverride {
            background_color: Some(0xFF11_2233),
            ..StyleOverride::default()
        },
    );
    let mut styled = Style {
        elevation: 6.0,
        border_width: 2.0,
        border_color: Some(0xFFAA_BBCC),
        opacity: 0.8,
        ..Style::default()
    };
    styled.transform.translate_x = f32::NAN;
    styled.transform.translate_y = f32::INFINITY;
    styled.transform.scale = 1.5;
    styled.transform.rotate = 15.0;

    let mut r = RecordingRenderer::default();
    let root = container("box", styled, vec![]);
    draw_ui_with_physics(
        &mut r,
        &root,
        &leaf_layout(50.0, 50.0, 100.0, 100.0),
        &metrics(),
        &style_map,
        &data_map,
        &tm,
        1.0,
        0.0,
        0.0,
        None,
        None,
    );
    assert_eq!(r.transforms_pushed, 1);
    assert_eq!(r.transforms_popped, 1);
    assert_eq!(r.elevation_shadows, 1);
    assert_eq!(r.rects, 1);
    assert!(!r.alphas.is_empty());

    // Backdrop blur with gradient border, uniform border, and shadow_color fallback.
    let mut r = RecordingRenderer::default();
    let blur_grad = container(
        "bg",
        Style {
            backdrop_blur: 12.0,
            border_width: 2.0,
            border_gradient: Some((0xFFFF_0000, 0xFF00_00FF)),
            shadow_color: Some(0x8000_0000),
            ..Style::default()
        },
        vec![],
    );
    draw_ui_with_physics(
        &mut r,
        &blur_grad,
        &leaf_layout(0.0, 0.0, 120.0, 120.0),
        &metrics(),
        &style_map,
        &data_map,
        &tm,
        1.0,
        0.0,
        0.0,
        None,
        None,
    );
    assert_eq!(r.blurs, 1);
    assert_eq!(r.shadows, 1);
    assert_eq!(r.gradient_borders, 1);

    let mut r = RecordingRenderer::default();
    let blur_uniform = container(
        "bu",
        Style {
            backdrop_blur: 8.0,
            border_width: 1.0,
            border_color: Some(0xFFFF_FFFF),
            ..Style::default()
        },
        vec![],
    );
    draw_ui_with_physics(
        &mut r,
        &blur_uniform,
        &leaf_layout(0.0, 0.0, 120.0, 120.0),
        &metrics(),
        &style_map,
        &data_map,
        &tm,
        1.0,
        0.0,
        0.0,
        None,
        None,
    );
    assert_eq!(r.blurs, 1);
    assert_eq!(r.rects, 1);

    // Background gradient variants (no border, uniform border, gradient border).
    let mut r = RecordingRenderer::default();
    let grad_none = container(
        "gn",
        Style {
            background_gradient: Some((0xFF11_1111, 0xFF22_2222)),
            ..Style::default()
        },
        vec![],
    );
    let grad_uniform = container(
        "gu",
        Style {
            background_gradient: Some((0xFF11_1111, 0xFF22_2222)),
            border_color: Some(0xFFFF_FFFF),
            border_width: 1.0,
            ..Style::default()
        },
        vec![],
    );
    let grad_border = container(
        "gb",
        Style {
            background_gradient: Some((0xFF11_1111, 0xFF22_2222)),
            border_gradient: Some((0xFFFF_0000, 0xFF00_FF00)),
            border_width: 2.0,
            ..Style::default()
        },
        vec![],
    );
    let bg_grad_border = container(
        "bgb",
        Style {
            background_color: Some(0xFF33_3333),
            border_gradient: Some((0xFFFF_0000, 0xFF00_FF00)),
            border_width: 2.0,
            ..Style::default()
        },
        vec![],
    );
    let group = container(
        "grp",
        Style::default(),
        vec![grad_none, grad_uniform, grad_border, bg_grad_border],
    );
    let group_layout = LayoutNode {
        node_id: 0,
        widget_id: None,
        rect: Rect::new(0.0, 0.0, 400.0, 400.0),
        children: vec![
            leaf_layout(0.0, 0.0, 50.0, 50.0),
            leaf_layout(60.0, 0.0, 50.0, 50.0),
            leaf_layout(120.0, 0.0, 50.0, 50.0),
            leaf_layout(180.0, 0.0, 50.0, 50.0),
        ],
    };
    draw_ui_with_physics(
        &mut r,
        &group,
        &group_layout,
        &metrics(),
        &style_map,
        &data_map,
        &tm,
        1.0,
        0.0,
        0.0,
        None,
        None,
    );
    assert_eq!(r.gradients, 2);
    assert_eq!(r.gradient_borders, 2);
}

#[test]
fn draw_elements_covers_scrollview_label_image_input_and_controls() {
    struct TestSchemeHandler(Mutex<Vec<String>>);
    impl ImageProtocolHandler for TestSchemeHandler {
        fn scheme(&self) -> &'static str {
            "test-scheme"
        }
        fn request(&self, resource: &str) {
            self.0.lock().unwrap().push(resource.to_string());
        }
    }
    let handler = Arc::new(TestSchemeHandler(Mutex::new(Vec::new())));
    register_image_scheme(handler.clone());

    let mut r = RecordingRenderer::default();
    r.load_image("known.png", &[], 1, 1);
    r.load_image("img-fallback-id", &[], 1, 1);

    let data_map = DataMap::default();
    data_map.set(
        fnv1a(b"lbl-override"),
        "label",
        DataValue::Text("Overridden".to_string()),
    );
    let style_map = StyleMap::default();
    let tm = TransitionManager::default();

    let mut scroll_offsets = HashMap::new();
    scroll_offsets.insert(fnv1a(b"sv"), (f32::NAN, f32::INFINITY));

    let root = Element::ScrollView {
        id: Some("sv".to_string()),
        style: Style::default(),
        scroll_x: 0.0,
        scroll_y: 0.0,
        scroll_sensitivity: None,
        dynamic_sensitivity: None,
        momentum_scrolling: None,
        capture_drag: None,
        snap_x: None,
        snap_y: None,
        rubber_band: None,
        page_count: None,
        on_snap: None,
        dismiss_config: None,
        children: vec![
            Element::Label {
                id: Some("lbl-override".to_string()),
                text: "Original".to_string(),
                style: Style::default(),
            },
            Element::Label {
                id: None,
                text: "Plain".to_string(),
                style: Style::default(),
            },
            Element::Image {
                id: Some("i1".to_string()),
                src: "known.png".to_string(),
                style: Style::default(),
            },
            Element::Image {
                id: Some("img-fallback-id".to_string()),
                src: "missing-alias".to_string(),
                style: Style::default(),
            },
            Element::Image {
                id: Some("i3".to_string()),
                src: "test-scheme://item1".to_string(),
                style: Style::default(),
            },
            Element::TextInput {
                id: Some("ti1".to_string()),
                value: "hi".to_string(),
                placeholder: None,
                focused: true,
                style: Style::default(),
            },
            Element::TextInput {
                id: Some("ti2".to_string()),
                value: String::new(),
                placeholder: Some("Type...".to_string()),
                focused: false,
                style: Style::default(),
            },
            Element::TextInput {
                id: Some("ti3".to_string()),
                value: String::new(),
                placeholder: None,
                focused: false,
                style: Style::default(),
            },
            Element::TextInput {
                id: Some("ti4".to_string()),
                value: "filled".to_string(),
                placeholder: None,
                focused: false,
                style: Style::default(),
            },
            Element::Checkbox {
                id: Some("cb1".to_string()),
                checked: true,
                style: Style::default(),
            },
            Element::Checkbox {
                id: Some("cb2".to_string()),
                checked: false,
                style: Style::default(),
            },
            Element::Slider {
                id: Some("sl".to_string()),
                value: 50.0,
                min: 0.0,
                max: 100.0,
                style: Style::default(),
            },
            Element::ProgressBar {
                id: Some("pb".to_string()),
                value: 0.4,
                max: 1.0,
                style: Style::default(),
            },
        ],
    };

    let layout = LayoutNode {
        node_id: 0,
        widget_id: None,
        rect: Rect::new(0.0, 0.0, 300.0, 200.0),
        children: (0..13)
            .map(|i| leaf_layout(0.0, i as f32 * 40.0, 200.0, 30.0))
            .collect(),
    };

    draw_ui_with_physics(
        &mut r,
        &root,
        &layout,
        &metrics(),
        &style_map,
        &data_map,
        &tm,
        1.0,
        0.0,
        0.0,
        Some(&scroll_offsets),
        None,
    );

    assert!(r.texts.contains(&"Overridden".to_string()));
    assert!(r.texts.contains(&"Plain".to_string()));
    assert!(r.texts.contains(&"hi_".to_string()));
    assert!(r.texts.contains(&"Type...".to_string()));
    assert!(r.texts.contains(&"filled".to_string()));
    assert_eq!(
        r.images,
        vec!["known.png".to_string(), "img-fallback-id".to_string()]
    );
    assert_eq!(*handler.0.lock().unwrap(), vec!["item1".to_string()]);
    assert!(r.rects >= 4); // scrollbar + checked checkbox + slider track/thumb + progress
}

#[test]
fn culling_and_hit_testing_cover_scroll_nested_opacity_and_pointer_events() {
    let mut nan_style = Style::default();
    nan_style.transform.translate_x = f32::NAN;
    nan_style.transform.translate_y = f32::INFINITY;

    let leaf_btn = Element::Label {
        id: Some("btn-inner".to_string()),
        text: "Tap".to_string(),
        style: nan_style,
    };
    let pass_through = Element::Label {
        id: Some("lbl-none".to_string()),
        text: "NoHit".to_string(),
        style: Style {
            pointer_events: PointerEvents::None,
            ..Style::default()
        },
    };
    let indicator = Element::PageIndicator {
        id: Some("dots".to_string()),
        page_count: Some(3),
        orientation: PageIndicatorOrientation::Horizontal,
        style: Style::default(),
    };
    let hidden_btn = Element::Label {
        id: Some("hidden-btn".to_string()),
        text: "No".to_string(),
        style: Style {
            opacity: 0.01,
            ..Style::default()
        },
    };
    let inner_scroll = Element::ScrollView {
        id: Some("inner-sv".to_string()),
        style: Style::default(),
        scroll_x: 0.0,
        scroll_y: 10.0,
        scroll_sensitivity: None,
        dynamic_sensitivity: None,
        momentum_scrolling: None,
        capture_drag: None,
        snap_x: None,
        snap_y: None,
        rubber_band: None,
        page_count: None,
        on_snap: None,
        dismiss_config: None,
        children: vec![leaf_btn, pass_through, indicator, hidden_btn],
    };
    let root = Element::SharedView {
        id: Some("root".to_string()),
        target_plugin: None,
        slot_name: None,
        style: Style::default(),
        children: vec![inner_scroll],
    };
    let layout = LayoutNode {
        node_id: 0,
        widget_id: None,
        rect: Rect::new(0.0, 0.0, 400.0, 400.0),
        children: vec![LayoutNode {
            node_id: 0,
            widget_id: None,
            rect: Rect::new(0.0, 0.0, 400.0, 400.0),
            children: vec![
                leaf_layout(10.0, 110.0, 100.0, 40.0),
                leaf_layout(10.0, 210.0, 100.0, 40.0),
                leaf_layout(10.0, 260.0, 100.0, 20.0),
                leaf_layout(10.0, 310.0, 100.0, 40.0),
            ],
        }],
    };

    // Active scroll override shifts y=110 into view at pointer y=10.
    let hit =
        find_clicked_button_with_scroll(&root, &layout, Point::new(20.0, 20.0), &|_, _, _| {
            (0.0, 100.0)
        });
    assert_eq!(hit.map(|(id, _)| id), Some(fnv1a(b"btn-inner")));
    assert_eq!(
        find_hovered_button_with_scroll(&root, &layout, Point::new(20.0, 20.0), &|_, _, _| {
            (0.0, 100.0)
        })
        .map(|(id, _)| id),
        Some(fnv1a(b"btn-inner"))
    );

    // Default scroll (10.0) hits pointer-events: none -> falls through to container root.
    let miss_none = find_clicked_button(&root, &layout, Point::new(20.0, 210.0));
    assert_eq!(miss_none.map(|(id, _)| id), Some(fnv1a(b"root")));
    // PageIndicator is decorative and falls through to root.
    let miss_pi = find_hovered_button(&root, &layout, Point::new(20.0, 255.0));
    assert_eq!(miss_pi.map(|(id, _)| id), Some(fnv1a(b"root")));
    // Hidden child (< 0.05 opacity) falls through to root.
    let miss_hidden = find_clicked_button(&root, &layout, Point::new(20.0, 310.0));
    assert_eq!(miss_hidden.map(|(id, _)| id), Some(fnv1a(b"root")));

    // Deepest ScrollView found by find_hovered_scrollview.
    let sv = find_hovered_scrollview(&root, &layout, Point::new(50.0, 50.0));
    assert_eq!(sv.and_then(|(el, _)| el.id()), Some("inner-sv"));
    assert!(find_hovered_scrollview(&root, &layout, Point::new(999.0, 999.0)).is_none());
}

#[test]
fn batching_decompose_and_dual_shadow_helpers() {
    let rect = Rect::new(100.0, 200.0, 50.0, 40.0);

    // Identity matrix and pure translation both return IDENTITY_TRANSFORM.
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    assert_eq!(
        decompose_to_instance_transform(&identity, &rect),
        IDENTITY_TRANSFORM
    );
    let translate = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 25.0, -10.0, 1.0];
    assert_eq!(
        decompose_to_instance_transform(&translate, &rect),
        IDENTITY_TRANSFORM
    );

    // Uniform scale 2x around pivot (125, 220) -> tx = 125 - 2*125 = -125, ty = -220.
    let scale_mat = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, -125.0, -220.0, 1.0];
    let dec = decompose_to_instance_transform(&scale_mat, &rect);
    assert!((dec[0] - 2.0).abs() < 1e-4);
    assert!(dec[1].abs() < 1e-4);
    assert!((dec[2] - 25.0).abs() < 1e-3);
    assert!((dec[3] - 20.0).abs() < 1e-3);

    // 90° rotation around origin.
    let rot90 = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let dec_r = decompose_to_instance_transform(&rot90, &rect);
    assert!((dec_r[0] - 1.0).abs() < 1e-4);
    assert!((dec_r[1] - 90.0).abs() < 1e-4);

    // Default & dual shadow (including huge elevation clamped to MAX_SHADOW_PADDING=64).
    let def = QuadInstanceData::default();
    assert_eq!(def.transform, IDENTITY_TRANSFORM);

    let (small_inst, small_rect) =
        QuadInstanceData::new_dual_shadow(rect, 8.0, 4.0, Some(0x8000_0000), 1.0);
    assert_eq!(small_inst.is_shadow, 2.0);
    assert!(small_rect.width > rect.width);

    let (_big_inst, big_rect) = QuadInstanceData::new_dual_shadow(rect, 8.0, 500.0, None, 0.5);
    assert!((big_rect.width - (rect.width + 128.0)).abs() < 1e-3);
}
