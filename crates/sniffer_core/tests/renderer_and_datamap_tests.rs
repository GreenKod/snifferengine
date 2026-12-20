#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Unit tests for `DataMap` and `Renderer` trait default implementations.

use sniffer_core::Rect;
use sniffer_core::render::{ClipRegion, Renderer};
use sniffer_core::style::ObjectFit;
use sniffer_core::ui::data_map::{DataMap, DataValue, DrawCommand};
use sniffer_core::ui::widget::fnv1a;

#[derive(Default)]
struct MinimalRenderer {
    gradients: usize,
    shadows: usize,
    clips: usize,
    clears: usize,
}

impl Renderer for MinimalRenderer {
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
        self.gradients += 1;
    }
    fn draw_shadow(&mut self, _r: Rect, _rad: f32, _oy: f32, _sp: f32, _c: u32) {
        self.shadows += 1;
    }
    fn draw_circle(&mut self, _cx: f32, _cy: f32, _rad: f32, _c: u32) {}
    fn draw_text(&mut self, _t: &str, _x: f32, _y: f32, _s: f32, _c: u32) {}
    fn begin_frame(&mut self, _w: f32, _h: f32) {}
    fn end_frame(&mut self) {}
    fn set_clip_rect(&mut self, _r: Rect) {
        self.clips += 1;
    }
    fn clear_clip_rect(&mut self) {
        self.clears += 1;
    }
    fn set_global_alpha(&mut self, _a: f32) {}
    fn load_image(&mut self, _id: &str, _px: &[u8], _w: u32, _h: u32) {}
    fn has_image(&self, _id: &str) -> bool {
        false
    }
    fn draw_image(&mut self, _id: &str, _r: Rect, _rad: f32, _fit: ObjectFit) {}
    fn measure_text(&self, text: &str, size: f32) -> f32 {
        text.len() as f32 * size * 0.5
    }
}

#[test]
fn data_map_crud_and_convenience_getters() {
    let map = DataMap::default();
    let id = fnv1a(b"widget-1");

    assert!(map.is_visible(id));
    assert!(map.label(id).is_none());

    map.set(id, "label", DataValue::Text("Loading".to_string()));
    map.set(id, "visible", DataValue::Visible(false));
    map.set(id, "count", DataValue::Counter(7));
    map.set(id, "meta", DataValue::Custom("{}".to_string()));
    map.set(
        id,
        "draw",
        DataValue::DrawList(vec![
            DrawCommand::Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
                color: 0xFFFF_0000,
                radius: 2.0,
            },
            DrawCommand::Circle {
                cx: 5.0,
                cy: 5.0,
                r: 3.0,
                color: 0xFF00_FF00,
            },
            DrawCommand::Text {
                text: "ok".to_string(),
                x: 1.0,
                y: 1.0,
                size: 12.0,
                color: 0xFFFF_FFFF,
            },
        ]),
    );

    assert_eq!(map.label(id).as_deref(), Some("Loading"));
    assert!(!map.is_visible(id));
    assert!(matches!(map.get(id, "count"), Some(DataValue::Counter(7))));

    map.clear(id, "visible");
    assert!(map.is_visible(id));

    map.clear_widget(id);
    assert!(map.label(id).is_none());
    assert!(map.get(id, "draw").is_none());
}

#[test]
fn renderer_default_methods_delegate_cleanly() {
    let mut r = MinimalRenderer::default();
    let rect = Rect::new(0.0, 0.0, 100.0, 50.0);

    r.draw_rect_gradient_border(rect, 1, 2, 4.0, 1.0, 3, 4);
    assert_eq!(r.gradients, 1);

    r.draw_elevation_shadow(rect, 4.0, 0.0, None);
    assert_eq!(r.shadows, 0);
    r.draw_elevation_shadow(rect, 4.0, 8.0, None);
    r.draw_elevation_shadow(rect, 4.0, 8.0, Some(0x8000_0000));
    assert_eq!(r.shadows, 2);

    r.flush();
    r.push_clip_rect(rect, 4.0);
    r.push_clip_region(ClipRegion::from_rect(rect));
    r.pop_clip_rect();
    assert_eq!(r.clips, 2);
    assert_eq!(r.clears, 1);
    assert!(r.current_clip().is_none());

    r.push_transform(0.0, 0.0, 1.0, 0.0, 0.0, 0.0);
    r.pop_transform();
    r.alias_image("a", "b");
    r.load_wallpaper(&[], 0, 0);
    r.draw_wallpaper(100.0, 100.0);
    r.draw_backdrop_blur(rect, 4.0, 8.0, None);
    assert!((r.text_ascent(20.0) - 15.0).abs() < 1e-4);
}
