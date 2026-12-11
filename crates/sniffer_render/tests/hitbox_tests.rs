#![allow(clippy::unwrap_used, clippy::expect_used)]
use sniffer_core::layout::LayoutNode;
use sniffer_core::math::{Point, Rect};
use sniffer_core::style::{PointerEvents, Style};
use sniffer_core::types::Element;
use sniffer_render::draw::culling::find_clicked_button;

#[test]
fn test_find_clicked_button() {
    let btn = Element::Container {
        id: Some("app_btn_1".to_string()),
        style: Style::default(),
        children: vec![],
    };
    let btn_node = LayoutNode {
        node_id: 1,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"app_btn_1")),
        rect: Rect::new(50.0, 100.0, 150.0, 60.0),
        children: vec![],
    };

    // Root declares itself a non-target with `pointer_events: none`.
    let root = Element::Container {
        id: Some("root".to_string()),
        style: Style {
            pointer_events: PointerEvents::None,
            ..Style::default()
        },
        children: vec![btn],
    };
    let root_node = LayoutNode {
        node_id: 0,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"root")),
        rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        children: vec![btn_node],
    };

    // Hit inside button
    let hit = find_clicked_button(&root, &root_node, Point::new(100.0, 120.0));
    assert!(hit.is_some());
    let (id_hash, rect) = hit.unwrap();
    assert_eq!(id_hash, sniffer_core::ui::widget::fnv1a(b"app_btn_1"));
    assert_eq!(rect.x, 50.0);
    assert_eq!(rect.y, 100.0);

    // Hit outside button on empty space of root container -> must return None
    // because the root declared `pointer_events: none`.
    let hit_outside = find_clicked_button(&root, &root_node, Point::new(10.0, 10.0));
    assert_eq!(hit_outside, None);
}

#[test]
fn test_default_pointer_events_container_is_hit_regardless_of_name() {
    // The old engine guessed clickability from ID suffixes like `_wrapper`.
    // Under the declarative model any default-style container is a target.
    let wrapper = Element::Container {
        id: Some("sheet_grid_wrapper".to_string()),
        style: Style::default(),
        children: vec![],
    };
    let wrapper_node = LayoutNode {
        node_id: 1,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"sheet_grid_wrapper")),
        rect: Rect::new(0.0, 40.0, 400.0, 800.0),
        children: vec![],
    };

    let root = Element::Container {
        id: Some("modal_sheet_root".to_string()),
        style: Style {
            pointer_events: PointerEvents::None,
            ..Style::default()
        },
        children: vec![wrapper],
    };
    let root_node = LayoutNode {
        node_id: 0,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"modal_sheet_root")),
        rect: Rect::new(0.0, 0.0, 400.0, 900.0),
        children: vec![wrapper_node],
    };

    // Touching empty space of the default-style wrapper hits the wrapper.
    let hit = find_clicked_button(&root, &root_node, Point::new(300.0, 500.0));
    assert_eq!(
        hit.map(|(id, _)| id),
        Some(sniffer_core::ui::widget::fnv1a(b"sheet_grid_wrapper"))
    );
}

#[test]
fn test_pointer_events_none_children_still_hit() {
    // CSS semantics: `pointer_events: none` only removes the element itself
    // from hit-testing; its children remain eligible targets.
    let card = Element::Container {
        id: Some("sheet_card_0".to_string()),
        style: Style::default(),
        children: vec![],
    };
    let card_node = LayoutNode {
        node_id: 2,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"sheet_card_0")),
        rect: Rect::new(20.0, 50.0, 100.0, 100.0),
        children: vec![],
    };

    let passthrough_wrapper = Element::Container {
        id: Some("sheet_grid_wrapper".to_string()),
        style: Style {
            pointer_events: PointerEvents::None,
            ..Style::default()
        },
        children: vec![card],
    };
    let wrapper_node = LayoutNode {
        node_id: 1,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"sheet_grid_wrapper")),
        rect: Rect::new(0.0, 40.0, 400.0, 800.0),
        children: vec![card_node],
    };

    let root = Element::Container {
        id: Some("modal_sheet_root".to_string()),
        style: Style {
            pointer_events: PointerEvents::None,
            ..Style::default()
        },
        children: vec![passthrough_wrapper],
    };
    let root_node = LayoutNode {
        node_id: 0,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"modal_sheet_root")),
        rect: Rect::new(0.0, 0.0, 400.0, 900.0),
        children: vec![wrapper_node],
    };

    // Touching the card through the passthrough wrapper hits the card.
    let hit_card = find_clicked_button(&root, &root_node, Point::new(50.0, 80.0));
    assert_eq!(
        hit_card.map(|(id, _)| id),
        Some(sniffer_core::ui::widget::fnv1a(b"sheet_card_0"))
    );

    // Touching empty space of the wrapper passes through everything -> None.
    let hit_empty = find_clicked_button(&root, &root_node, Point::new(300.0, 500.0));
    assert_eq!(hit_empty, None);
}

#[test]
fn test_invisible_layer_and_passthrough_wrapper_hitbox() {
    // A button inside a `pointer_events: none` wrapper inside a hidden root
    let sheet_card = Element::Container {
        id: Some("sheet_card_0".to_string()),
        style: Style::default(),
        children: vec![],
    };
    let card_node = LayoutNode {
        node_id: 2,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"sheet_card_0")),
        rect: Rect::new(20.0, 50.0, 100.0, 100.0),
        children: vec![],
    };

    let passthrough_style = Style {
        pointer_events: PointerEvents::None,
        ..Style::default()
    };
    let grid_wrapper = Element::Container {
        id: Some("sheet_grid_wrapper".to_string()),
        style: passthrough_style,
        children: vec![sheet_card],
    };
    let grid_node = LayoutNode {
        node_id: 1,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"sheet_grid_wrapper")),
        rect: Rect::new(0.0, 40.0, 400.0, 800.0),
        children: vec![card_node],
    };

    // Case 1: Modal sheet is invisible (opacity: 0.0)
    let hidden_style = Style {
        opacity: 0.0,
        ..Style::default()
    };
    let hidden_sheet_root = Element::Container {
        id: Some("modal_sheet_root".to_string()),
        style: hidden_style,
        children: vec![grid_wrapper.clone()],
    };
    let hidden_root_node = LayoutNode {
        node_id: 0,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"modal_sheet_root")),
        rect: Rect::new(0.0, 0.0, 400.0, 900.0),
        children: vec![grid_node.clone()],
    };

    // Touching inside sheet card while sheet is hidden -> MUST return None!
    let hit_hidden = find_clicked_button(
        &hidden_sheet_root,
        &hidden_root_node,
        Point::new(50.0, 80.0),
    );
    assert_eq!(hit_hidden, None);

    // Touching empty space of hidden grid_wrapper -> MUST return None!
    let hit_hidden_empty = find_clicked_button(
        &hidden_sheet_root,
        &hidden_root_node,
        Point::new(300.0, 500.0),
    );
    assert_eq!(hit_hidden_empty, None);

    // Case 2: Modal sheet is visible (opacity: 1.0), wrapper still passthrough.
    // The root declares itself a non-target so empty-space taps fall through.
    let visible_root_style = Style {
        pointer_events: PointerEvents::None,
        ..Style::default()
    };
    let visible_sheet_root = Element::Container {
        id: Some("modal_sheet_root".to_string()),
        style: visible_root_style,
        children: vec![grid_wrapper],
    };
    let visible_root_node = LayoutNode {
        node_id: 0,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"modal_sheet_root")),
        rect: Rect::new(0.0, 0.0, 400.0, 900.0),
        children: vec![grid_node],
    };

    // Touching sheet card -> hits sheet card!
    let hit_visible_card = find_clicked_button(
        &visible_sheet_root,
        &visible_root_node,
        Point::new(50.0, 80.0),
    );
    assert!(hit_visible_card.is_some());
    assert_eq!(
        hit_visible_card.unwrap().0,
        sniffer_core::ui::widget::fnv1a(b"sheet_card_0")
    );

    // Touching empty space of the passthrough wrapper -> MUST return None
    // (not sheet_grid_wrapper and not modal_sheet_root)!
    let hit_visible_empty = find_clicked_button(
        &visible_sheet_root,
        &visible_root_node,
        Point::new(300.0, 500.0),
    );
    assert_eq!(hit_visible_empty, None);
}

#[test]
fn test_transformed_button_hitbox() {
    let style = Style {
        transform: sniffer_core::style::Transform {
            translate_y: 200.0,
            ..sniffer_core::style::Transform::default()
        },
        ..Style::default()
    };

    let btn = Element::Container {
        id: Some("btn_shifted".to_string()),
        style,
        children: vec![],
    };
    let btn_node = LayoutNode {
        node_id: 1,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"btn_shifted")),
        rect: Rect::new(50.0, 50.0, 100.0, 100.0),
        children: vec![],
    };

    let root = Element::Container {
        id: Some("root".to_string()),
        style: Style {
            pointer_events: PointerEvents::None,
            ..Style::default()
        },
        children: vec![btn],
    };
    let root_node = LayoutNode {
        node_id: 0,
        widget_id: Some(sniffer_core::ui::widget::fnv1a(b"root")),
        rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        children: vec![btn_node],
    };

    // Point at original position (50, 50) -> should NOT hit because button is translated down by 200px
    let hit_orig = find_clicked_button(&root, &root_node, Point::new(60.0, 60.0));
    assert_eq!(hit_orig, None);

    // Point at translated position (50, 250) -> should hit!
    let hit_shifted = find_clicked_button(&root, &root_node, Point::new(60.0, 260.0));
    assert!(hit_shifted.is_some());
    let (id_hash, rect) = hit_shifted.unwrap();
    assert_eq!(id_hash, sniffer_core::ui::widget::fnv1a(b"btn_shifted"));
    assert_eq!(rect.y, 250.0);
}
