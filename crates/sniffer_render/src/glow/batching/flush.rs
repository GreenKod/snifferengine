use super::super::GlowRenderer;
use super::{IDENTITY_TRANSFORM, QuadInstanceData, decompose_to_instance_transform, unpack_color};
use glow::HasContext;
use sniffer_core::math::Rect;

impl GlowRenderer {
    /// Computes the per-instance transform for a rect from the current
    /// transform stack. Shape and image instances carry this instead of
    /// relying on a batch-wide uniform, so transform pushes and pops no
    /// longer break batches.
    #[must_use]
    pub fn current_instance_transform(&self, rect: &Rect) -> [f32; 4] {
        match self.transform_stack.last() {
            Some(matrix) => decompose_to_instance_transform(matrix, rect),
            None => IDENTITY_TRANSFORM,
        }
    }

    pub fn flush_shapes(&mut self) {
        if self.shape_batch.is_empty() {
            return;
        }

        // SAFETY: `self.gl` is current on the renderer thread; `shape_program` and
        // `shape_instance_vao`/`shape_instance_vbo` remain valid until teardown.
        unsafe {
            self.gl.use_program(Some(self.shape_program));
            self.ensure_shape_instance_vao();

            let u = &self.shape_uniforms;
            self.gl.uniform_1_i32(u.u_instanced.as_ref(), 1);
            self.gl.uniform_2_f32(
                u.u_resolution.as_ref(),
                self.resolution.0,
                self.resolution.1,
            );

            // Every instance carries its own per-instance transform, so
            // the batch-wide uniform stays identity regardless of the
            // transform scopes the instances were produced under.
            const IDENTITY_MATRIX: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
            self.gl
                .uniform_matrix_3_f32_slice(u.u_transform.as_ref(), false, &IDENTITY_MATRIX);

            self.upload_clip_uniforms(
                u.u_clip_rect.as_ref(),
                u.u_clip_radius.as_ref(),
                u.u_clip_inv_transform.as_ref(),
            );

            self.gl
                .bind_buffer(glow::ARRAY_BUFFER, Some(self.shape_instance_vbo));
            self.gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                self.shape_batch.as_bytes(),
                glow::DYNAMIC_DRAW,
            );

            let count = i32::try_from(self.shape_batch.len()).expect("instance count fits in i32");
            self.gl
                .draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count);

            self.shape_batch.clear();
        }
    }

    pub fn flush_images(&mut self) {
        if self.image_batch.is_empty() {
            return;
        }

        let Some(ref atlas) = self.icon_atlas else {
            self.image_batch.clear();
            return;
        };
        let atlas_tex = atlas.texture;

        // SAFETY: `self.gl` is current on the renderer thread; `image_program`,
        // `image_instance_vao`/`image_instance_vbo`, and `atlas_tex` remain valid.
        unsafe {
            self.gl.use_program(Some(self.image_program));
            self.ensure_image_instance_vao();

            let u = &self.image_uniforms;
            self.gl.uniform_1_i32(u.u_instanced.as_ref(), 1);
            self.gl.uniform_2_f32(
                u.u_resolution.as_ref(),
                self.resolution.0,
                self.resolution.1,
            );

            // Every image instance carries its own per-instance transform,
            // so the batch-wide uniform stays identity.
            const IDENTITY_MATRIX: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
            self.gl
                .uniform_matrix_3_f32_slice(u.u_transform.as_ref(), false, &IDENTITY_MATRIX);

            self.upload_clip_uniforms(
                u.u_clip_rect.as_ref(),
                u.u_clip_radius.as_ref(),
                u.u_clip_inv_transform.as_ref(),
            );

            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(atlas_tex));

            self.gl
                .bind_buffer(glow::ARRAY_BUFFER, Some(self.image_instance_vbo));
            self.gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                self.image_batch.as_bytes(),
                glow::DYNAMIC_DRAW,
            );

            let count =
                i32::try_from(self.image_batch.len()).expect("image instance count fits in i32");
            self.gl
                .draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count);

            self.image_batch.clear();
        }
    }

    pub(crate) fn draw_rect_impl(
        &mut self,
        rect: Rect,
        color: u32,
        radius: f32,
        border_width: f32,
        border_color: Option<u32>,
    ) {
        self.draw_rect_gradient_impl(rect, color, color, radius, border_width, border_color);
    }

    pub(crate) fn draw_rect_gradient_impl(
        &mut self,
        rect: Rect,
        color_top: u32,
        color_bottom: u32,
        radius: f32,
        border_width: f32,
        border_color: Option<u32>,
    ) {
        self.draw_rect_gradient_border_impl(
            rect,
            color_top,
            color_bottom,
            radius,
            border_width,
            border_color,
            border_color,
        );
    }

    pub(crate) fn draw_rect_gradient_border_impl(
        &mut self,
        rect: Rect,
        color_top: u32,
        color_bottom: u32,
        radius: f32,
        border_width: f32,
        border_top: Option<u32>,
        border_bottom: Option<u32>,
    ) {
        if self.shape_batch.is_full() {
            self.flush_shapes();
        }

        let mut col_top = unpack_color(color_top);
        let mut col_bot = unpack_color(color_bottom);
        col_top[3] *= self.global_alpha;
        col_bot[3] *= self.global_alpha;

        let b_top = border_top.or(border_bottom).unwrap_or(0);
        let b_bot = border_bottom.or(border_top).unwrap_or(0);
        let mut b_col_top = unpack_color(b_top);
        let mut b_col_bot = unpack_color(b_bot);
        b_col_top[3] *= self.global_alpha;
        b_col_bot[3] *= self.global_alpha;

        let is_gradient = if color_top == color_bottom && b_top == b_bot {
            0.0f32
        } else {
            1.0f32
        };

        let instance = QuadInstanceData {
            rect_pos: [rect.x, rect.y],
            rect_size: [rect.width, rect.height],
            color: col_top,
            border_color: b_col_top,
            color_bottom: col_bot,
            shape_size: [rect.width, rect.height],
            is_circle: 0.0,
            is_shadow: 0.0,
            radius,
            border_width,
            shadow_blur: 0.0,
            is_gradient,
            border_color_bottom: b_col_bot,
            transform: self.current_instance_transform(&rect),
        };

        let _ = self.shape_batch.push_instance(instance);
    }

    pub(crate) fn draw_shadow_impl(
        &mut self,
        rect: Rect,
        radius: f32,
        offset_y: f32,
        spread: f32,
        color: u32,
    ) {
        if (color & 0xFF00_0000 == 0) || self.global_alpha <= 0.001 {
            return;
        }

        let mut col = unpack_color(color);
        col[3] *= self.global_alpha;

        let blur = spread * 1.5;
        let reach = offset_y.abs() + spread + blur * 1.5;
        const MAX_SHADOW_PADDING: f32 = 64.0;
        let padding = (reach + 1.0).min(MAX_SHADOW_PADDING);

        let shadow_rect = Rect {
            x: rect.x - spread - padding,
            y: rect.y + offset_y - spread - padding,
            width: spread.mul_add(2.0, rect.width) + padding * 2.0,
            height: spread.mul_add(2.0, rect.height) + padding * 2.0,
        };

        // Clip container culling: discard if completely outside active clip
        if self.transform_stack.is_empty() {
            if let Some(clip) = self.clip_stack.last() {
                let clip_rect = clip.rect;
                if shadow_rect.x > clip_rect.x + clip_rect.width
                    || shadow_rect.x + shadow_rect.width < clip_rect.x
                    || shadow_rect.y > clip_rect.y + clip_rect.height
                    || shadow_rect.y + shadow_rect.height < clip_rect.y
                {
                    return;
                }
            }
        }

        let shape_size_x = spread.mul_add(2.0, rect.width);
        let shape_size_y = spread.mul_add(2.0, rect.height);

        let instance = QuadInstanceData {
            rect_pos: [shadow_rect.x, shadow_rect.y],
            rect_size: [shadow_rect.width, shadow_rect.height],
            color: col,
            border_color: [0.0; 4],
            color_bottom: col,
            shape_size: [shape_size_x, shape_size_y],
            is_circle: 0.0,
            is_shadow: 1.0,
            radius: radius + spread,
            border_width: 0.0,
            shadow_blur: blur,
            is_gradient: 0.0,
            border_color_bottom: [0.0; 4],
            transform: self.current_instance_transform(&shadow_rect),
        };

        if self.shape_batch.is_full() {
            self.flush_shapes();
        }
        let _ = self.shape_batch.push_instance(instance);
    }

    pub(crate) fn draw_elevation_shadow_impl(
        &mut self,
        rect: Rect,
        radius: f32,
        elevation: f32,
        shadow_color: Option<u32>,
    ) {
        if elevation <= 0.0 || self.global_alpha <= 0.001 {
            return;
        }

        if let Some(c) = shadow_color {
            if c & 0xFF00_0000 == 0 {
                return;
            }
        }

        let (mut instance, shadow_rect) = QuadInstanceData::new_dual_shadow(
            rect,
            radius,
            elevation,
            shadow_color,
            self.global_alpha,
        );
        instance.transform = self.current_instance_transform(&shadow_rect);

        // Clip container culling: discard if completely outside active clip
        if self.transform_stack.is_empty() {
            if let Some(clip) = self.clip_stack.last() {
                let clip_rect = clip.rect;
                if shadow_rect.x > clip_rect.x + clip_rect.width
                    || shadow_rect.x + shadow_rect.width < clip_rect.x
                    || shadow_rect.y > clip_rect.y + clip_rect.height
                    || shadow_rect.y + shadow_rect.height < clip_rect.y
                {
                    return;
                }
            }
        }

        if self.shape_batch.is_full() {
            self.flush_shapes();
        }
        let _ = self.shape_batch.push_instance(instance);
    }

    pub(crate) fn draw_circle_impl(&mut self, cx: f32, cy: f32, radius: f32, color: u32) {
        self.flush_shapes();

        let mut col = unpack_color(color);
        col[3] *= self.global_alpha;
        // SAFETY: `self.gl` is current on the renderer thread; `shape_program` and
        // `quad_vertex_array` remain valid until teardown.
        unsafe {
            self.gl.use_program(Some(self.shape_program));
            self.ensure_quad_vao();

            let u = &self.shape_uniforms;
            self.gl.uniform_1_i32(u.u_instanced.as_ref(), 0);

            let rect = Rect {
                x: cx - radius,
                y: cy - radius,
                width: radius * 2.0,
                height: radius * 2.0,
            };

            self.gl.uniform_2_f32(
                u.u_resolution.as_ref(),
                self.resolution.0,
                self.resolution.1,
            );
            self.gl.uniform_2_f32(u.u_rect_pos.as_ref(), rect.x, rect.y);
            self.gl
                .uniform_2_f32(u.u_rect_size.as_ref(), rect.width, rect.height);
            self.gl
                .uniform_2_f32(u.u_shape_size.as_ref(), rect.width, rect.height);
            self.gl
                .uniform_4_f32(u.u_color.as_ref(), col[0], col[1], col[2], col[3]);
            self.gl.uniform_1_f32(u.u_radius.as_ref(), radius);
            self.gl.uniform_1_f32(u.u_is_circle.as_ref(), 1.0);
            self.gl.uniform_1_f32(u.u_is_shadow.as_ref(), 0.0);

            let Some(t) = self.transform_stack.last() else {
                crate::dev_err!("transform_stack empty in draw_circle — missing push_transform");
                return;
            };
            self.gl
                .uniform_matrix_3_f32_slice(u.u_transform.as_ref(), false, t);

            self.upload_clip_uniforms(
                u.u_clip_rect.as_ref(),
                u.u_clip_radius.as_ref(),
                u.u_clip_inv_transform.as_ref(),
            );

            self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }
}
