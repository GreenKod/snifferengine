#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Unit tests for `sniffer_core::types::Element` tree mutation helpers:
//! `mutate_style`, `mutate_text`, `mutate_state`, `insert_child`, `remove_node`.

use sniffer_core::style::{Dimension, PointerEvents, Style};
use sniffer_core::types::Element;

fn make_tree() -> Element {
    Element::Container {
        id: Some("root".to_string()),
        style: Style::default(),
        children: vec![
            Element::Label {
                id: Some("title".to_string()),
                text: "Hello".to_string(),
                style: Style::default(),
            },
            Element::TextInput {
                id: Some("input".to_string()),
                value: "old".to_string(),
                placeholder: None,
                focused: false,
                style: Style::default(),
            },
            Element::ScrollView {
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
                    Element::Checkbox {
                        id: Some("chk".to_string()),
                        checked: false,
                        style: Style::default(),
                    },
                    Element::Slider {
                        id: Some("sld".to_string()),
                        value: 0.0,
                        min: 0.0,
                        max: 100.0,
                        style: Style::default(),
                    },
                    Element::ProgressBar {
                        id: Some("pb".to_string()),
                        value: 0.0,
                        max: 1.0,
                        style: Style::default(),
                    },
                ],
            },
        ],
    }
}

#[test]
fn mutate_style_covers_all_properties_and_recursion() {
    let mut tree = make_tree();

    assert!(tree.mutate_style("title", "background_color", "#FF112233"));
    assert!(tree.mutate_style("title", "text_color", "FF445566"));
    assert!(tree.mutate_style("title", "text_size", "22"));
    assert!(tree.mutate_style("title", "width", "120"));
    assert!(tree.mutate_style("title", "width", "auto"));
    assert!(tree.mutate_style("title", "width", "50%"));
    assert!(tree.mutate_style("title", "height", "80"));
    assert!(tree.mutate_style("title", "height", "auto"));
    assert!(tree.mutate_style("title", "height", "25%"));
    assert!(tree.mutate_style("title", "backdrop-blur", "12"));
    assert!(tree.mutate_style("title", "backdrop_tint", "#80000000"));
    assert!(tree.mutate_style("title", "elevation", "4"));
    assert!(tree.mutate_style("title", "shadow-blur", "6"));
    assert!(tree.mutate_style("title", "shadow-spread", "2"));
    assert!(tree.mutate_style("title", "shadow-offset-y", "3"));
    assert!(tree.mutate_style("title", "shadow-color", "#40000000"));
    assert!(tree.mutate_style("title", "pointer-events", "none"));
    assert!(tree.mutate_style("title", "pointer_events", "auto"));
    assert!(tree.mutate_style("title", "pointer_events", "invalid-ignored"));
    assert!(!tree.mutate_style("title", "nonexistent_prop", "1"));
    assert!(!tree.mutate_style("missing-id", "elevation", "4"));

    // Recursive mutation inside ScrollView.
    assert!(tree.mutate_style("chk", "backdrop_blur", "5"));

    if let Element::Container { children, .. } = &tree {
        let style = children[0].style();
        assert_eq!(style.background_color, Some(0xFF11_2233));
        assert_eq!(style.text_color, Some(0xFF44_5566));
        assert_eq!(style.text_size, 22.0);
        assert_eq!(style.width, Dimension::Percent(50.0));
        assert_eq!(style.height, Dimension::Percent(25.0));
        assert_eq!(style.backdrop_blur, 12.0);
        assert_eq!(style.backdrop_tint, Some(0x8000_0000));
        assert_eq!(style.elevation, 4.0);
        assert_eq!(style.shadow_blur, 6.0);
        assert_eq!(style.shadow_spread, 2.0);
        assert_eq!(style.shadow_offset_y, 3.0);
        assert_eq!(style.shadow_color, Some(0x4000_0000));
        assert_eq!(style.pointer_events, PointerEvents::Auto);
    } else {
        panic!("expected root Container");
    }
}

#[test]
fn mutate_text_state_insert_and_remove() {
    let mut tree = make_tree();

    assert!(tree.mutate_text("title", "World"));
    assert!(tree.mutate_text("input", "new"));
    assert!(!tree.mutate_text("chk", "ignored"));
    assert!(!tree.mutate_text("absent", "x"));

    assert!(tree.mutate_state("sv", "scroll_x", 15.0));
    assert!(tree.mutate_state("sv", "scroll_y", 42.0));
    assert!(tree.mutate_state("chk", "checked", 1.0));
    assert!(tree.mutate_state("sld", "value", 64.0));
    assert!(tree.mutate_state("pb", "value", 0.75));
    assert!(!tree.mutate_state("title", "value", 1.0));
    assert!(!tree.mutate_state("absent", "value", 1.0));

    let extra = Element::Label {
        id: Some("extra".to_string()),
        text: "Added".to_string(),
        style: Style::default(),
    };
    assert!(tree.insert_child("sv", extra.clone()));
    assert!(!tree.insert_child("absent-parent", extra));

    assert!(tree.remove_node("extra"));
    assert!(tree.remove_node("title"));
    assert!(!tree.remove_node("title"));
}
