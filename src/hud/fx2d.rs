//! T137V2: kính bảng (ps_glass) và khung kim loại (ps_metal) vẽ bằng shader, như ITACHI.
//! Cùng cách với mắt 3D (eye3d.rs): PaintCallback của egui_glow, 1 tam giác dải phủ vùng vẽ.
//! GPU không chạy được shader thì ghi log và vẽ lại kiểu phẳng cũ (bảng vẫn đọc được).
use eframe::{egui, egui_glow, glow};
use egui::{Pos2, Rect, Vec2};
use glow::HasContext;
use std::sync::atomic::{AtomicU32, Ordering};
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
const FRAG: &str = include_str!("fx2d.frag");
const NAMES: [&str; 13] = ["u_vp", "u_mode", "u_n", "u_pts", "u_box", "u_acc", "u_flood", "u_alpha", "u_scale", "u_scr", "u_t", "u_lip", "u_dummy"];

struct Gl {
    prog: glow::Program,
    vao: glow::VertexArray,
    locs: Vec<Option<glow::UniformLocation>>,
}
// SAFETY: chi dung trong luong ve cua egui (callback), khoa Mutex
unsafe impl Send for Gl {}

static GL: Mutex<Option<Result<Gl, String>>> = Mutex::new(None);
/// muc do cua ca HUD (mat dang Sharingan) 0..1 — view.rs dat moi khung hinh
static FLOOD: AtomicU32 = AtomicU32::new(0);

pub(super) fn set_flood(v: f32) {
    FLOOD.store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}
fn flood() -> f32 {
    f32::from_bits(FLOOD.load(Ordering::Relaxed))
}

pub(super) fn gl_error() -> Option<String> {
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
                return Err(format!("dịch shader kính/khung ({version}): {}", log.trim()));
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
            return Err(format!("nối shader kính/khung ({version}): {}", log.trim()));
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
            Ok(_) => crate::paths::log_line("agentbot.log", "HUD: shader kính bảng + khung kim loại đã dịch xong"),
            Err(e) => crate::paths::log_line("agentbot.log", &format!("HUD: KHÔNG dịch được shader kính/khung, bảng vẽ phẳng: {e}")),
        }
        *g = Some(r);
    }
    matches!(&*g, Some(Ok(_)))
}

fn acc() -> [f32; 3] {
    let (r, g, b) = super::accent();
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// mode 0 kinh (pts = da giac loi cua bang), 1 kim loai (pts = duong vien khung, ve phan ngoai + mep `lip`)
fn draw(p: &egui::Painter, pts: &[Pos2], area: Rect, mode: f32, lip: f32) -> bool {
    if gl_error().is_some() || pts.len() < 3 || pts.len() > 16 {
        return false;
    }
    let rect = area.intersect(p.clip_rect());
    if !rect.is_positive() {
        return true;
    }
    let bb = Rect::from_points(pts);
    let rel: Vec<Vec2> = pts.iter().map(|q| *q - rect.min).collect();
    let bb_rel = bb.translate(-rect.min.to_vec2());
    let screen = p.ctx().content_rect();
    let org = rect.min - screen.min;
    let alpha = p.opacity();
    let (a, fl) = (acc(), flood());
    let t = p.ctx().input(|i| i.time) as f32;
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
        let mut flat = [0f32; 32];
        for (i, q) in rel.iter().enumerate() {
            flat[i * 2] = q.x * ppp;
            flat[i * 2 + 1] = q.y * ppp;
        }
        let scale = (screen.height() * ppp / 1080.0).max(0.5);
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
            gl.uniform_1_f32(l(1), mode);
            gl.uniform_1_f32(l(2), rel.len() as f32);
            gl.uniform_2_f32_slice(l(3), &flat);
            gl.uniform_4_f32(l(4), bb_rel.min.x * ppp, bb_rel.min.y * ppp, bb_rel.width() * ppp, bb_rel.height() * ppp);
            gl.uniform_3_f32(l(5), a[0], a[1], a[2]);
            gl.uniform_1_f32(l(6), fl);
            gl.uniform_1_f32(l(7), alpha);
            gl.uniform_1_f32(l(8), scale);
            gl.uniform_4_f32(l(9), screen.width() * ppp, screen.height() * ppp, org.x * ppp, org.y * ppp);
            gl.uniform_1_f32(l(10), t);
            gl.uniform_1_f32(l(11), lip * ppp);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    });
    p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
    true
}

/// Tam kinh cua 1 bang (da giac loi). false = khong ve duoc bang shader (goi ve phang)
pub(super) fn glass(p: &egui::Painter, pts: &[Pos2]) -> bool {
    let bb = Rect::from_points(pts).expand(2.0);
    draw(p, pts, bb, 0.0, 0.0)
}

/// Khung kim loai quanh man: phan ngoai duong vien `pts` + mep cong `lip` vao trong
pub(super) fn metal(p: &egui::Painter, pts: &[Pos2], full: Rect, lip: f32) -> bool {
    draw(p, pts, full, 1.0, lip)
}
