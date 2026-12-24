use super::{IDENTITY_TRANSFORM, unpack_color};
use sniffer_core::math::Rect;

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct QuadInstanceData {
    pub rect_pos: [f32; 2],
    pub rect_size: [f32; 2],
    pub color: [f32; 4],
    pub border_color: [f32; 4],
    pub color_bottom: [f32; 4],
    pub shape_size: [f32; 2],
    pub is_circle: f32,
    pub is_shadow: f32,
    pub radius: f32,
    pub border_width: f32,
    pub shadow_blur: f32,
    pub is_gradient: f32,
    pub border_color_bottom: [f32; 4],
    /// Per-instance transform: `(scale, rotation in degrees, pivot_x,
    /// pivot_y)` with the pivot in rect-local pixels. Identity is
    /// [`IDENTITY_TRANSFORM`].
    pub transform: [f32; 4],
}

impl Default for QuadInstanceData {
    fn default() -> Self {
        Self {
            rect_pos: [0.0; 2],
            rect_size: [0.0; 2],
            color: [0.0; 4],
            border_color: [0.0; 4],
            color_bottom: [0.0; 4],
            shape_size: [0.0; 2],
            is_circle: 0.0,
            is_shadow: 0.0,
            radius: 0.0,
            border_width: 0.0,
            shadow_blur: 0.0,
            is_gradient: 0.0,
            border_color_bottom: [0.0; 4],
            transform: IDENTITY_TRANSFORM,
        }
    }
}

impl QuadInstanceData {
    #[must_use]
    pub fn new_dual_shadow(
        rect: Rect,
        radius: f32,
        elevation: f32,
        shadow_color: Option<u32>,
        global_alpha: f32,
    ) -> (Self, Rect) {
        let base_color = shadow_color.unwrap_or(0x4D00_0000);
        let col = unpack_color(base_color);
        let base_alpha = col[3] * global_alpha;

        let mut key_col = col;
        key_col[3] = base_alpha * 0.65;
        let key_blur = (elevation * 1.2).max(2.0);
        let key_offset_y = elevation * 0.75;

        let mut ambient_col = col;
        ambient_col[3] = base_alpha * 0.35;
        let ambient_blur = (elevation * 1.6).max(2.0);
        let ambient_spread = elevation * 0.1;

        // Effective SDF reach: outside this radius smoothstep is strictly 0.0
        let key_reach = key_offset_y + key_blur * 1.5;
        let ambient_reach = ambient_spread + ambient_blur * 1.5;
        let max_reach = key_reach.max(ambient_reach);

        // Maximum safe shadow padding (64px) to eliminate runaway fill-rate overdraw on mobile
        const MAX_SHADOW_PADDING: f32 = 64.0;
        let pad = (max_reach + 1.0).min(MAX_SHADOW_PADDING);

        let shadow_rect = Rect {
            x: rect.x - pad,
            y: rect.y - pad,
            width: rect.width + pad * 2.0,
            height: rect.height + pad * 2.0,
        };

        let instance = Self {
            rect_pos: [shadow_rect.x, shadow_rect.y],
            rect_size: [shadow_rect.width, shadow_rect.height],
            color: key_col,
            border_color: [0.0; 4],
            color_bottom: ambient_col,
            shape_size: [rect.width, rect.height],
            is_circle: 0.0,
            is_shadow: 2.0,
            radius,
            border_width: ambient_blur,
            shadow_blur: key_blur,
            is_gradient: key_offset_y,
            border_color_bottom: [0.0; 4],
            transform: IDENTITY_TRANSFORM,
        };

        (instance, shadow_rect)
    }
}

pub struct QuadBatch {
    pub instances: Vec<QuadInstanceData>,
    pub max_capacity: usize,
}

impl QuadBatch {
    pub const DEFAULT_MAX_CAPACITY: usize = 512;
    pub const INITIAL_CAPACITY: usize = 128;

    #[must_use]
    pub fn new(max_capacity: usize) -> Self {
        Self {
            instances: Vec::with_capacity(Self::INITIAL_CAPACITY.min(max_capacity)),
            max_capacity,
        }
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    #[inline]
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.instances.len() >= self.max_capacity
    }

    #[inline]
    pub fn push_instance(&mut self, instance: QuadInstanceData) -> bool {
        if self.is_full() {
            return false;
        }
        self.instances.push(instance);
        true
    }

    #[inline]
    pub fn clear(&mut self) {
        self.instances.clear();
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[QuadInstanceData] {
        &self.instances
    }

    /// Returns the raw byte representation of instances for OpenGL buffer upload.
    #[inline]
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: `QuadInstanceData` is a `#[repr(C)]` plain-old-data struct of `f32`
        // arrays with no padding or uninitialized bytes; `self.instances` is initialized.
        unsafe {
            std::slice::from_raw_parts(
                self.instances.as_ptr().cast::<u8>(),
                self.instances.len() * std::mem::size_of::<QuadInstanceData>(),
            )
        }
    }
}

impl Default for QuadBatch {
    fn default() -> Self {
        Self::new(Self::DEFAULT_MAX_CAPACITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quad_instance_data_layout() {
        assert_eq!(std::mem::size_of::<QuadInstanceData>(), 128);
        assert_eq!(std::mem::align_of::<QuadInstanceData>(), 4);

        let data = QuadInstanceData::default();
        let base = &raw const data as usize;

        // Verify that 8 attribute blocks (each vec4 = 16 bytes) align perfectly:
        // 1. a_bounds: rect_pos (8B) + rect_size (8B) = 16B at offset 0
        assert_eq!(&raw const data.rect_pos as usize - base, 0);
        assert_eq!(&raw const data.rect_size as usize - base, 8);

        // 2. a_color: color (16B) at offset 16
        assert_eq!(&raw const data.color as usize - base, 16);

        // 3. a_border_color: border_color (16B) at offset 32
        assert_eq!(&raw const data.border_color as usize - base, 32);

        // 4. a_color_bottom: color_bottom (16B) at offset 48
        assert_eq!(&raw const data.color_bottom as usize - base, 48);

        // 5. a_shape_info: shape_size (8B) + is_circle (4B) + is_shadow (4B) = 16B at offset 64
        assert_eq!(&raw const data.shape_size as usize - base, 64);
        assert_eq!(&raw const data.is_circle as usize - base, 72);
        assert_eq!(&raw const data.is_shadow as usize - base, 76);

        // 6. a_params: radius (4B) + border_width (4B) + shadow_blur (4B) + is_gradient (4B) = 16B at offset 80
        assert_eq!(&raw const data.radius as usize - base, 80);
        assert_eq!(&raw const data.border_width as usize - base, 84);
        assert_eq!(&raw const data.shadow_blur as usize - base, 88);
        assert_eq!(&raw const data.is_gradient as usize - base, 92);

        // 7. a_border_color_bottom: border_color_bottom (16B) at offset 96
        assert_eq!(&raw const data.border_color_bottom as usize - base, 96);

        // 8. a_transform: transform (scale, rotation, pivot) (16B) at offset 112
        assert_eq!(&raw const data.transform as usize - base, 112);
        assert_eq!(data.transform, IDENTITY_TRANSFORM);
    }

    #[test]
    fn test_quad_batch_management() {
        let mut batch = QuadBatch::new(4);
        assert!(batch.is_empty());
        assert_eq!(batch.len(), 0);
        assert!(!batch.is_full());
        assert_eq!(batch.as_slice().len(), 0);

        let inst = QuadInstanceData::default();
        assert!(batch.push_instance(inst));
        assert!(batch.push_instance(inst));
        assert!(batch.push_instance(inst));
        assert!(batch.push_instance(inst));
        assert_eq!(batch.len(), 4);
        assert!(batch.is_full());

        // Push beyond capacity fails
        assert!(!batch.push_instance(inst));
        assert_eq!(batch.len(), 4);

        // Raw byte representation size check: 4 instances * 128 bytes = 512 bytes
        assert_eq!(batch.as_bytes().len(), 4 * 128);

        // Clear preserves buffer allocation
        batch.clear();
        assert!(batch.is_empty());
        assert_eq!(batch.len(), 0);
        assert!(!batch.is_full());
        assert!(batch.instances.capacity() >= 4);
    }

    #[test]
    fn test_quad_instance_data_construction() {
        let rect = Rect::new(10.0, 20.0, 100.0, 50.0);
        let color_top = 0xFFFF_0000;
        let color_bottom = 0xFF00_00FF;
        let radius = 8.0;
        let border_width = 2.0;
        let border_color = 0xFF00_FF00;

        let col_top = unpack_color(color_top);
        let col_bot = unpack_color(color_bottom);
        let b_col = unpack_color(border_color);

        let instance = QuadInstanceData {
            rect_pos: [rect.x, rect.y],
            rect_size: [rect.width, rect.height],
            color: col_top,
            border_color: b_col,
            color_bottom: col_bot,
            shape_size: [rect.width, rect.height],
            is_circle: 0.0,
            is_shadow: 0.0,
            radius,
            border_width,
            shadow_blur: 0.0,
            is_gradient: 1.0,
            border_color_bottom: b_col,
            transform: IDENTITY_TRANSFORM,
        };

        assert_eq!(instance.rect_pos, [10.0, 20.0]);
        assert_eq!(instance.rect_size, [100.0, 50.0]);
        assert_eq!(instance.radius, 8.0);
        assert_eq!(instance.border_width, 2.0);
        assert_eq!(instance.is_gradient, 1.0);
        assert_eq!(instance.is_circle, 0.0);
        assert_eq!(instance.is_shadow, 0.0);
    }
}
