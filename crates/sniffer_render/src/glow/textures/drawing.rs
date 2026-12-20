use super::cache::MemoryTrimLevel;
use crate::glow::GlowRenderer;
use glow::HasContext;
use sniffer_core::math::Rect;
#[allow(unused_imports)]
use sniffer_core::render::Renderer;

impl GlowRenderer {
    #[allow(
        clippy::cast_precision_loss,
        clippy::too_many_lines,
        clippy::cast_possible_truncation
    )]
    pub(crate) fn load_image_impl(
        &mut self,
        id: &str,
        rgba_pixels: &[u8],
        width: u32,
        height: u32,
    ) {
        // Resolve aliases first so both IDs share one texture.
        let resolved_id = self.image_aliases.resolve_owned(id);
        let id = resolved_id.as_str();

        let new_size = (width * height * 4) as usize;
        let w_f32 = width as f32;
        let h_f32 = height as f32;

        if width <= super::atlas::IconAtlas::MAX_ICON_DIM
            && height <= super::atlas::IconAtlas::MAX_ICON_DIM
            && id != "__system_wallpaper__"
        {
            if let Some(ref mut atlas) = self.icon_atlas {
                // SAFETY: `self.gl` is current on the renderer thread; `atlas` checks
                // dimensions and `rgba_pixels` holds packed RGBA data.
                if unsafe { atlas.upload(&self.gl, id, rgba_pixels, width, height) }.is_ok() {
                    return;
                }
            }
        }

        let current_frame = self.texture_cache.current_frame;
        if let Some(existing) = self.texture_cache.get_mut(id) {
            existing.last_frame = current_frame;
            if (existing.width - w_f32).abs() < f32::EPSILON
                && (existing.height - h_f32).abs() < f32::EPSILON
            {
                return;
            }
        }

        if let Some(removed) = self.texture_cache.remove(id) {
            // SAFETY: `self.gl` is current and owns `removed.texture`.
            unsafe {
                self.gl.delete_texture(removed.texture);
            }
            self.texture_cache.total_vram_bytes = self
                .texture_cache
                .total_vram_bytes
                .saturating_sub(removed.size_bytes);
        }

        // SAFETY: `self.gl` is current on the renderer thread; evicts and replaces
        // textures belonging to this GL context with bounds-checked RGBA bytes.
        unsafe {
            let current_frame = self.texture_cache.current_frame;
            while (self.texture_cache.total_vram_bytes + new_size
                > self.texture_cache.max_vram_bytes
                || self.texture_cache.len() >= self.texture_cache.max_textures)
                && self.texture_cache.len() > 1
            {
                if let Some(evict_key) = self.texture_cache.pop_lru_candidate(true, current_frame) {
                    if let Some(removed) = self.texture_cache.remove(&evict_key) {
                        self.gl.delete_texture(removed.texture);
                        self.texture_cache.total_vram_bytes = self
                            .texture_cache
                            .total_vram_bytes
                            .saturating_sub(removed.size_bytes);
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }

            let (Ok(w_i32), Ok(h_i32)) = (i32::try_from(width), i32::try_from(height)) else {
                crate::dev_err!(
                    "Texture dimensions ({width}x{height}) exceed i32 range for '{id}'"
                );
                return;
            };
            let Ok(tex) = self.gl.create_texture() else {
                crate::dev_err!("GPU OOM: failed to allocate texture for '{id}'");
                return;
            };
            self.gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA.cast_signed(),
                w_i32,
                h_i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(rgba_pixels)),
            );
            if width > 256 || height > 256 {
                self.gl.generate_mipmap(glow::TEXTURE_2D);
                self.gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::LINEAR_MIPMAP_LINEAR.cast_signed(),
                );
            } else {
                self.gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::LINEAR.cast_signed(),
                );
            }
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR.cast_signed(),
            );
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE.cast_signed(),
            );
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE.cast_signed(),
            );

            self.texture_cache.total_vram_bytes += new_size;
            let old_tex = self
                .texture_cache
                .insert(id.to_string(), tex, w_f32, h_f32, new_size);
            if let Some(old) = old_tex {
                self.gl.delete_texture(old.texture);
                self.texture_cache.total_vram_bytes = self
                    .texture_cache
                    .total_vram_bytes
                    .saturating_sub(old.size_bytes);
            }
        }
    }

    /// Registers `alias` as another name for `canonical`.
    ///
    /// Any texture previously uploaded under the alias is dropped so the alias
    /// never keeps a duplicate GPU allocation alive.
    pub(crate) fn alias_image_impl(&mut self, alias: &str, canonical: &str) {
        if alias.is_empty() || alias == canonical {
            return;
        }

        if let Some(removed) = self.texture_cache.remove(alias) {
            // SAFETY: `self.gl` is current and owns `removed.texture`.
            unsafe {
                self.gl.delete_texture(removed.texture);
            }
            self.texture_cache.total_vram_bytes = self
                .texture_cache
                .total_vram_bytes
                .saturating_sub(removed.size_bytes);
        }

        self.image_aliases.set(alias, canonical);
    }

    pub(crate) fn has_image_impl(&self, id: &str) -> bool {
        let id = self.image_aliases.resolve(id);
        self.icon_atlas.as_ref().is_some_and(|a| a.contains(id))
            || self.texture_cache.contains_key(id)
    }

    pub fn trim_memory_level(&mut self, level: MemoryTrimLevel) {
        // SAFETY: `self.gl` is current on the renderer thread; deletes textures and
        // pipelines owned by this renderer.
        unsafe {
            match level {
                MemoryTrimLevel::Normal => {
                    let current_frame = self.texture_cache.current_frame;
                    while self.texture_cache.total_vram_bytes > self.texture_cache.max_vram_bytes
                        && self.texture_cache.len() > 1
                    {
                        if let Some(key) = self.texture_cache.pop_lru_candidate(true, current_frame)
                        {
                            if let Some(removed) = self.texture_cache.remove(&key) {
                                self.gl.delete_texture(removed.texture);
                                self.texture_cache.total_vram_bytes = self
                                    .texture_cache
                                    .total_vram_bytes
                                    .saturating_sub(removed.size_bytes);
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                MemoryTrimLevel::Moderate => {
                    let current_frame = self.texture_cache.current_frame;
                    let target = self.texture_cache.max_vram_bytes / 2;
                    while self.texture_cache.total_vram_bytes > target
                        && self.texture_cache.len() > 1
                    {
                        if let Some(key) = self.texture_cache.pop_lru_candidate(true, current_frame)
                        {
                            if let Some(removed) = self.texture_cache.remove(&key) {
                                self.gl.delete_texture(removed.texture);
                                self.texture_cache.total_vram_bytes = self
                                    .texture_cache
                                    .total_vram_bytes
                                    .saturating_sub(removed.size_bytes);
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                MemoryTrimLevel::Critical => {
                    let mut keys_to_delete = Vec::new();
                    let current_frame = self.texture_cache.current_frame;
                    while let Some(key) = self
                        .texture_cache
                        .pop_lru_candidate(true, current_frame + 1)
                    {
                        if key.as_str() == "__system_wallpaper__" {
                            break;
                        }
                        keys_to_delete.push(key);
                    }
                    for key in keys_to_delete {
                        if let Some(removed) = self.texture_cache.remove(&key) {
                            self.gl.delete_texture(removed.texture);
                            self.texture_cache.total_vram_bytes = self
                                .texture_cache
                                .total_vram_bytes
                                .saturating_sub(removed.size_bytes);
                        }
                    }
                    if let Some(mut pipeline) = self.blur_pipeline.take() {
                        pipeline.destroy(&self.gl);
                    }
                    // Keep icon_atlas intact! IconAtlas is a single fixed-size texture (2048x2048)
                    // whose VRAM footprint is constant. Clearing it only wipes the region metadata
                    // without releasing GL memory, causing needless visual pop-in when returning
                    // from background apps like YouTube.
                }
            }
        }
    }

    #[allow(dead_code)]
    pub(crate) fn load_encrypted_image_in_place(
        &mut self,
        id: &str,
        encrypted_bytes: &mut [u8],
        key: u8,
        width: u32,
        height: u32,
    ) {
        for b in encrypted_bytes.iter_mut() {
            *b ^= key;
        }
        self.load_image_impl(id, encrypted_bytes, width, height);
    }

    pub(crate) fn load_wallpaper_impl(&mut self, rgba_pixels: &[u8], width: u32, height: u32) {
        // SAFETY: `self.gl` is current and owns any cached wallpaper textures.
        unsafe {
            if let Some(removed) = self.texture_cache.remove("__system_wallpaper__") {
                self.gl.delete_texture(removed.texture);
                self.texture_cache.total_vram_bytes = self
                    .texture_cache
                    .total_vram_bytes
                    .saturating_sub(removed.size_bytes);
            }
            // Drop the stale pre-blurred texture so the next backdrop blur
            // regenerates it from the fresh wallpaper.
            if let Some(old) = self.blurred_wallpaper_texture.take() {
                self.gl.delete_texture(old);
            }
        }
        self.load_image_impl("__system_wallpaper__", rgba_pixels, width, height);
    }

    /// Generates the pre-blurred wallpaper texture used by Android's
    /// frosted-glass backdrop blur.
    ///
    /// The wallpaper is rendered once into a small ping-pong FBO pair
    /// (capped at 360px on the longest axis) and blurred with two Kawase
    /// passes. Per-frame `draw_backdrop_blur` calls then just bind the
    /// cached texture through the glass shader — zero blit, zero per-frame
    /// blur passes, zero batch-breaking captures on TBDR mobile GPUs.
    #[cfg(target_os = "android")]
    pub(crate) fn pre_blur_wallpaper_impl(&mut self) {
        let Some(handle) = self.texture_cache.get_mut("__system_wallpaper__") else {
            return;
        };
        let wallpaper_tex = handle.texture;
        let wp_w = handle.width.max(1.0) as i32;
        let wp_h = handle.height.max(1.0) as i32;

        // Small FBO pair (capped at 360px — the Android blur pipeline cap).
        let scale = (360.0_f32 / wp_w.max(wp_h) as f32).min(1.0);
        let blur_w = ((wp_w as f32) * scale).max(1.0) as i32;
        let blur_h = ((wp_h as f32) * scale).max(1.0) as i32;

        if self.ensure_blur_pipeline(blur_w, blur_h, 1.0).is_err() {
            return;
        }

        let Some(ref pipeline) = self.blur_pipeline else {
            return;
        };

        // SAFETY: `self.gl` is current on the renderer thread; `pipeline`, `wallpaper_tex`,
        // and `self.blur_program` are valid on this GL context.
        unsafe {
            // Render the wallpaper into fbo_a at the small resolution (the
            // first Kawase pass doubles as a downsample).
            pipeline.render_kawase_pass(
                &self.gl,
                self.quad_vertex_array,
                self.blur_program,
                &self.blur_uniforms,
                wallpaper_tex,
                pipeline.fbo_for(crate::glow::blur::PingPongTarget::A),
                1.0 / (blur_w as f32),
                1.0 / (blur_h as f32),
            );

            // Two more Kawase passes for a soft frosted-glass blur.
            let blurred = pipeline.execute_kawase_blur(
                &self.gl,
                self.quad_vertex_array,
                self.blur_program,
                &self.blur_uniforms,
                2,
                32.0,
            );

            // Unbind the FBO before returning to the main render loop.
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.gl.viewport(0, 0, wp_w.max(blur_w), wp_h.max(blur_h));

            self.blurred_wallpaper_texture = Some(blurred);
        }
    }

    pub(crate) fn draw_wallpaper_impl(&mut self, width: f32, height: f32) {
        let full_rect = Rect::new(0.0, 0.0, width, height);

        #[cfg(target_os = "android")]
        {
            // On Android, SurfaceFlinger hardware composites the live system wallpaper
            // directly behind the transparent NativeWindow surface (via FLAG_SHOW_WALLPAPER).
            // Drawing a redundant 1080p opaque texture on top wastes ~10MB/frame bandwidth
            // and causes severe fillrate stalls on TBDR mobile GPUs.
            // Instead, we only render a subtle translucent tint gradient for optimal contrast.
            self.draw_rect_gradient_impl(full_rect, 0x1A0F_172A, 0x3305_070D, 0.0, 0.0, None);
        }

        #[cfg(not(target_os = "android"))]
        {
            if self.has_image_impl("__system_wallpaper__") {
                self.draw_image(
                    "__system_wallpaper__",
                    full_rect,
                    0.0,
                    sniffer_core::style::ObjectFit::Cover,
                );
                // Frosted dark overlay tint for enhanced contrast and readability
                self.draw_rect(full_rect, 0x4D0B_0F19, 0.0, 0.0, None);
            } else {
                // Translucent frosted glass tint allowing system wallpaper (blurred by SurfaceFlinger
                // FLAG_BLUR_BEHIND) to shine through without blocking window transparency.
                self.draw_rect_gradient_impl(full_rect, 0x330F_172A, 0x4D05_070D, 0.0, 0.0, None);
            }
        }
    }

    pub(crate) fn draw_image_impl(
        &mut self,
        id: &str,
        rect: Rect,
        radius: f32,
        object_fit: sniffer_core::style::ObjectFit,
    ) {
        // Resolve aliases to the canonical atlas/texture entry.
        let resolved_id = self.image_aliases.resolve_owned(id);
        let id = resolved_id.as_str();

        let current_frame = self.texture_cache.current_frame;

        // --- Atlas fast-path: icon is already packed in the GPU atlas ---
        if id != "__system_wallpaper__" {
            if let Some(region) = self.icon_atlas.as_ref().and_then(|a| a.get(id)).copied() {
                // Compute draw rect from object_fit (same logic as standalone path)
                let img_w = region.width as f32;
                let img_h = region.height as f32;
                let mut draw_rect = rect;
                let img_aspect = img_w / img_h;
                let rect_aspect = rect.width / rect.height;

                // For atlas icons the UV is pre-baked; Contain shrinks the draw_rect
                // while Cover/Fill keeps the draw_rect at nominal size (UV already correct)
                match object_fit {
                    sniffer_core::style::ObjectFit::Contain => {
                        if img_aspect > rect_aspect {
                            let target_h = rect.width / img_aspect;
                            draw_rect.y = rect.y + (rect.height - target_h) / 2.0;
                            draw_rect.height = target_h;
                        } else {
                            let target_w = rect.height * img_aspect;
                            draw_rect.x = rect.x + (rect.width - target_w) / 2.0;
                            draw_rect.width = target_w;
                        }
                    }
                    sniffer_core::style::ObjectFit::Fill
                    | sniffer_core::style::ObjectFit::Cover => {}
                }

                let instance = crate::glow::batching::ImageInstanceData {
                    rect_pos: [draw_rect.x, draw_rect.y],
                    rect_size: [draw_rect.width, draw_rect.height],
                    uv_rect: region.uv_rect,
                    radius,
                    alpha: self.global_alpha,
                    pad: [0.0, 0.0],
                    transform: self.current_instance_transform(&draw_rect),
                };

                if self.image_batch.is_full() {
                    self.flush_images();
                }
                let _ = self.image_batch.push_instance(instance);

                // Touch the LRU frame counter so the image isn't evicted
                if let Some(handle) = self.texture_cache.get_mut(id) {
                    handle.last_frame = current_frame;
                }
                return;
            }
        }

        // --- Standalone path: large image or not yet in atlas (e.g. wallpaper) ---
        if let Some(handle) = self.texture_cache.get_mut(id) {
            handle.last_frame = current_frame;
            let tex = handle.texture;
            let img_w = handle.width;
            let img_h = handle.height;

            let mut draw_rect = rect;
            let mut uv_scale = (1.0_f32, 1.0_f32);
            let mut uv_offset = (0.0_f32, 0.0_f32);

            let img_aspect = img_w / img_h;
            let rect_aspect = rect.width / rect.height;

            match object_fit {
                sniffer_core::style::ObjectFit::Fill => {}
                sniffer_core::style::ObjectFit::Contain => {
                    if img_aspect > rect_aspect {
                        let target_h = rect.width / img_aspect;
                        draw_rect.y = rect.y + (rect.height - target_h) / 2.0;
                        draw_rect.height = target_h;
                    } else {
                        let target_w = rect.height * img_aspect;
                        draw_rect.x = rect.x + (rect.width - target_w) / 2.0;
                        draw_rect.width = target_w;
                    }
                }
                sniffer_core::style::ObjectFit::Cover => {
                    if img_aspect > rect_aspect {
                        let scale_x = rect_aspect / img_aspect;
                        uv_scale.0 = scale_x;
                        uv_offset.0 = (1.0 - scale_x) / 2.0;
                    } else {
                        let scale_y = img_aspect / rect_aspect;
                        uv_scale.1 = scale_y;
                        uv_offset.1 = (1.0 - scale_y) / 2.0;
                    }
                }
            }

            // Flush any pending batched icons before switching to a different texture
            self.flush_images();

            // SAFETY: `self.gl` is current on the renderer thread; `image_program`,
            // `quad_vertex_array`, and `handle.texture` are valid on this context.
            unsafe {
                self.gl.use_program(Some(self.image_program));
                self.ensure_quad_vao();
                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_texture(glow::TEXTURE_2D, Some(tex));

                let u = &self.image_uniforms;

                self.gl.uniform_1_i32(u.u_instanced.as_ref(), 0);
                self.gl.uniform_2_f32(
                    u.u_resolution.as_ref(),
                    self.resolution.0,
                    self.resolution.1,
                );
                self.gl
                    .uniform_2_f32(u.u_rect_pos.as_ref(), draw_rect.x, draw_rect.y);
                self.gl
                    .uniform_2_f32(u.u_rect_size.as_ref(), draw_rect.width, draw_rect.height);
                self.gl
                    .uniform_2_f32(u.u_uv_scale.as_ref(), uv_scale.0, uv_scale.1);
                self.gl
                    .uniform_2_f32(u.u_uv_offset.as_ref(), uv_offset.0, uv_offset.1);
                self.gl.uniform_1_f32(u.u_radius.as_ref(), radius);
                self.gl
                    .uniform_1_f32(u.u_global_alpha.as_ref(), self.global_alpha);

                let Some(t) = self.transform_stack.last() else {
                    crate::dev_err!("transform_stack empty in draw_image — missing push_transform");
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
}
