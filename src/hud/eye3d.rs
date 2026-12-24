//! T137: ve con mat bang shader (OpenGL qua egui PaintCallback). Shader: eye3d.frag (chuyen tu ITACHI Fx.hlsl, MIT).
//! May khong dich duoc shader -> ghi log, bao loi o dong trang thai, KHONG lang le doi sang mat phang.

use super::oculus::EyeUniforms;
use eframe::{egui, egui_glow, glow};
use egui::{Pos2, Rect, Vec2};
use glow::HasContext;
use std::sync::{Arc, Mutex};

const VERT: &str = r#"
out vec2 v_px;
uniform vec2 u_vp;
void main() {
    vec2 q = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1));
    v_px = vec2(q.x, 1.0 - q.y) * u_vp;
    gl_Position = vec4(q * 2.0 - 1.0, 0.0, 1.0);
}
"#;
const FRAG: &str = include_str!("eye3d.frag");

const NAMES: [&str; 19] = ["u_vp", "u_c", "u_s", "u_scr", "u_col", "u_a", "u_b", "u_cm", "u_m1", "u_m2", "u_m3", "u_m4", "u_m5", "u_m6", "u_m7", "u_tone", "u_pale", "u_hist", "u_dummy"];

struct Gl {
    prog: glow::Program,
    vao: glow::VertexArray,
    locs: Vec<Option<glow::UniformLocation>>,
}
// SAFETY: chi la so hieu doi tuong OpenGL (u32); chi dung tren luong ve cua egui
unsafe impl Send for Gl {}

static GL: Mutex<Option<Result<Gl, String>>> = Mutex::new(None);

/// Loi dich shader (neu co) de HUD bao ra, khong giau
pub fn gl_error() -> Option<String> {
    match &*GL.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(Err(e)) => Some(e.clone()),
        _ => None,
    }
}

unsafe fn compile(gl: &glow::Context, version: &str) -> Result<Gl, String> {
    unsafe {
        let prog = gl.create_program()?;
        let mut shaders = vec![];
        for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
            let sh = gl.create_shader(kind)?;
            gl.shader_source(sh, &format!("{version}\n{src}"));
            gl.compile_shader(sh);
            if !gl.get_shader_compile_status(sh) {
                let log = gl.get_shader_info_log(sh);
                gl.delete_shader(sh);
                gl.delete_program(prog);
                return Err(format!("dịch shader {} ({version}): {}", if kind == glow::VERTEX_SHADER { "đỉnh" } else { "điểm ảnh" }, log.trim()));
            }
            gl.attach_shader(prog, sh);
            shaders.push(sh);
        }
        gl.link_program(prog);
        let ok = gl.get_program_link_status(prog);
        for sh in shaders {
            gl.detach_shader(prog, sh);
            gl.delete_shader(sh);
        }
        if !ok {
            let log = gl.get_program_info_log(prog);
            gl.delete_program(prog);
            return Err(format!("nối shader ({version}): {}", log.trim()));
        }
        let vao = gl.create_vertex_array()?;
        let locs = NAMES.iter().map(|n| gl.get_uniform_location(prog, n)).collect();
        Ok(Gl { prog, vao, locs })
    }
}

fn ensure(gl: &glow::Context) -> bool {
    let mut g = GL.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let r = unsafe { compile(gl, "#version 330 core").or_else(|e1| compile(gl, "#version 140").map_err(|e2| format!("{e1} | {e2}"))) };
        match &r {
            Ok(_) => crate::paths::log_line("agentbot.log", "HUD: shader mắt 3D đã dịch xong"),
            Err(e) => crate::paths::log_line("agentbot.log", &format!("HUD: KHÔNG dịch được shader mắt 3D, mắt sẽ báo lỗi: {e}")),
        }
        *g = Some(r);
    }
    matches!(&*g, Some(Ok(_)))
}

/// Dat lenh ve mat tai `cen`, ban kinh `r` (diem egui). Tra ve false neu GPU khong chay duoc shader.
pub fn paint(p: &egui::Painter, cen: Pos2, r: f32, screen: Rect, u: EyeUniforms) -> bool {
    if gl_error().is_some() {
        return false;
    }
    let rect = Rect::from_center_size(cen, Vec2::splat(r * 8.6)).intersect(p.clip_rect().expand(1.0));
    if !rect.is_positive() {
        return true;
    }
    let cb = egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        if !ensure(gl) {
            return;
        }
        let g = GL.lock().unwrap_or_else(|e| e.into_inner());
        let Some(Ok(s)) = &*g else { return };
        let ppp = info.pixels_per_point;
        let vp = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        let c = (cen - info.viewport.min) * ppp;
        let scr = (cen - screen.center()) * ppp;
        unsafe {
            gl.use_program(Some(s.prog));
            gl.bind_vertex_array(Some(s.vao));
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(glow::ONE, glow::ONE_MINUS_SRC_ALPHA, glow::ONE_MINUS_DST_ALPHA, glow::ONE);
            let l = |i: usize| s.locs[i].as_ref();
            gl.uniform_2_f32(l(0), vp.width_px as f32, vp.height_px as f32);
            gl.uniform_2_f32(l(1), c.x, c.y);
            gl.uniform_1_f32(l(2), r * ppp / 100.0);
            gl.uniform_2_f32(l(3), scr.x, scr.y);
            for (i, v) in [u.col, u.a, u.b, u.cm, u.m1, u.m2, u.m3, u.m4, u.m5, u.m6, u.m7].iter().enumerate() {
                gl.uniform_4_f32(l(4 + i), v[0], v[1], v[2], v[3]);
            }
            gl.uniform_3_f32(l(15), u.tone[0], u.tone[1], u.tone[2]);
            gl.uniform_3_f32(l(16), u.pale[0], u.pale[1], u.pale[2]);
            gl.uniform_1_f32_slice(l(17), &u.hist);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    });
    p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
    true
}
