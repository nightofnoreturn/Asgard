//! Pure GPU Dual-Kawase optical blur overlay for unblur reveal transitions.

mod gl_setup;

use std::sync::{Arc, Mutex};

use egui::{Id, PaintCallback, PaintCallbackInfo, Rect, Shape, Ui};
use egui_glow::CallbackFn;
use egui_twoui::prelude::is_backdrop_blur_enabled;
use glow::HasContext as _;

use gl_setup::{
    BlurLevel, BlurPyramid, DownUpProg, Pipeline, create_pipeline, create_pyramid, delete_pyramid,
};

const MAX_CACHE_ENTRIES: usize = 6;

#[derive(Clone, Copy)]
struct BlurParams {
    rect: Rect,
    blur_t: f32,
}

/// Paints a tint-free optical Dual-Kawase blur pass over already-drawn content inside `rect`.
///
/// `blur_t` runs from `1.0` (heavy defocus) to `0.0` (completely sharp, no-op).
pub fn paint_optical_blur(ui: &Ui, rect: Rect, blur_t: f32) {
    let t = blur_t.clamp(0.0, 1.0);
    if t <= 0.005 || !is_backdrop_blur_enabled(ui.ctx()) || !rect.is_positive() {
        return;
    }
    let engine_id = Id::unique("asgard_optical_blur_engine");
    let engine = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_insert_with(engine_id, || Arc::new(Mutex::new(BlurEngine::default())))
            .clone()
    });
    let params = BlurParams { rect, blur_t: t };
    ui.painter().add(Shape::Callback(PaintCallback {
        rect,
        callback: Arc::new(CallbackFn::new(move |info, painter| {
            if let Ok(mut guard) = engine.lock() {
                guard.render(&info, painter, params);
            }
        })),
    }));
}

#[derive(Default)]
struct BlurEngine {
    gl: Option<Arc<glow::Context>>,
    pipeline: Option<Pipeline>,
    cache: Vec<BlurPyramid>,
    frame: u64,
    failed: bool,
}

impl Drop for BlurEngine {
    fn drop(&mut self) {
        let Some(gl) = self.gl.take() else {
            return;
        };
        unsafe {
            for pyr in self.cache.drain(..) {
                delete_pyramid(&gl, pyr);
            }
            if let Some(p) = self.pipeline.take() {
                gl.delete_program(p.down.program);
                gl.delete_program(p.up.program);
                gl.delete_program(p.comp.program);
                gl.delete_vertex_array(p.vao);
            }
        }
    }
}

impl BlurEngine {
    fn ensure_pipeline(&mut self, gl: &Arc<glow::Context>) -> bool {
        if self.pipeline.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        match create_pipeline(gl) {
            Ok(p) => {
                self.gl = Some(Arc::clone(gl));
                self.pipeline = Some(p);
                true
            }
            Err(_) => {
                self.failed = true;
                false
            }
        }
    }

    fn acquire_pyramid(
        &mut self,
        gl: &glow::Context,
        key: (i32, i32),
        restore_fbo: Option<glow::Framebuffer>,
    ) -> Option<usize> {
        self.frame = self.frame.wrapping_add(1);
        let stamp = self.frame;
        if let Some(idx) = self.cache.iter().position(|p| p.key == key) {
            self.cache[idx].last_used = stamp;
            return Some(idx);
        }
        if self.cache.len() >= MAX_CACHE_ENTRIES
            && let Some((evict, _)) = self
                .cache
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| p.last_used)
        {
            let old = self.cache.swap_remove(evict);
            unsafe {
                delete_pyramid(gl, old);
            }
        }
        let pyr = create_pyramid(gl, key, stamp, restore_fbo).ok()?;
        self.cache.push(pyr);
        Some(self.cache.len() - 1)
    }

    fn render(&mut self, info: &PaintCallbackInfo, painter: &egui_glow::Painter, p: BlurParams) {
        let gl = painter.gl();
        if !self.ensure_pipeline(gl) {
            return;
        }
        let ppp = info.pixels_per_point.max(0.5);
        let sw_f = info.screen_size_px[0] as f32;
        let sh_f = info.screen_size_px[1] as f32;
        let sw = info.screen_size_px[0].min(i32::MAX as u32) as i32;
        let sh = info.screen_size_px[1].min(i32::MAX as u32) as i32;
        let rx0 = p.rect.min.x * ppp;
        let rx1 = p.rect.max.x * ppp;
        let ry0 = sh_f - p.rect.max.y * ppp;
        let ry1 = sh_f - p.rect.min.y * ppp;
        let pad = (48.0 * ppp).ceil() as i32;
        let cap_x0 = (rx0.floor() as i32 - pad).clamp(0, sw);
        let cap_x1 = (rx1.ceil() as i32 + pad).clamp(0, sw);
        let cap_y0 = (ry0.floor() as i32 - pad).clamp(0, sh);
        let cap_y1 = (ry1.ceil() as i32 + pad).clamp(0, sh);
        let (cap_w, cap_h) = (cap_x1 - cap_x0, cap_y1 - cap_y0);
        if sw < 2 || sh < 2 || cap_w < 2 || cap_h < 2 || rx1 - rx0 < 2.0 || ry1 - ry0 < 2.0 {
            return;
        }
        let cx0 = (info.clip_rect.min.x * ppp).floor().max(0.0) as i32;
        let cx1 = (info.clip_rect.max.x * ppp).ceil().min(sw_f) as i32;
        let cy0 = (sh_f - info.clip_rect.max.y * ppp).floor().max(0.0) as i32;
        let cy1 = (sh_f - info.clip_rect.min.y * ppp).ceil().min(sh_f) as i32;
        if cx1 <= cx0 || cy1 <= cy0 {
            return;
        }
        let Some(pyr_idx) = self.acquire_pyramid(gl, (cap_w, cap_h), painter.intermediate_fbo())
        else {
            return;
        };
        let Some(pipe) = self.pipeline.as_ref() else {
            return;
        };
        let pyr = &self.cache[pyr_idx];
        let pres_u = (p.blur_t / 0.22).clamp(0.0, 1.0);
        let pass = PassGeom {
            cap: [cap_x0, cap_y0, cap_x1, cap_y1],
            clip: [cx0, cy0, cx1 - cx0, cy1 - cy0],
            rect: [rx0, ry0, rx1, ry1],
            feather: 28.0 * ppp,
            blur_offset: 0.25 + 1.85 * p.blur_t,
            presence: pres_u * pres_u * (3.0 - 2.0 * pres_u),
        };
        draw_kawase(gl, pipe, pyr, painter.intermediate_fbo(), pass);
    }
}

struct PassGeom {
    cap: [i32; 4],
    clip: [i32; 4],
    rect: [f32; 4],
    feather: f32,
    blur_offset: f32,
    presence: f32,
}

fn draw_kawase(
    gl: &glow::Context,
    pipe: &Pipeline,
    pyr: &BlurPyramid,
    target_fbo: Option<glow::Framebuffer>,
    g: PassGeom,
) {
    let [cap_x0, cap_y0, cap_x1, cap_y1] = g.cap;
    let [cap_w, cap_h] = [cap_x1 - cap_x0, cap_y1 - cap_y0];
    let [cx0, cy0, cw, ch] = g.clip;
    let [rx0, ry0, rx1, ry1] = g.rect;
    unsafe {
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, target_fbo);
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(pyr.levels[0].fbo));
        gl.blit_framebuffer(
            cap_x0,
            cap_y0,
            cap_x1,
            cap_y1,
            0,
            0,
            cap_w,
            cap_h,
            glow::COLOR_BUFFER_BIT,
            glow::NEAREST,
        );
        gl.bind_vertex_array(Some(pipe.vao));
        gl.active_texture(glow::TEXTURE0);
        gl.use_program(Some(pipe.down.program));
        gl.uniform_1_i32(pipe.down.u_tex.as_ref(), 0);
        gl.uniform_1_f32(pipe.down.u_offset.as_ref(), g.blur_offset);
        for pair in pyr.levels.windows(2) {
            run_level(gl, &pipe.down, &pair[0], &pair[1]);
        }
        gl.use_program(Some(pipe.up.program));
        gl.uniform_1_i32(pipe.up.u_tex.as_ref(), 0);
        gl.uniform_1_f32(pipe.up.u_offset.as_ref(), g.blur_offset);
        for pair in pyr.levels[1..].windows(2).rev() {
            run_level(gl, &pipe.up, &pair[1], &pair[0]);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, target_fbo);
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(cx0, cy0, cw, ch);
        gl.enable(glow::BLEND);
        gl.blend_equation_separate(glow::FUNC_ADD, glow::FUNC_ADD);
        gl.blend_func_separate(
            glow::ONE,
            glow::ONE_MINUS_SRC_ALPHA,
            glow::ONE_MINUS_DST_ALPHA,
            glow::ONE,
        );
        gl.viewport(
            rx0.floor() as i32,
            ry0.floor() as i32,
            (rx1 - rx0).ceil() as i32,
            (ry1 - ry0).ceil() as i32,
        );
        gl.use_program(Some(pipe.comp.program));
        gl.bind_texture(glow::TEXTURE_2D, Some(pyr.levels[1].tex));
        gl.uniform_1_i32(pipe.comp.u_tex.as_ref(), 0);
        gl.uniform_2_f32(
            pipe.comp.u_rect_center.as_ref(),
            (rx0 + rx1) * 0.5,
            (ry0 + ry1) * 0.5,
        );
        gl.uniform_2_f32(
            pipe.comp.u_half_size.as_ref(),
            (rx1 - rx0) * 0.5,
            (ry1 - ry0) * 0.5,
        );
        gl.uniform_2_f32(
            pipe.comp.u_cap_origin.as_ref(),
            cap_x0 as f32,
            cap_y0 as f32,
        );
        gl.uniform_2_f32(pipe.comp.u_cap_size.as_ref(), cap_w as f32, cap_h as f32);
        gl.uniform_1_f32(pipe.comp.u_feather.as_ref(), g.feather);
        gl.uniform_1_f32(pipe.comp.u_presence.as_ref(), g.presence);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_vertex_array(None);
        gl.use_program(None);
    }
}

unsafe fn run_level(gl: &glow::Context, prog: &DownUpProg, src: &BlurLevel, dst: &BlurLevel) {
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(dst.fbo));
        gl.viewport(0, 0, dst.w, dst.h);
        gl.bind_texture(glow::TEXTURE_2D, Some(src.tex));
        gl.uniform_2_f32(
            prog.u_halfpixel.as_ref(),
            0.5 / dst.w as f32,
            0.5 / dst.h as f32,
        );
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}
