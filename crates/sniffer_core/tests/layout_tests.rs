#![allow(clippy::unwrap_used, clippy::expect_used)]
use sniffer_core::layout::calculate_layout;
use sniffer_core::math::Size;
use sniffer_core::style::{Dimension, FlexDirection, Position, Style};
use sniffer_core::types::{Element, PageIndicatorOrientation};

#[test]
fn test_basic_container_layout() {
    let child1 = Element::Container {
        id: Some("child_1".to_string()),
        style: Style {
            width: Dimension::Pixels(100.0),
            height: Dimension::Pixels(50.0),
            background_color: Some(0xFF00_00FF),
            ..Default::default()
        },
        children: vec![],
    };

    let child2 = Element::Container {
        id: Some("child_2".to_string()),
        style: Style {
            width: Dimension::Pixels(100.0),
            height: Dimension::Pixels(50.0),
            background_color: Some(0x00FF_00FF),
            ..Default::default()
        },
        children: vec![],
    };

    let root = Element::Container {
        id: Some("root".to_string()),
        style: Style {
            width: Dimension::Pixels(500.0),
            height: Dimension::Pixels(500.0),
            flex_direction: FlexDirection::Column,
            gap: 10.0,
            ..Default::default()
        },
        children: vec![child1, child2],
    };

    let layout = calculate_layout(&root, Size::new(500.0, 500.0), 0.0, 0.0);

    assert_eq!(layout.rect.width, 500.0);
    assert_eq!(layout.rect.height, 500.0);
    assert_eq!(
        layout.widget_id,
        Some(sniffer_core::ui::widget::fnv1a(b"root"))
    );
    assert_eq!(layout.children.len(), 2);

    let c1 = &layout.children[0];
    assert_eq!(c1.rect.x, 0.0);
    assert_eq!(c1.rect.y, 0.0);
    assert_eq!(c1.rect.width, 100.0);
    assert_eq!(c1.rect.height, 50.0);
    assert_eq!(
        c1.widget_id,
        Some(sniffer_core::ui::widget::fnv1a(b"child_1"))
    );

    let c2 = &layout.children[1];
    assert_eq!(c2.rect.x, 0.0);
    assert_eq!(c2.rect.y, 60.0); // 50.0 + 10.0 gap
    assert_eq!(c2.rect.width, 100.0);
    assert_eq!(c2.rect.height, 50.0);
    assert_eq!(
        c2.widget_id,
        Some(sniffer_core::ui::widget::fnv1a(b"child_2"))
    );
}

#[test]
fn test_row_flex_layout() {
    let c1 = Element::Container {
        id: Some("col1".to_string()),
        style: Style {
            width: Dimension::Pixels(80.0),
            height: Dimension::Pixels(80.0),
            ..Default::default()
        },
        children: vec![],
    };

    let c2 = Element::Container {
        id: Some("col2".to_string()),
        style: Style {
            width: Dimension::Pixels(80.0),
            height: Dimension::Pixels(80.0),
            ..Default::default()
        },
        children: vec![],
    };

    let root = Element::Container {
        id: Some("row_root".to_string()),
        style: Style {
            width: Dimension::Pixels(400.0),
            height: Dimension::Pixels(200.0),
            flex_direction: FlexDirection::Row,
            gap: 20.0,
            ..Default::default()
        },
        children: vec![c1, c2],
    };

    let layout = calculate_layout(&root, Size::new(400.0, 200.0), 10.0, 20.0);
    assert_eq!(layout.rect.x, 10.0);
    assert_eq!(layout.rect.y, 20.0);

    let child_1 = &layout.children[0];
    assert_eq!(child_1.rect.x, 10.0);
    assert_eq!(child_1.rect.y, 20.0);

    let child_2 = &layout.children[1];
    assert_eq!(child_2.rect.x, 110.0); // 10.0 + 80.0 + 20.0 gap
    assert_eq!(child_2.rect.y, 20.0);
}

#[test]
fn test_padding_on_wrap_container() {
    use sniffer_core::style::{FlexWrap, JustifyContent, RectOffset};

    let c1 = Element::Container {
        id: Some("card1".to_string()),
        style: Style {
            width: Dimension::Pixels(200.0),
            height: Dimension::Pixels(200.0),
            ..Default::default()
        },
        children: vec![],
    };

    let root = Element::Container {
        id: Some("grid".to_string()),
        style: Style {
            width: Dimension::Pixels(1000.0),
            height: Dimension::Pixels(1800.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::Start,
            padding: RectOffset {
                top: 276.0,
                right: 70.0,
                bottom: 24.0,
                left: 70.0,
            },
            ..Default::default()
        },
        children: vec![c1],
    };

    let layout = calculate_layout(&root, Size::new(1000.0, 1800.0), 0.0, 0.0);
    println!("Root rect: {:?}", layout.rect);
    println!("Child 1 rect: {:?}", layout.children[0].rect);
    assert_eq!(layout.children[0].rect.y, 276.0);
}

#[test]
fn test_full_hierarchy_card_position() {
    use sniffer_core::style::{
        AlignItems, FlexDirection, FlexWrap, JustifyContent, Position, RectOffset,
    };

    // 1. Card
    let card = Element::Container {
        id: Some("p0_card_0".to_string()),
        style: Style {
            width: Dimension::Pixels(210.6),
            height: Dimension::Pixels(216.0),
            ..Default::default()
        },
        children: vec![],
    };

    // 2. Page Grid
    let page_grid = Element::Container {
        id: Some("page_grid_0".to_string()),
        style: Style {
            width: Dimension::Pixels(1080.0),
            height: Dimension::Pixels(1776.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::Start,
            padding: RectOffset {
                top: 62.4,
                right: 50.76,
                bottom: 24.0,
                left: 50.76,
            },
            column_gap: 47.52,
            row_gap: 72.0,
            ..Default::default()
        },
        children: vec![card],
    };

    // 3. Page Row Track
    let track = Element::Container {
        id: Some("bench_track".to_string()),
        style: Style {
            width: Dimension::Pixels(1080.0),
            height: Dimension::Pixels(1776.0),
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            ..Default::default()
        },
        children: vec![page_grid],
    };

    // 4. ScrollView pager
    let pager = Element::ScrollView {
        id: Some("bench_pager".to_string()),
        style: Style {
            width: Dimension::Pixels(1080.0),
            height: Dimension::Pixels(1776.0),
            overflow_hidden: true,
            ..Default::default()
        },
        children: vec![track],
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
    };

    // 5. App Grid Wrapper
    let wrapper = Element::Container {
        id: Some("app_grid_wrapper".to_string()),
        style: Style {
            width: Dimension::Pixels(1080.0),
            height: Dimension::Pixels(1776.0),
            position: Position::Relative,
            ..Default::default()
        },
        children: vec![pager],
    };

    // 6. Home Screen Layer
    let home = Element::Container {
        id: Some("home_screen_layer".to_string()),
        style: Style {
            width: Dimension::Percent(100.0),
            height: Dimension::Percent(100.0),
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Start,
            align_items: AlignItems::Stretch,
            ..Default::default()
        },
        children: vec![wrapper],
    };

    // 7. Root
    let root = Element::Container {
        id: Some("root".to_string()),
        style: Style {
            width: Dimension::Percent(100.0),
            height: Dimension::Percent(100.0),
            position: Position::Relative,
            ..Default::default()
        },
        children: vec![home],
    };

    let layout = calculate_layout(&root, Size::new(1080.0, 2400.0), 0.0, 0.0);
    let card_node = &layout.children[0].children[0].children[0].children[0].children[0].children[0];
    println!(">>> FULL TREE Card rect: {:?}", card_node.rect);
    assert_eq!(card_node.rect.y, 62.0);
}

#[test]
fn test_flex_wrap_align_content_start() {
    use sniffer_core::style::{AlignContent, FlexDirection, FlexWrap, JustifyContent};

    let make_card = |i: usize| Element::Container {
        id: Some(format!("card_{i}")),
        style: Style {
            width: Dimension::Pixels(200.0),
            height: Dimension::Pixels(100.0),
            ..Default::default()
        },
        children: vec![],
    };

    let root = Element::Container {
        id: Some("grid".to_string()),
        style: Style {
            width: Dimension::Pixels(450.0),
            height: Dimension::Pixels(1000.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::Start,
            align_content: AlignContent::Start,
            row_gap: 20.0,
            column_gap: 10.0,
            ..Default::default()
        },
        children: vec![make_card(0), make_card(1), make_card(2), make_card(3)],
    };

    let layout = calculate_layout(&root, Size::new(450.0, 1000.0), 0.0, 0.0);
    assert_eq!(layout.children[0].rect.y, 0.0);
    assert_eq!(layout.children[1].rect.y, 0.0);
    assert_eq!(layout.children[2].rect.y, 120.0);
    assert_eq!(layout.children[3].rect.y, 120.0);
}

#[test]
fn test_style_backdrop_blur_and_tint_lifecycle() {
    let mut style = Style::builder()
        .backdrop_blur(20.0)
        .backdrop_tint(0x33FF_FFFF)
        .build();

    assert_eq!(style.backdrop_blur, 20.0);
    assert_eq!(style.backdrop_tint, Some(0x33FF_FFFF));

    let style_override = sniffer_core::style::StyleOverride {
        backdrop_blur: Some(30.0),
        backdrop_tint: Some(0x8000_0000),
        ..Default::default()
    };
    style = style_override.apply(style);
    assert_eq!(style.backdrop_blur, 30.0);
    assert_eq!(style.backdrop_tint, Some(0x8000_0000));

    // Test JSON serialization & deserialization
    let json = serde_json::to_string(&style).expect("serialize style");
    let deserialized: Style = serde_json::from_str(&json).expect("deserialize style");
    assert_eq!(deserialized.backdrop_blur, 30.0);
    assert_eq!(deserialized.backdrop_tint, Some(0x8000_0000));
}

#[test]
fn test_layout_node_geometry_queries_and_collection() {
    use sniffer_core::layout::collect_layout_rects;
    use sniffer_core::math::Point;
    use sniffer_core::ui::widget::fnv1a;
    use std::collections::HashMap;

    let leaf1 = Element::Container {
        id: Some("btn_ok".to_string()),
        style: Style {
            width: Dimension::Pixels(120.0),
            height: Dimension::Pixels(48.0),
            ..Default::default()
        },
        children: vec![],
    };

    let leaf2 = Element::Container {
        id: Some("btn_cancel".to_string()),
        style: Style {
            width: Dimension::Pixels(120.0),
            height: Dimension::Pixels(48.0),
            ..Default::default()
        },
        children: vec![],
    };

    let root = Element::Container {
        id: Some("dialog_root".to_string()),
        style: Style {
            width: Dimension::Pixels(400.0),
            height: Dimension::Pixels(200.0),
            flex_direction: FlexDirection::Row,
            gap: 16.0,
            ..Default::default()
        },
        children: vec![leaf1, leaf2],
    };

    let layout = calculate_layout(&root, Size::new(400.0, 200.0), 0.0, 0.0);

    // 1. Verify tree metrics
    assert_eq!(layout.count_nodes(), 3);
    assert_eq!(layout.max_depth(), 2);

    // 2. Query by widget id
    let ok_hash = fnv1a(b"btn_ok");
    let cancel_hash = fnv1a(b"btn_cancel");
    let missing_hash = fnv1a(b"non_existent");

    let ok_rect = layout.find_rect_by_widget_id(ok_hash);
    assert!(ok_rect.is_some());
    assert_eq!(ok_rect.unwrap().width, 120.0);
    assert_eq!(ok_rect.unwrap().height, 48.0);

    assert!(layout.find_node_by_widget_id(ok_hash).is_some());
    assert!(layout.find_node_by_widget_id(cancel_hash).is_some());
    assert!(layout.find_node_by_widget_id(missing_hash).is_none());

    // 3. Deep hit-testing on pure geometry node
    let hit_ok = layout.hit_test_deep(Point::new(50.0, 20.0));
    assert_eq!(hit_ok.map(|(id, _)| id), Some(ok_hash));

    let hit_cancel = layout.hit_test_deep(Point::new(150.0, 20.0));
    assert_eq!(hit_cancel.map(|(id, _)| id), Some(cancel_hash));

    let hit_gap = layout.hit_test_deep(Point::new(128.0, 20.0));
    assert_eq!(hit_gap.map(|(id, _)| id), Some(fnv1a(b"dialog_root")));

    let hit_outside = layout.hit_test_deep(Point::new(500.0, 500.0));
    assert_eq!(hit_outside, None);

    // 4. collect_layout_rects helper
    let mut rects = HashMap::new();
    collect_layout_rects(&root, &layout, &mut rects);
    assert_eq!(rects.len(), 3);
    assert_eq!(rects.get("btn_ok").unwrap().width, 120.0);
    assert_eq!(rects.get("btn_cancel").unwrap().x, 136.0); // 120 + 16 gap
    assert_eq!(rects.get("dialog_root").unwrap().width, 400.0);
}

#[test]
fn test_persistent_taffy_buffer_lifecycle() {
    use sniffer_core::layout::calculate_layout_with_taffy;
    use taffy::TaffyTree;

    let child = Element::Container {
        id: Some("sub_item".to_string()),
        style: Style {
            width: Dimension::Pixels(80.0),
            height: Dimension::Pixels(40.0),
            ..Default::default()
        },
        children: vec![],
    };

    let root = Element::Container {
        id: Some("container".to_string()),
        style: Style {
            width: Dimension::Pixels(300.0),
            height: Dimension::Pixels(150.0),
            ..Default::default()
        },
        children: vec![child],
    };

    let mut persistent_taffy = TaffyTree::new();

    // 1. First layout pass using the persistent buffer
    let l1 = calculate_layout_with_taffy(
        &mut persistent_taffy,
        &root,
        Size::new(300.0, 150.0),
        0.0,
        0.0,
    );
    assert_eq!(l1.rect.width, 300.0);
    assert_eq!(l1.children[0].rect.width, 80.0);
    assert_eq!(persistent_taffy.total_node_count(), 0);

    // 2. Second layout pass reusing the exact same buffer (retaining capacity)
    let l2 = calculate_layout_with_taffy(
        &mut persistent_taffy,
        &root,
        Size::new(400.0, 200.0),
        10.0,
        20.0,
    );
    assert_eq!(l2.rect.x, 10.0);
    assert_eq!(l2.rect.y, 20.0);
    assert_eq!(l2.children[0].rect.width, 80.0);
    assert_eq!(persistent_taffy.total_node_count(), 0);

    // 3. Consecutive thread-local calculate_layout calls (reusing internal thread-local buffer)
    for _ in 0..10 {
        let l_consecutive = calculate_layout(&root, Size::new(300.0, 150.0), 0.0, 0.0);
        assert_eq!(l_consecutive.rect.width, 300.0);
        assert_eq!(l_consecutive.children[0].rect.width, 80.0);
    }
}

#[test]
fn test_page_indicator_intrinsic_cross_axis_sizing() {
    // A 1080x2400 surface gives vmin = 10.8 px; the largest interpolated dot
    // pill is 3.6 vmin = 38.88 px.
    let portrait = Element::PageIndicator {
        id: Some("portrait_indicator".to_string()),
        page_count: Some(4),
        orientation: PageIndicatorOrientation::Horizontal,
        style: Style {
            position: Position::Absolute,
            width: Dimension::Percent(100.0),
            ..Style::default()
        },
    };
    let portrait_layout = calculate_layout(&portrait, Size::new(1080.0, 2400.0), 0.0, 0.0);
    assert!(
        (portrait_layout.rect.width - 1080.0).abs() < 0.01,
        "explicit percentage width must be preserved"
    );
    assert!(
        (portrait_layout.rect.height - 38.88).abs() <= 0.5,
        "Auto cross axis must adopt the max dot pill footprint (Taffy rounds \
         to whole pixels), got {}",
        portrait_layout.rect.height
    );
    assert_eq!(
        portrait_layout.widget_id,
        Some(sniffer_core::ui::widget::fnv1a(b"portrait_indicator"))
    );

    let landscape = Element::PageIndicator {
        id: None,
        page_count: Some(4),
        orientation: PageIndicatorOrientation::Vertical,
        style: Style {
            position: Position::Absolute,
            height: Dimension::Percent(100.0),
            ..Style::default()
        },
    };
    let landscape_layout = calculate_layout(&landscape, Size::new(1080.0, 2400.0), 0.0, 0.0);
    assert!(
        (landscape_layout.rect.height - 2400.0).abs() < 0.01,
        "explicit percentage height must be preserved"
    );
    assert!(
        (landscape_layout.rect.width - 38.88).abs() <= 0.5,
        "Auto cross axis must adopt the max dot pill footprint (Taffy rounds \
         to whole pixels), got {}",
        landscape_layout.rect.width
    );

    // Without pages there is no intrinsic footprint to adopt.
    let empty = Element::PageIndicator {
        id: None,
        page_count: None,
        orientation: PageIndicatorOrientation::Horizontal,
        style: Style {
            position: Position::Absolute,
            width: Dimension::Percent(100.0),
            ..Style::default()
        },
    };
    let empty_layout = calculate_layout(&empty, Size::new(1080.0, 2400.0), 0.0, 0.0);
    assert!(
        empty_layout.rect.height < 1.0,
        "an empty indicator must not claim the intrinsic dot footprint"
    );
}
