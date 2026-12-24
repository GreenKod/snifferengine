mod flush;
mod image;
mod quad;
mod text;

pub use image::{ImageBatch, ImageInstanceData};
pub use quad::{QuadBatch, QuadInstanceData};
pub use text::TextBatch;

use sniffer_core::math::Rect;

/// Identity per-instance transform: `(scale, rotation_deg, pivot_x, pivot_y)`.
///
/// The vertex shader math collapses to the raw corner for this value (the
/// zero-degree rotation matrix is exact), so producers that have not moved
/// to instanced transforms yet render bit-identically to the pre-attribute
/// pipeline.
pub const IDENTITY_TRANSFORM: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

/// Decomposes a column-major 3x3 affine matrix into a per-instance
/// transform `(scale, rotation in degrees, pivot_x, pivot_y)` with the
/// pivot expressed in rect-local pixels.
///
/// Returns [`IDENTITY_TRANSFORM`] when the linear part is identity (pure
/// translation) or when the fixed-point system is degenerate; the caller
/// handles pure translations through pre-translated rect positions.
#[must_use]
pub fn decompose_to_instance_transform(matrix: &[f32; 9], rect: &Rect) -> [f32; 4] {
    // Column-major layout: col0 = (m[0], m[1], m[2]), col1 = (m[3], m[4],
    // m[5]), col2 = (m[6], m[7], m[8]). The affine rows are:
    // row0: a=m[0], b=m[3]    row1: c=m[1], d=m[4]    translation: m[6], m[7]
    let a = matrix[0];
    let b = matrix[3];
    let c = matrix[1];
    let d = matrix[4];
    let tx = matrix[6];
    let ty = matrix[7];

    // Extract scale and rotation from the linear part.
    let scale = a.hypot(c);
    let rotation_deg = c.atan2(a).to_degrees();

    // Identity linear part: no per-instance transform needed.
    if (scale - 1.0).abs() < 1e-6 && rotation_deg.abs() < 1e-6 {
        return IDENTITY_TRANSFORM;
    }

    // Fixed point of the affine map: (M_linear - I) * pivot = -translate
    //   (a-1)*px + b*py    = -tx
    //   c*px    + (d-1)*py = -ty
    let det = (a - 1.0) * (d - 1.0) - b * c;
    if det.abs() < 1e-12 {
        return IDENTITY_TRANSFORM;
    }

    let world_pivot_x = (-tx * (d - 1.0) + b * ty) / det;
    let world_pivot_y = (tx * c - (a - 1.0) * ty) / det;

    [
        scale,
        rotation_deg,
        world_pivot_x - rect.x,
        world_pivot_y - rect.y,
    ]
}

pub fn unpack_color(color: u32) -> [f32; 4] {
    let a =
        f32::from(u8::try_from((color >> 24) & 0xff).expect("alpha channel fits in u8")) / 255.0;
    let r = f32::from(u8::try_from((color >> 16) & 0xff).expect("red channel fits in u8")) / 255.0;
    let g = f32::from(u8::try_from((color >> 8) & 0xff).expect("green channel fits in u8")) / 255.0;
    let b = f32::from(u8::try_from(color & 0xff).expect("blue channel fits in u8")) / 255.0;
    let a = if a == 0.0 && color != 0 { 1.0 } else { a };
    [r, g, b, a]
}
