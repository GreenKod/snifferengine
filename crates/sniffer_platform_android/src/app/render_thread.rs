use super::bridge::{SharedRenderState, collect_layout_rects};
use crate::render_messages::{RenderMessage, RenderMessageKind, classify, next_non_redraw};
use crate::window::EglContextState;
use android_activity::AndroidApp;
use obfstr::obfstr;
use sniffer_core::sync::read_or_recover;
use sniffer_core::{Action, Renderer, dev_err, dev_log};
use sniffer_pkg::PackageRegistry;
use sniffer_render::draw::draw_ui_with_physics;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

/// Creates the EGL state on first use and binds `ptr` as the window.
/// Returns `true` only when the window is bound.
fn bind_window(egl_state: &mut Option<EglContextState>, ptr: usize) -> bool {
    if egl_state.is_none() {
        match EglContextState::new() {
            Ok(state) => *egl_state = Some(state),
            Err(e) => {
                dev_err!("{}: {e}", obfstr!("[EGL Error] Failed to create EGL state"));
                return false;
            }
        }
    }

    let Some(egl) = egl_state.as_mut() else {
        return false;
    };

    if let Err(e) = egl.bind_window(ptr as *mut std::ffi::c_void) {
        dev_err!("{}: {e}", obfstr!("[EGL Error] Failed to bind window"));
        false
    } else {
        dev_log!("{}", obfstr!("[EGL] Window successfully bound to EGL"));
        true
    }
}

fn unbind_window(egl_state: &mut Option<EglContextState>) {
    if let Some(egl) = egl_state.as_mut() {
        egl.unbind();
    }
}

fn trim_packages(pkg_registry: &Arc<RwLock<PackageRegistry>>) {
    if let Ok(reg) = pkg_registry.read() {
        reg.trim_memory(sniffer_pkg::MemoryTrimLevel::Critical);
    }
}

fn unload_packages(pkg_registry: &Arc<RwLock<PackageRegistry>>) {
    if let Ok(mut reg) = pkg_registry.write() {
        reg.unload_all();
    }
}

fn refresh_state(shared: &Arc<RwLock<Arc<SharedRenderState>>>) -> Arc<SharedRenderState> {
    Arc::clone(&read_or_recover(shared.as_ref()))
}

#[allow(clippy::too_many_lines)]
pub fn spawn_render_thread(
    _app: AndroidApp,
    shared_render_state: Arc<RwLock<Arc<SharedRenderState>>>,
    shaders_warmed_up: Arc<AtomicBool>,
    action_queue: Arc<Mutex<Vec<Action>>>,
    #[allow(unused_variables)] profiler: Arc<Mutex<sniffer_core::profiler::FrameProfiler>>,
    pkg_registry: Arc<RwLock<PackageRegistry>>,
    render_rx: crossbeam_channel::Receiver<RenderMessage>,
    vsync_tx: crossbeam_channel::Sender<()>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        // SAFETY: `ndk_context::android_context().vm()` returns the process-global
        // `JavaVM*` initialized before `android_main`; checking non-null guards
        // against detached/test environments.
        unsafe {
            let raw_vm = ndk_context::android_context()
                .vm()
                .cast::<jni::sys::JavaVM>();
            if !raw_vm.is_null() {
                let mut env: *mut std::ffi::c_void = std::ptr::null_mut();
                let _ = ((**raw_vm).v1_4.AttachCurrentThread)(
                    raw_vm,
                    &raw mut env,
                    std::ptr::null_mut(),
                );
            }
        }
        let mut egl_state: Option<EglContextState> = None;
        let mut is_window_bound = false;
        let mut last_rendered_version: u64 = u64::MAX;
        let mut pending_ack: Option<crossbeam_channel::Sender<()>> = None;

        loop {
            let mut needs_draw = false;

            while let Ok(msg) = render_rx.try_recv() {
                match classify(msg) {
                    RenderMessageKind::InitWindow(ptr) => {
                        if bind_window(&mut egl_state, ptr) {
                            is_window_bound = true;
                            needs_draw = true;
                        }
                    }
                    RenderMessageKind::WindowResized => {
                        is_window_bound = true;
                        needs_draw = true;
                    }
                    RenderMessageKind::TerminateWindow(ack) => {
                        unbind_window(&mut egl_state);
                        is_window_bound = false;
                        if let Some(ch) = ack {
                            let _ = ch.send(());
                        }
                    }
                    RenderMessageKind::LowMemory => {
                        if let Some(renderer) =
                            egl_state.as_mut().and_then(|egl| egl.renderer.as_mut())
                        {
                            renderer.trim_memory();
                        }
                        trim_packages(&pkg_registry);
                    }
                    RenderMessageKind::Destroy => {
                        unload_packages(&pkg_registry);
                        return;
                    }
                    RenderMessageKind::RequestRedraw => {
                        needs_draw = true;
                    }
                }
            }

            if !is_window_bound {
                if let Some(ref mut egl) = egl_state {
                    egl.unbind();
                }
                if let Some(ch) = pending_ack.take() {
                    let _ = ch.send(());
                }
                if let Ok(msg) = render_rx.recv() {
                    match classify(msg) {
                        RenderMessageKind::InitWindow(ptr) => {
                            if bind_window(&mut egl_state, ptr) {
                                is_window_bound = true;
                            }
                        }
                        RenderMessageKind::TerminateWindow(ack) => {
                            unbind_window(&mut egl_state);
                            is_window_bound = false;
                            if let Some(ch) = ack {
                                let _ = ch.send(());
                            }
                        }
                        RenderMessageKind::Destroy => {
                            unload_packages(&pkg_registry);
                            return;
                        }
                        _ => {}
                    }
                }
                continue;
            }

            if let Some(ref mut egl) = egl_state {
                if let Some(ref mut renderer) = egl.renderer {
                    if let Ok(mut q) = action_queue.lock() {
                        let mut unhandled = Vec::new();

                        for action in q.drain(..) {
                            match action {
                                Action::LoadImage { id, src } => {
                                    if let Some(pkg_name) = src.strip_prefix(obfstr!("app-icon://"))
                                    {
                                        crate::jni::bridge::request_async_app_icon(pkg_name);
                                    } else {
                                        crate::image_loader::request_async_image(
                                            crate::image_loader::ImageLoadRequest::new(id, src),
                                        );
                                    }
                                }
                                _ => {
                                    unhandled.push(action);
                                }
                            }
                        }

                        if !unhandled.is_empty() {
                            *q = unhandled;
                        }
                    }

                    let mut current_state =
                        Arc::clone(&read_or_recover(shared_render_state.as_ref()));
                    let width = current_state.metrics.physical_width;
                    let height = current_state.metrics.physical_height;

                    if width > 0.0 && height > 0.0 && !renderer.has_image("__system_wallpaper__") {
                        crate::jni::bridge::request_system_wallpaper_async(
                            width as u32,
                            height as u32,
                        );
                    }

                    while let Some(res) = crate::jni::bridge::poll_async_wallpaper() {
                        renderer.load_wallpaper(&res.pixels, res.width, res.height);
                        needs_draw = true;
                    }

                    const MAX_APP_ICONS_PER_FRAME: usize = 2;
                    let mut icon_uploads = 0;
                    while icon_uploads < MAX_APP_ICONS_PER_FRAME
                        && let Some(res) = crate::jni::bridge::poll_async_app_icon()
                    {
                        let image_id = format!("{}{}", obfstr!("app-icon://"), res.package_name);
                        renderer.load_image(&image_id, &res.pixels, res.width, res.height);
                        needs_draw = true;
                        icon_uploads += 1;
                    }

                    const MAX_TEXTURE_UPLOADS_PER_FRAME: usize = 2;
                    for res in crate::image_loader::poll_async_images(MAX_TEXTURE_UPLOADS_PER_FRAME)
                    {
                        if res.is_valid() {
                            renderer.load_image(&res.src, &res.pixels, res.width, res.height);
                            if !res.id.is_empty() && res.id != res.src {
                                // The same pixels under two IDs: alias the cache
                                // key instead of uploading a second GPU texture.
                                renderer.alias_image(&res.id, &res.src);
                            }
                            needs_draw = true;
                        }
                    }

                    let state_changed = current_state.version != last_rendered_version;
                    let needs_warmup = !shaders_warmed_up.load(Ordering::Relaxed);

                    if state_changed || needs_warmup {
                        needs_draw = true;
                    }

                    if !needs_draw {
                        if let Ok(first) = render_rx.recv_timeout(Duration::from_millis(16)) {
                            let mut pending = Some(first);
                            while let Some(msg) = pending.take() {
                                match classify(msg) {
                                    RenderMessageKind::RequestRedraw => {
                                        needs_draw = true;
                                        // Drain queued redraws but keep the first
                                        // non-redraw message for the next pass.
                                        pending = next_non_redraw(&render_rx);
                                        current_state = refresh_state(&shared_render_state);
                                    }
                                    RenderMessageKind::WindowResized => {
                                        needs_draw = true;
                                        current_state = refresh_state(&shared_render_state);
                                    }
                                    RenderMessageKind::LowMemory => {
                                        renderer.trim_memory();
                                        trim_packages(&pkg_registry);
                                    }
                                    RenderMessageKind::TerminateWindow(ack) => {
                                        pending_ack = ack;
                                        is_window_bound = false;
                                    }
                                    RenderMessageKind::Destroy => {
                                        unload_packages(&pkg_registry);
                                        return;
                                    }
                                    RenderMessageKind::InitWindow(_) => {}
                                }
                            }
                        }
                        if !is_window_bound || !needs_draw {
                            continue;
                        }
                    }

                    #[cfg(feature = "devkit")]
                    let render_start = std::time::Instant::now();
                    #[cfg(feature = "devkit")]
                    let is_fresh_state = current_state.version != last_rendered_version;
                    last_rendered_version = current_state.version;
                    let width = current_state.metrics.physical_width;
                    let height = current_state.metrics.physical_height;

                    renderer.begin_frame(width, height);

                    if needs_warmup {
                        renderer.warm_up_shaders();
                        shaders_warmed_up.store(true, Ordering::Relaxed);
                    }

                    renderer.clear(0x0000_0000);
                    renderer.draw_wallpaper(width, height);

                    #[allow(unused_variables)]
                    let rendered_nodes = draw_ui_with_physics(
                        renderer,
                        &current_state.root_element,
                        &current_state.layout_tree,
                        &current_state.metrics,
                        &current_state.style_map,
                        &current_state.data_map,
                        &current_state.transition_manager,
                        1.0,
                        0.0,
                        0.0,
                        Some(&current_state.scroll_offsets),
                        current_state.page_indicator_float,
                    );

                    let has_widgets = pkg_registry.read().is_ok_and(|reg| reg.has_widgets());

                    if has_widgets {
                        let mut layout_rects = std::collections::HashMap::new();
                        collect_layout_rects(
                            &current_state.root_element,
                            &current_state.layout_tree,
                            &mut layout_rects,
                        );
                        if let Ok(mut reg) = pkg_registry.write() {
                            reg.render_widgets(renderer, &layout_rects, None);
                        }
                    }

                    #[cfg(feature = "devkit")]
                    {
                        if let Ok(prof) = profiler.lock() {
                            sniffer_core::profiler::render_devkit_debug_overlays(
                                renderer,
                                &prof,
                                &current_state.root_element,
                                &current_state.layout_tree,
                            );
                        }
                    }

                    renderer.end_frame();
                    #[cfg(feature = "devkit")]
                    let draw_end = std::time::Instant::now();

                    egl.swap_buffers();
                    let _ = vsync_tx.try_send(());
                    #[cfg(feature = "devkit")]
                    let swap_end = std::time::Instant::now();

                    #[cfg(feature = "devkit")]
                    if let Ok(mut prof) = profiler.lock() {
                        let total_nodes =
                            sniffer_core::profiler::count_elements(&current_state.root_element);
                        prof.record_entities(rendered_nodes, total_nodes);
                        if is_fresh_state {
                            prof.record_frame_detailed(
                                current_state.frame_start,
                                current_state.layout_end,
                                render_start,
                                draw_end,
                                swap_end,
                                current_state.version,
                            );
                        }
                    }
                }
            }
        }
    })
}
