#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Unit tests for `Style::from_tailwind` and the `tw!` shorthand macro.

use sniffer_core::style::{
    AlignItems, Dimension, Display, FlexDirection, JustifyContent, RectOffset, Style,
};
use sniffer_core::tw;

#[test]
fn from_tailwind_parses_layout_spacing_radius_and_arbitrary_values() {
    let s = tw!(
        "flex flex-row justify-between items-center w-full h-full rounded-full p-2 px-3 py-4 m-1 gap-2 w-[240] h-[120] text-[18]"
    );
    assert_eq!(s.display, Display::Flex);
    assert_eq!(s.flex_direction, FlexDirection::Row);
    assert_eq!(s.justify_content, JustifyContent::SpaceBetween);
    assert_eq!(s.align_items, AlignItems::Center);
    assert_eq!(s.width, Dimension::Pixels(240.0));
    assert_eq!(s.height, Dimension::Pixels(120.0));
    assert_eq!(s.border_radius, 9999.0);
    assert_eq!(
        s.padding,
        RectOffset {
            top: 16.0,
            right: 12.0,
            bottom: 16.0,
            left: 12.0,
        }
    );
    assert_eq!(s.margin, RectOffset::all(4.0));
    assert_eq!(s.gap, 8.0);
    assert_eq!(s.text_size, 18.0);
}

#[test]
fn from_tailwind_parses_all_variants_and_ignores_invalid_tokens() {
    let variants = [
        (
            "hidden col justify-start items-start w-auto h-auto rounded-none",
            0.0,
        ),
        ("justify-center items-end rounded-sm", 2.0),
        ("justify-end items-stretch rounded", 4.0),
        ("rounded-md", 8.0),
        ("rounded-lg", 16.0),
        ("rounded-xl", 20.0),
        ("rounded-2xl", 24.0),
    ];

    for (cls, expected_radius) in variants {
        let s = Style::from_tailwind(cls);
        assert_eq!(s.border_radius, expected_radius, "class list: {cls}");
    }

    let hidden = Style::from_tailwind("hidden col justify-start items-start w-auto h-auto");
    assert_eq!(hidden.display, Display::None);
    assert_eq!(hidden.flex_direction, FlexDirection::Column);
    assert_eq!(hidden.justify_content, JustifyContent::Start);
    assert_eq!(hidden.align_items, AlignItems::Start);
    assert_eq!(hidden.width, Dimension::Auto);
    assert_eq!(hidden.height, Dimension::Auto);

    let invalid = Style::from_tailwind(
        "p-abc px-bad py-x m-nope gap-z w-[bad] h-[bad] text-[bad] unknown-cls",
    );
    assert_eq!(invalid.padding, RectOffset::all(0.0));
    assert_eq!(invalid.margin, RectOffset::all(0.0));
    assert_eq!(invalid.gap, 0.0);
}
