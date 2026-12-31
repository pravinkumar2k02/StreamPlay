//! Draws mpv's picture into an OpenGL texture that egui can paint under the player controls.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Arc, Mutex};

use eframe::egui;
use eframe::glow::{self, HasContext};

use super::ffi::{self, Api, MpvOpenglFbo, MpvOpenglInitParams, MpvRenderContext, MpvRenderParam};
use super::{Mpv, request_repaint};

type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

struct Inner {
    api: Arc<Api>,
    context: *mut MpvRenderContext,
    framebuffer: glow::Framebuffer,
    texture: glow::Texture,
    size: [i32; 2],
    // Both are referenced by pointer from the render context.
    _get_proc_address: Box<GetProcAddress>,
    _wakeup: Box<egui::Context>,
}

// SAFETY: the render context and GL objects are only used on the UI thread, where the GL context is
// current; the Mutex and Arc are what egui's paint callback type asks for.
unsafe impl Send for Inner {}

#[derive(Clone)]
pub struct Video {
    inner: Arc<Mutex<Option<Inner>>>,
}

/// # Safety
/// `data` must point to a live `GetProcAddress` and `name` be a C string.
unsafe extern "C" fn get_proc_address(data: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: guaranteed by the caller.
    unsafe { (&*data.cast::<GetProcAddress>())(CStr::from_ptr(name)).cast_mut() }
}

unsafe fn allocate(gl: &glow::Context, texture: glow::Texture, size: [i32; 2]) {
    // SAFETY: the caller has a current GL context.
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            size[0],
            size[1],
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
}

impl Video {
    /// Must run on the UI thread with the window's GL context current. Returns the texture too, for
    /// registering with egui.
    pub fn new(
        mpv: &Mpv,
        gl: &glow::Context,
        loader: GetProcAddress,
        ctx: &egui::Context,
    ) -> Result<(Self, glow::Texture), String> {
        let api = mpv.api();
        let loader = Box::new(loader);
        let wakeup = Box::new(ctx.clone());
        let mut init = MpvOpenglInitParams {
            get_proc_address,
            get_proc_address_ctx: std::ptr::from_ref::<GetProcAddress>(&loader).cast_mut().cast(),
        };
        let mut params = [
            MpvRenderParam { kind: ffi::MPV_RENDER_PARAM_API_TYPE, data: c"opengl".as_ptr().cast_mut().cast() },
            MpvRenderParam {
                kind: ffi::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: std::ptr::from_mut(&mut init).cast(),
            },
            MpvRenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        let mut context = std::ptr::null_mut();
        // SAFETY: the parameter list is zero-terminated and the pointers it holds outlive the call;
        // the loader and the egui context are kept in `Inner` for as long as the render context.
        unsafe {
            let code = (api.mpv_render_context_create)(&mut context, mpv.handle(), params.as_mut_ptr());
            if code < 0 {
                return Err(format!("Could not set up video output: {}", api.error_text(code)));
            }
            (api.mpv_render_context_set_update_callback)(
                context,
                Some(request_repaint),
                std::ptr::from_ref::<egui::Context>(&wakeup).cast_mut().cast(),
            );

            let size = [16, 16];
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
            }
            allocate(gl, texture, size);
            let framebuffer = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);

            let inner = Inner { api, context, framebuffer, texture, size, _get_proc_address: loader, _wakeup: wakeup };
            Ok((Self { inner: Arc::new(Mutex::new(Some(inner))) }, texture))
        }
    }

    /// Adds the paint step that renders the current frame into the texture at `rect`'s pixel size.
    /// Paint the texture after this.
    pub fn render(&self, painter: &egui::Painter, rect: egui::Rect) {
        let inner = self.inner.clone();
        let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
            let mut guard = inner.lock().unwrap();
            let Some(inner) = guard.as_mut() else { return };
            let pixels = info.viewport_in_pixels();
            let size = [pixels.width_px.max(1), pixels.height_px.max(1)];
            let gl = painter.gl();
            // SAFETY: egui calls paint callbacks on the UI thread with its GL context current, and
            // restores its own GL state afterwards.
            unsafe {
                let resized = size != inner.size;
                if resized {
                    allocate(gl, inner.texture, size);
                    inner.size = size;
                }
                let update = (inner.api.mpv_render_context_update)(inner.context);
                if update & ffi::MPV_RENDER_UPDATE_FRAME != 0 || resized {
                    gl.disable(glow::SCISSOR_TEST);
                    gl.disable(glow::BLEND);
                    gl.bind_vertex_array(None);
                    gl.use_program(None);
                    gl.bind_buffer(glow::ARRAY_BUFFER, None);
                    gl.active_texture(glow::TEXTURE0);

                    let mut fbo = MpvOpenglFbo {
                        fbo: inner.framebuffer.0.get() as c_int,
                        w: size[0],
                        h: size[1],
                        internal_format: 0,
                    };
                    let mut flip: c_int = 0;
                    let mut params = [
                        MpvRenderParam {
                            kind: ffi::MPV_RENDER_PARAM_OPENGL_FBO,
                            data: std::ptr::from_mut(&mut fbo).cast(),
                        },
                        MpvRenderParam {
                            kind: ffi::MPV_RENDER_PARAM_FLIP_Y,
                            data: std::ptr::from_mut(&mut flip).cast(),
                        },
                        MpvRenderParam { kind: 0, data: std::ptr::null_mut() },
                    ];
                    (inner.api.mpv_render_context_render)(inner.context, params.as_mut_ptr());
                }
                gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
            }
        });
        painter.add(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(callback) }));
    }

    /// Frees the render context. Must happen before the `Mpv` it came from is dropped.
    pub fn destroy(&self, gl: Option<&glow::Context>) {
        let Some(inner) = self.inner.lock().unwrap().take() else { return };
        // SAFETY: called on the UI thread with the GL context current; nothing renders after this
        // because `inner` is gone.
        unsafe {
            (inner.api.mpv_render_context_free)(inner.context);
            if let Some(gl) = gl {
                gl.delete_framebuffer(inner.framebuffer);
                gl.delete_texture(inner.texture);
            }
        }
    }
}
