//! Headless graphics smoke for the desktop platform (vault plan 0002, stage 2.5).
//!
//! Creates a real window through the platform's own [`DesktopWindow`]
//! (winit + glutin + glow — the exact production stack), renders a
//! full-screen triangle through a minimal shader program for a few frames,
//! reads the framebuffer back, asserts the rendered color at the frame
//! center, and saves the frame as a PNG screenshot.
//!
//! Designed to run headless under `xvfb-run` with software rasterization
//! (`LIBGL_ALWAYS_SOFTWARE=1`) — which is exactly what
//! `docker/gl-smoke.sh` does — proving the container graphics closure
//! end-to-end: window creation, GL context, shader pipeline, and
//! rasterization.
//!
//! Environment:
//! - `SNIFFER_SMOKE_TEST_FRAMES` — frames rendered before the screenshot
//!   (default 3; matches the smoke contract in the app run loop)
//! - `SNIFFER_SCREENSHOT_PATH` — where the PNG is written (default
//!   `smoke_screenshot.png`, already covered by the repository's
//!   `*_screenshot.png` ignore rule)

use std::env;
use std::error::Error;
use std::path::PathBuf;

use glow::HasContext;
use sniffer_platform_desktop::window::DesktopWindow;

const VERTEX_SOURCE: &str = "\
#version 330 core\n\
    const vec2[3] POSITIONS = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0)); \n\
    layout(location = 0) in vec2 a_index; \n\
    void main() { \n\
        gl_Position = vec4(POSITIONS[int(a_index.x)], 0.0, 1.0); \n\
    } \n\
";

const FRAGMENT_SOURCE: &str = "\
#version 330 core\n\
    layout(location = 0) out vec4 o_color; \n\
    void main() { \n\
        o_color = vec4(0.20, 0.40, 0.80, 1.0); \n\
    } \n\
";

/// The exact bytes the center pixel must read back as (± a small tolerance
/// for rasterizer differences).
const EXPECTED_CENTER: [u8; 4] = [51, 102, 204, 255];

fn main() -> Result<(), Box<dyn Error>> {
    let frames: u32 = env::var("SNIFFER_SMOKE_TEST_FRAMES")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(3);
    let screenshot: PathBuf = env::var("SNIFFER_SCREENSHOT_PATH")
        .map_or_else(|_| PathBuf::from("smoke_screenshot.png"), PathBuf::from);

    // The event loop must outlive the window: keep it alive in this scope.
    let (_event_loop, window, gl) = DesktopWindow::new()?;
    let (width, height) = window.drawable_size();

    // SAFETY: every glow call below operates on the context created by
    // DesktopWindow::new, which is current on this thread; all handles are
    // validated before use, every buffer slice matches its declared size,
    // and all shader/program states are checked through their status
    // queries before draw calls are issued.
    unsafe {
        let vertex = gl.create_shader(glow::VERTEX_SHADER)?;
        gl.shader_source(vertex, VERTEX_SOURCE);
        gl.compile_shader(vertex);
        if !gl.get_shader_compile_status(vertex) {
            let log = gl.get_shader_info_log(vertex);
            gl.delete_shader(vertex);
            return Err(format!("vertex shader compilation failed: {log}").into());
        }

        let fragment = gl.create_shader(glow::FRAGMENT_SHADER)?;
        gl.shader_source(fragment, FRAGMENT_SOURCE);
        gl.compile_shader(fragment);
        if !gl.get_shader_compile_status(fragment) {
            let log = gl.get_shader_info_log(fragment);
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);
            return Err(format!("fragment shader compilation failed: {log}").into());
        }

        let program = gl.create_program()?;
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(format!("shader program linking failed: {log}").into());
        }

        let vertex_array = gl.create_vertex_array()?;
        let buffer = gl.create_buffer()?;

        gl.bind_vertex_array(Some(vertex_array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        // Three vertices of two f32s each (stride 8), little-endian encoded:
        // (0.0, 0.0) = 00000000 00000000, (1.0, 0.0) = 3F800000 00000000,
        // (2.0, 0.0) = 40000000 00000000. The x component is the vertex
        // index consumed by VERTEX_SOURCE above.
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            &[
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
                0x00, 0x00, 0x80, 0x3F, 0x00, 0x00, 0x00, 0x00, //
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, //
            ],
            glow::STATIC_DRAW,
        );
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);

        gl.use_program(Some(program));

        // Render the requested number of frames, varying only the clear
        // color so the loop honestly exercises repeated draw calls. Swap
        // BETWEEN frames, not after the last one: the readback below must
        // sample the back buffer that still holds the rendered frame.
        for frame in 0..frames {
            let shade = (frame as f32) / (frames as f32);
            gl.clear_color(0.05 * shade, 0.05 * shade, 0.05 * shade, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            if frame + 1 < frames {
                window.swap_buffers()?;
            }
        }

        // Read the framebuffer back while the final frame is still in the
        // drawable that was rendered to, then present it.
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        gl.read_pixels(
            0,
            0,
            width.cast_signed(),
            height.cast_signed(),
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut pixels)),
        );
        window.swap_buffers()?;

        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.delete_buffer(buffer);
        gl.delete_vertex_array(vertex_array);
        gl.delete_program(program);

        let center = (height as usize / 2) * (width as usize) * 4 + (width as usize / 2) * 4;
        let observed = [
            pixels[center],
            pixels[center + 1],
            pixels[center + 2],
            pixels[center + 3],
        ];
        for (want, got) in EXPECTED_CENTER.iter().zip(observed.iter()) {
            let delta = i32::from(*want) - i32::from(*got);
            if delta.abs() > 3 {
                return Err(format!(
                    "center pixel mismatch: expected {EXPECTED_CENTER:?}, got {observed:?} — \
                     the pipeline rendered, but not the expected color"
                )
                .into());
            }
        }

        image::save_buffer(&screenshot, &pixels, width, height, image::ColorType::Rgba8)?;
        eprintln!(
            "gl_smoke: rendered {frames} frame(s), center pixel {observed:?}, screenshot saved to {}",
            screenshot.display()
        );
    }

    Ok(())
}
