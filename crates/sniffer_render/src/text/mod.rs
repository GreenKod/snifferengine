// Font atlas upload converts fixed invariants (dimensions, formats); a failure
// means the atlas cannot be used, so panicking is the intended failure mode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

pub mod font;
pub mod font_atlas;
