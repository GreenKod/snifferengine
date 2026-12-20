use super::{GlowRenderer, batching, f32_to_i32, text};
use crate::text::font_atlas;
use glow::HasContext;
use sniffer_core::math::Rect;
use sniffer_core::render::{ClipRegion, Renderer};

impl Renderer for GlowRenderer {
    fn clear(&mut self, color: u32) {
        let col = batching::unpack_color(color);
        // SAFETY: `self.gl` is current on the renderer thread.
        unsafe {
            self.gl.clear_color(col[0], col[1], col[2], col[3]);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }

    fn draw_rect(
        &mut self,
        rect: Rect,
        color: u32,
        radius: f32,
        border_width: f32,
        border_color: Option<u32>,
    ) {
        self.draw_rect_impl(rect, color, radius, border_width, border_color);
    }

    fn draw_rect_gradient(
        &mut self,
        rect: Rect,
        color_top: u32,
        color_bottom: u32,
        radius: f32,
        border_width: f32,
        border_color: Option<u32>,
    ) {
        self.draw_rect_gradient_impl(
            rect,
            color_top,
            color_bottom,
            radius,
            border_width,
            border_color,
        );
    }

    fn draw_rect_gradient_border(
        &mut self,
        rect: Rect,
        color_top: u32,
        color_bottom: u32,
        radius: f32,
        border_width: f32,
        border_top: u32,
        border_bottom: u32,
    ) {
        self.draw_rect_gradient_border_impl(
            rect,
            color_top,
            color_bottom,
            radius,
            border_width,
            Some(border_top),
            Some(border_bottom),
        );
    }

    fn draw_shadow(&mut self, rect: Rect, radius: f32, offset_y: f32, spread: f32, color: u32) {
        self.draw_shadow_impl(rect, radius, offset_y, spread, color);
    }

    fn draw_elevation_shadow(
        &mut self,
        rect: Rect,
        radius: f32,
        elevation: f32,
        shadow_color: Option<u32>,
    ) {
        self.draw_elevation_shadow_impl(rect, radius, elevation, shadow_color);
    }

    fn draw_circle(&mut self, cx: f32, cy: f32, radius: f32, color: u32) {
        self.draw_circle_impl(cx, cy, radius, color);
    }

    fn draw_text(&mut self, text: &str, x: f32, y: f32, size: f32, color: u32) {
        text::draw_text_impl(self, text, x, y, size, color);
    }

    fn begin_frame(&mut self, width: f32, height: f32) {
        self.resolution = (width, height);
        self.cached_blur_texture = None;
        self.texture_cache.current_frame = self.texture_cache.current_frame.wrapping_add(1);
        // SAFETY: `self.gl` is current on the renderer thread.
        unsafe {
            self.gl
                .viewport(0, 0, f32_to_i32(width), f32_to_i32(height));
            self.gl.enable(glow::BLEND);
            self.gl
                .blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
    }

    fn end_frame(&mut self) {
        self.flush_shapes();
        self.flush_images();
        self.flush_text();
        // SAFETY: `self.gl` is current on the renderer thread.
        unsafe {
            self.ensure_quad_vao();
        }
    }

    fn flush(&mut self) {
        self.flush_shapes();
        self.flush_images();
        self.flush_text();
    }

    fn set_clip_rect(&mut self, rect: Rect) {
        self.flush_shapes();
        self.flush_text();
        self.flush_images();
        self.clip_stack.clear();
        self.push_clip_region(ClipRegion::from_rect(rect));
    }

    fn clear_clip_rect(&mut self) {
        self.flush_shapes();
        self.flush_text();
        self.flush_images();
        self.clip_stack.clear();
        self.apply_current_clip();
    }

    fn push_clip_region(&mut self, region: ClipRegion) {
        self.flush_shapes();
        self.flush_text();
        self.flush_images();
        self.clip_stack.push(region);
        self.apply_current_clip();
    }

    fn current_clip(&self) -> Option<&ClipRegion> {
        self.clip_stack.last()
    }

    fn push_clip_rect(&mut self, rect: Rect, radius: f32) {
        let current_transform = self
            .transform_stack
            .last()
            .copied()
            .unwrap_or(ClipRegion::IDENTITY_TRANSFORM);
        let region = ClipRegion::new(rect, radius, current_transform);
        self.push_clip_region(region);
    }

    fn pop_clip_rect(&mut self) {
        self.flush_shapes();
        self.flush_text();
        self.flush_images();
        self.clip_stack.pop();
        self.apply_current_clip();
    }

    fn push_transform(&mut self, cx: f32, cy: f32, scale: f32, rotate: f32, tx: f32, ty: f32) {
        let is_identity =
            (scale - 1.0).abs() < 1e-4 && rotate.abs() < 1e-4 && tx.abs() < 1e-4 && ty.abs() < 1e-4;

        // No batch flushes: every shape and image instance carries its own
        // decomposed transform through `a_transform`; text tracks its own
        // transform change in `draw_text_impl` and flushes there.
        if is_identity {
            let current = self
                .transform_stack
                .last()
                .copied()
                .unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
            self.transform_stack.push(current);
            return;
        }

        let p = self
            .transform_stack
            .last()
            .copied()
            .unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);

        let rot_rad = rotate.to_radians();
        let c = rot_rad.cos() * scale;
        let s = rot_rad.sin() * scale;

        let b0 = c;
        let b1 = s;
        let b3 = -s;
        let b4 = c;

        let b6 = cx + tx - (c * cx - s * cy);
        let b7 = cy + ty - (s * cx + c * cy);

        let res = [
            b1.mul_add(p[3], p[0] * b0),
            b1.mul_add(p[4], p[1] * b0),
            b1.mul_add(p[5], p[2] * b0),
            b4.mul_add(p[3], p[0] * b3),
            b4.mul_add(p[4], p[1] * b3),
            b4.mul_add(p[5], p[2] * b3),
            p[6] + b7.mul_add(p[3], p[0] * b6),
            p[7] + b7.mul_add(p[4], p[1] * b6),
            p[8] + b7.mul_add(p[5], p[2] * b6),
        ];

        self.transform_stack.push(res);
    }

    fn pop_transform(&mut self) {
        // No batch flushes: instances carry their own transforms and text
        // manages its own transform-change detection.
        if self.transform_stack.len() > 1 {
            self.transform_stack.pop();
        }
    }

    fn set_global_alpha(&mut self, alpha: f32) {
        // Shapes, text and batched images all apply global_alpha per-vertex/instance at push time.
        // Updating global_alpha does NOT alter shader programs or pipeline state.
        // Therefore, flushing shape/text/image batches here is completely unnecessary and destroys batching!
        self.global_alpha = alpha;
    }

    fn load_image(&mut self, id: &str, rgba_pixels: &[u8], width: u32, height: u32) {
        self.load_image_impl(id, rgba_pixels, width, height);
    }

    fn has_image(&self, id: &str) -> bool {
        self.has_image_impl(id)
    }

    fn alias_image(&mut self, alias: &str, canonical: &str) {
        self.alias_image_impl(alias, canonical);
    }

    fn load_wallpaper(&mut self, rgba_pixels: &[u8], width: u32, height: u32) {
        self.load_wallpaper_impl(rgba_pixels, width, height);
        // Pre-blur the wallpaper for Android's frosted-glass backdrop so
        // every frame pays zero blur cost (Stage 3.3).
        #[cfg(target_os = "android")]
        {
            self.pre_blur_wallpaper_impl();
        }
    }

    fn draw_wallpaper(&mut self, width: f32, height: f32) {
        self.flush_shapes();
        self.flush_text();
        self.draw_wallpaper_impl(width, height);
    }

    fn draw_backdrop_blur(&mut self, rect: Rect, radius: f32, blur_radius: f32, tint: Option<u32>) {
        if blur_radius <= 0.0 {
            return;
        }

        #[cfg(target_os = "android")]
        {
            // On mobile TBDR GPUs, the per-frame framebuffer capture and
            // multi-pass Kawase blur that the desktop path uses would create
            // a 20ms GPU pipeline stall. Instead, the wallpaper was blurred
            // once at load time (pre_blur_wallpaper_impl) into a small FBO
            // texture; each frame just binds that texture through the glass
            // shader — zero blit, zero per-frame blur passes.
            //
            // If the pre-blurred texture is not yet available (e.g. no
            // wallpaper loaded), fall back to the acrylic tint so the
            // backdrop never renders as a transparent hole.
            let blurred = match self.blurred_wallpaper_texture {
                Some(tex) => tex,
                None => {
                    let glass_tint = tint.unwrap_or(0xCC0F_172A);
                    self.draw_rect(rect, glass_tint, radius, 0.0, None);
                    return;
                }
            };

            self.flush_shapes();
            self.flush_text();

            // SAFETY: `self.gl` is current on the renderer thread; `glass_program` and
            // pre-blurred `blurred` texture remain valid until teardown.
            unsafe {
                self.ensure_quad_vao();
                self.gl.viewport(
                    0,
                    0,
                    f32_to_i32(self.resolution.0),
                    f32_to_i32(self.resolution.1),
                );

                self.gl.use_program(Some(self.glass_program));

                if let Some(loc) = &self.glass_uniforms.u_resolution {
                    self.gl
                        .uniform_2_f32(Some(loc), self.resolution.0, self.resolution.1);
                }
                if let Some(loc) = &self.glass_uniforms.u_rect_pos {
                    self.gl.uniform_2_f32(Some(loc), rect.x, rect.y);
                }
                if let Some(loc) = &self.glass_uniforms.u_rect_size {
                    self.gl.uniform_2_f32(Some(loc), rect.width, rect.height);
                }
                if let Some(loc) = &self.glass_uniforms.u_radius {
                    self.gl.uniform_1_f32(Some(loc), radius);
                }
                let tint_col = tint.map_or([0.0, 0.0, 0.0, 0.0], batching::unpack_color);
                if let Some(loc) = &self.glass_uniforms.u_tint_color {
                    self.gl.uniform_4_f32(
                        Some(loc),
                        tint_col[0],
                        tint_col[1],
                        tint_col[2],
                        tint_col[3],
                    );
                }
                if let Some(loc) = &self.glass_uniforms.u_global_alpha {
                    self.gl.uniform_1_f32(Some(loc), self.global_alpha);
                }

                // The glass shader draws a rounded-corner composite of the
                // blurred backdrop; with a pre-blurred source there is no
                // per-frame capture or multi-pass cost.
                const IDENTITY_MATRIX: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                if let Some(loc) = &self.glass_uniforms.u_transform {
                    self.gl
                        .uniform_matrix_3_f32_slice(Some(loc), false, &IDENTITY_MATRIX);
                }

                self.upload_clip_uniforms(
                    self.glass_uniforms.u_clip_rect.as_ref(),
                    self.glass_uniforms.u_clip_radius.as_ref(),
                    self.glass_uniforms.u_clip_inv_transform.as_ref(),
                );

                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_texture(glow::TEXTURE_2D, Some(blurred));
                if let Some(loc) = &self.glass_uniforms.u_blur_texture {
                    self.gl.uniform_1_i32(Some(loc), 0);
                }

                self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

                self.gl.bind_texture(glow::TEXTURE_2D, None);
            }
        }

        #[cfg(not(target_os = "android"))]
        {
            self.flush_shapes();
            self.flush_text();

            let screen_w = f32_to_i32(self.resolution.0);
            let screen_h = f32_to_i32(self.resolution.1);

            if screen_w <= 0 || screen_h <= 0 {
                return;
            }

            // SAFETY: `self.gl` is current on the renderer thread.
            unsafe {
                self.ensure_quad_vao();
            }

            let blurred_tex = if let Some(tex) = self.cached_blur_texture {
                Some(tex)
            } else {
                #[cfg(target_os = "android")]
                let factor = 0.20_f32;
                #[cfg(not(target_os = "android"))]
                let factor = 0.5_f32;

                if self
                    .ensure_blur_pipeline(screen_w, screen_h, factor)
                    .is_ok()
                    && let Some(ref pipeline) = self.blur_pipeline
                {
                    // SAFETY: `self.gl` is current on the renderer thread; `pipeline`
                    // and `blur_program` belong to this renderer.
                    unsafe {
                        pipeline.capture_screen(&self.gl, screen_w, screen_h);
                        #[cfg(target_os = "android")]
                        let passes =
                            super::blur::BlurPipeline::optimal_pass_count(blur_radius).min(2);
                        #[cfg(not(target_os = "android"))]
                        let passes = super::blur::BlurPipeline::optimal_pass_count(blur_radius);
                        let tex = pipeline.execute_kawase_blur(
                            &self.gl,
                            self.quad_vertex_array,
                            self.blur_program,
                            &self.blur_uniforms,
                            passes,
                            blur_radius,
                        );
                        self.cached_blur_texture = Some(tex);
                        Some(tex)
                    }
                } else {
                    None
                }
            };

            if let Some(blurred_tex) = blurred_tex {
                // SAFETY: `self.gl` is current on the renderer thread; `glass_program`
                // and `blurred_tex` belong to this renderer.
                unsafe {
                    self.gl.viewport(0, 0, screen_w, screen_h);
                    self.ensure_quad_vao();

                    self.gl.use_program(Some(self.glass_program));

                    if let Some(loc) = &self.glass_uniforms.u_resolution {
                        self.gl
                            .uniform_2_f32(Some(loc), self.resolution.0, self.resolution.1);
                    }
                    if let Some(loc) = &self.glass_uniforms.u_rect_pos {
                        self.gl.uniform_2_f32(Some(loc), rect.x, rect.y);
                    }
                    if let Some(loc) = &self.glass_uniforms.u_rect_size {
                        self.gl.uniform_2_f32(Some(loc), rect.width, rect.height);
                    }
                    if let Some(loc) = &self.glass_uniforms.u_radius {
                        self.gl.uniform_1_f32(Some(loc), radius);
                    }
                    let tint_col = tint.map_or([0.0, 0.0, 0.0, 0.0], batching::unpack_color);
                    if let Some(loc) = &self.glass_uniforms.u_tint_color {
                        self.gl.uniform_4_f32(
                            Some(loc),
                            tint_col[0],
                            tint_col[1],
                            tint_col[2],
                            tint_col[3],
                        );
                    }
                    if let Some(loc) = &self.glass_uniforms.u_global_alpha {
                        self.gl.uniform_1_f32(Some(loc), self.global_alpha);
                    }
                    if let Some(loc) = &self.glass_uniforms.u_transform
                        && let Some(mat) = self.transform_stack.last()
                    {
                        self.gl.uniform_matrix_3_f32_slice(Some(loc), false, mat);
                    }

                    self.upload_clip_uniforms(
                        self.glass_uniforms.u_clip_rect.as_ref(),
                        self.glass_uniforms.u_clip_radius.as_ref(),
                        self.glass_uniforms.u_clip_inv_transform.as_ref(),
                    );

                    self.gl.active_texture(glow::TEXTURE0);
                    self.gl.bind_texture(glow::TEXTURE_2D, Some(blurred_tex));
                    if let Some(loc) = &self.glass_uniforms.u_blur_texture {
                        self.gl.uniform_1_i32(Some(loc), 0);
                    }

                    self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

                    self.gl.bind_texture(glow::TEXTURE_2D, None);
                }
            }
        }
    }

    fn draw_image(
        &mut self,
        id: &str,
        rect: Rect,
        radius: f32,
        object_fit: sniffer_core::style::ObjectFit,
    ) {
        self.draw_image_impl(id, rect, radius, object_fit);
    }

    fn measure_text(&self, text: &str, size: f32) -> f32 {
        self.font_atlas.as_ref().map_or_else(
            || {
                let char_width = size;
                let gap = size * 0.1;
                #[allow(clippy::cast_precision_loss)]
                let count = text.chars().count() as f32;
                if count > 0.0 {
                    (char_width + gap).mul_add(count, -gap)
                } else {
                    0.0
                }
            },
            |atlas| font_atlas::estimate_text_width(atlas, text, size),
        )
    }

    fn text_ascent(&self, size: f32) -> f32 {
        self.font_atlas.as_ref().map_or(size * 0.75, |atlas| {
            let scale = size / atlas.rasterize_size;
            atlas.ascent * scale
        })
    }
}

impl GlowRenderer {
    pub(crate) fn apply_current_clip(&mut self) {
        if self.clip_stack.is_empty() {
            // SAFETY: `self.gl` is current on the renderer thread.
            unsafe {
                self.gl.disable(glow::SCISSOR_TEST);
            }
        } else {
            let mut combined_bounds = self.clip_stack[0].screen_bounds();
            for region in &self.clip_stack[1..] {
                combined_bounds = region.intersect_screen_bounds(combined_bounds);
            }

            // SAFETY: `self.gl` is current on the renderer thread.
            unsafe {
                self.gl.enable(glow::SCISSOR_TEST);
                let y = self.resolution.1 - combined_bounds.y - combined_bounds.height;
                self.gl.scissor(
                    f32_to_i32(combined_bounds.x),
                    f32_to_i32(y),
                    f32_to_i32(combined_bounds.width),
                    f32_to_i32(combined_bounds.height),
                );
            }
        }
    }

    #[must_use]
    pub fn active_sdf_clip(&self) -> Option<ClipRegion> {
        self.clip_stack
            .iter()
            .rev()
            .find(|c| c.is_rounded())
            .copied()
    }

    #[must_use]
    pub fn sdf_clip_data(&self) -> SdfClipData {
        if let Some(clip) = self.active_sdf_clip() {
            SdfClipData {
                rect: [clip.rect.x, clip.rect.y, clip.rect.width, clip.rect.height],
                radius: clip.radius,
                inv_transform: clip.inverse_transform(),
            }
        } else {
            SdfClipData::DISABLED
        }
    }

    pub(crate) unsafe fn upload_clip_uniforms(
        &self,
        u_rect: Option<&glow::UniformLocation>,
        u_radius: Option<&glow::UniformLocation>,
        u_inv_transform: Option<&glow::UniformLocation>,
    ) {
        let clip_data = self.sdf_clip_data();
        if let Some(loc) = u_rect {
            // SAFETY: `self.gl` is current and caller bound the program owning `loc`.
            unsafe {
                self.gl.uniform_4_f32(
                    Some(loc),
                    clip_data.rect[0],
                    clip_data.rect[1],
                    clip_data.rect[2],
                    clip_data.rect[3],
                );
            }
        }
        if let Some(loc) = u_radius {
            // SAFETY: `self.gl` is current and caller bound the program owning `loc`.
            unsafe {
                self.gl.uniform_1_f32(Some(loc), clip_data.radius);
            }
        }
        if let Some(loc) = u_inv_transform {
            // SAFETY: `self.gl` is current and caller bound the program owning `loc`.
            unsafe {
                self.gl
                    .uniform_matrix_3_f32_slice(Some(loc), false, &clip_data.inv_transform);
            }
        }
    }
}

/// Active SDF clipping payload uploaded to fragment shaders for antialiased rounded clipping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfClipData {
    pub rect: [f32; 4],
    pub radius: f32,
    pub inv_transform: [f32; 9],
}

impl SdfClipData {
    pub const DISABLED: Self = Self {
        rect: [0.0, 0.0, 0.0, 0.0],
        radius: -1.0,
        inv_transform: ClipRegion::IDENTITY_TRANSFORM,
    };

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.radius >= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sdf_clip_data_disabled_state() {
        let disabled = SdfClipData::DISABLED;
        assert!(!disabled.is_active());
        assert_eq!(disabled.radius, -1.0);
        assert_eq!(disabled.inv_transform, ClipRegion::IDENTITY_TRANSFORM);
    }

    #[test]
    fn test_sdf_clip_data_active_state() {
        let active = SdfClipData {
            rect: [10.0, 20.0, 100.0, 50.0],
            radius: 12.0,
            inv_transform: ClipRegion::IDENTITY_TRANSFORM,
        };
        assert!(active.is_active());
        assert_eq!(active.radius, 12.0);
    }
}
