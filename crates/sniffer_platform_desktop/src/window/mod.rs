// Desktop window and GL context creation is a startup invariant: if the
// platform cannot provide a window, a GL config, or a function pointer, the
// host cannot start. Panicking here is the intended failure mode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use glutin::config::ConfigTemplateBuilder;
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::prelude::GlSurface;
use glutin::surface::{SurfaceAttributesBuilder, WindowSurface};
use glutin_winit::DisplayBuilder;
use std::num::NonZeroU32;
use std::sync::Arc;
use winit::dpi::LogicalSize;
use winit::event_loop::EventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::WindowAttributes;

pub struct DesktopWindow {
    pub window: Arc<winit::window::Window>,
    pub gl_surface: glutin::surface::Surface<WindowSurface>,
    pub gl_context: PossiblyCurrentContext,
    pub dpi: f32,
}

impl DesktopWindow {
    #[allow(clippy::missing_panics_doc, clippy::missing_errors_doc)]
    pub fn new() -> Result<(EventLoop<()>, Self, glow::Context), Box<dyn std::error::Error>> {
        let event_loop = EventLoop::new()?;
        let window_icon = std::fs::read("android/res/drawable/icon.png")
            .or_else(|_| std::fs::read("icon.png"))
            .ok()
            .and_then(|icon_bytes| image::load_from_memory(&icon_bytes).ok())
            .and_then(|img| {
                let rgba = img.to_rgba8();
                let (width, height) = rgba.dimensions();
                winit::window::Icon::from_rgba(rgba.into_raw(), width, height).ok()
            });

        let title =
            std::env::var("SNIFFER_WINDOW_TITLE").unwrap_or_else(|_| "SnifferEngine".to_string());
        let mut window_attributes = WindowAttributes::default()
            .with_title(title)
            .with_inner_size(LogicalSize::new(1280.0, 900.0))
            .with_resizable(true);

        if let Some(icon) = window_icon {
            window_attributes = window_attributes.with_window_icon(Some(icon));
        }

        let template = ConfigTemplateBuilder::new().with_alpha_size(8);
        let display_builder = DisplayBuilder::new().with_window_attributes(Some(window_attributes));

        let (window, gl_config) =
            display_builder.build(&event_loop, template, |mut configs| configs.next().unwrap())?;

        let window = window.ok_or("failed to create window")?;
        let gl_display = gl_config.display();

        let size = window.inner_size();
        let surface_attributes = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            window.window_handle().unwrap().as_raw(),
            NonZeroU32::new(size.width).unwrap(),
            NonZeroU32::new(size.height).unwrap(),
        );
        // SAFETY: `window` is alive and `surface_attributes` holds its valid
        // raw window handle matching `gl_config`.
        let gl_surface =
            unsafe { gl_display.create_window_surface(&gl_config, &surface_attributes)? };

        let context_attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(glutin::context::Version::new(
                3, 3,
            ))))
            .build(Some(window.window_handle().unwrap().as_raw()));
        // SAFETY: `gl_display`, `gl_config`, and `context_attributes` are valid
        // and the context is made current immediately on this thread.
        let gl_context = unsafe { gl_display.create_context(&gl_config, &context_attributes)? };
        let gl_context = gl_context.make_current(&gl_surface)?;

        // SAFETY: `gl_context` is current on this thread and `get_proc_address`
        // resolves OpenGL entry points from the active display.
        let gl = unsafe {
            glow::Context::from_loader_function(|s| {
                let c_string = std::ffi::CString::new(s).unwrap();
                gl_display.get_proc_address(&c_string).cast()
            })
        };

        #[allow(clippy::cast_possible_truncation)]
        let dpi = window.scale_factor() as f32;

        Ok((
            event_loop,
            Self {
                window: Arc::new(window),
                gl_surface,
                gl_context,
                dpi,
            },
            gl,
        ))
    }

    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    #[must_use]
    pub fn drawable_size(&self) -> (u32, u32) {
        self.size()
    }

    pub fn resize_surface(&self, width: u32, height: u32) {
        if let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) {
            self.gl_surface.resize(&self.gl_context, w, h);
        }
    }

    /// Swaps the front and back buffers.
    ///
    /// # Errors
    ///
    /// Returns an error if swap buffers fails on the underlying GL surface.
    pub fn swap_buffers(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.gl_surface.swap_buffers(&self.gl_context)?;
        Ok(())
    }
}
