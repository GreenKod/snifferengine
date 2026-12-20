#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Headless unit tests for the 8-SED SDF rasterizer and font fallback width
//! estimation (`sniffer_render::text::font_atlas::{rasterizer, atlas}`).

use sniffer_core::text::DEFAULT_FONT;
use sniffer_render::text::font_atlas::atlas::{FontAtlas, GlyphInfo, estimate_text_width};
use sniffer_render::text::font_atlas::rasterizer::{generate_sdf, render_character};
use std::collections::HashMap;
use std::num::NonZeroU32;

fn dummy_texture() -> glow::Texture {
    glow::NativeTexture(NonZeroU32::new(1).unwrap())
}

#[test]
fn generate_sdf_empty_bitmap_returns_empty() {
    let (sdf, w, h) = generate_sdf(&[], 0, 0, 4);
    assert!(sdf.is_empty());
    assert_eq!((w, h), (0, 0));

    let (sdf_zero_h, w2, h2) = generate_sdf(&[], 4, 0, 4);
    assert!(sdf_zero_h.is_empty());
    assert_eq!((w2, h2), (0, 0));
}

#[test]
fn generate_sdf_solid_square_produces_signed_distance_gradient() {
    let width = 6u32;
    let height = 6u32;
    let spread = 4u32;
    let bitmap = vec![255u8; (width * height) as usize];

    let (sdf, pw, ph) = generate_sdf(&bitmap, width, height, spread);
    assert_eq!(pw, width + 2 * spread);
    assert_eq!(ph, height + 2 * spread);
    assert_eq!(sdf.len(), (pw * ph) as usize);

    // Center of the solid square should be clearly inside (> 128).
    let center = sdf[(ph as usize / 2) * pw as usize + (pw as usize / 2)];
    assert!(center > 128, "expected inside center > 128, got {center}");

    // Far corner lies outside the spread radius (< 128).
    let corner = sdf[0];
    assert!(corner < 128, "expected outside corner < 128, got {corner}");

    // Strictly monotonic jump across the boundary from outside -> inside.
    let outside_near = sdf[(ph as usize / 2) * pw as usize + (spread as usize - 1)];
    let inside_near = sdf[(ph as usize / 2) * pw as usize + (spread as usize + 1)];
    assert!(
        outside_near < inside_near,
        "expected boundary gradient ({outside_near} < {inside_near})"
    );
}

#[test]
fn render_character_rasterizes_ascii_and_rejects_missing_or_invalid_fonts() {
    let fonts = vec![DEFAULT_FONT.to_vec()];

    for ch in ['A', '0'] {
        let data = render_character(ch, &fonts, 32.0)
            .unwrap_or_else(|| panic!("expected glyph '{ch}' to rasterize"));
        assert!(data.width > 0);
        assert!(data.height > 0);
        assert!(data.advance_width > 0.0);
        assert!(!data.is_color);
        assert_eq!(data.bitmap.len(), (data.width * data.height) as usize);
    }

    // Private-use character is absent from the default font.
    assert!(render_character('\u{E000}', &fonts, 32.0).is_none());
    // Empty font list and corrupt font bytes return None cleanly.
    assert!(render_character('A', &[], 32.0).is_none());
    assert!(render_character('A', &[vec![1, 2, 3, 4]], 32.0).is_none());
}

#[test]
fn estimate_text_width_covers_space_cache_fallback_font_and_question_mark() {
    let mut glyphs = HashMap::new();
    glyphs.insert(
        'A',
        GlyphInfo {
            atlas_x: 0,
            atlas_y: 0,
            width: 10,
            height: 12,
            bearing_x: 0.0,
            bearing_y: 12.0,
            advance_width: 16.0,
            is_color: false,
        },
    );
    glyphs.insert(
        '?',
        GlyphInfo {
            atlas_x: 16,
            atlas_y: 0,
            width: 8,
            height: 12,
            bearing_x: 0.0,
            bearing_y: 12.0,
            advance_width: 12.0,
            is_color: false,
        },
    );

    let mut atlas = FontAtlas::new_mock(dummy_texture(), glyphs, 32.0, 24.0, 8.0);
    atlas.font_bytes_list.push(DEFAULT_FONT.to_vec());

    // Space (8) + cached 'A' (16) at scale 1.0
    let cached = estimate_text_width(&atlas, " A", 32.0);
    assert!((cached - 24.0).abs() < 1e-3);

    // Uncached 'B' resolved directly from font_bytes_list
    let uncached = estimate_text_width(&atlas, "B", 32.0);
    assert!(uncached > 0.0);

    // Missing private-use glyph falls back to cached '?' advance (12.0)
    let fallback_q = estimate_text_width(&atlas, "\u{E000}", 32.0);
    assert!((fallback_q - 12.0).abs() < 1e-3);

    // Half scale multiplies by 0.5
    let scaled = estimate_text_width(&atlas, "A", 16.0);
    assert!((scaled - 8.0).abs() < 1e-3);

    // When neither the glyph nor '?' exists, final fallback is text_size * 0.6
    let empty_atlas = FontAtlas::new_mock(dummy_texture(), HashMap::new(), 32.0, 24.0, 8.0);
    let final_fallback = estimate_text_width(&empty_atlas, "\u{E000}", 20.0);
    assert!((final_fallback - 12.0).abs() < 1e-3);
}
