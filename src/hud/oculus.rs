//! T137: chuyen dong cua con mat (lo xo, khoi dong, bien sau, tro ve), chuyen tu ITACHI
//! src/Itachi.Spatial/Oculus.cs + Motion.cs (MIT, Copyright (c) 2026 the ITACHI project).
//! Chi tinh so; ve o eye3d.rs. Moc gio lay tu assets/cues.json cua ban goc.

use std::f32::consts::TAU;

pub mod cue {
    pub const CAGE: [f32; 3] = [0.46, 0.64, 0.80];
    pub const GIMBAL: [f32; 2] = [1.02, 1.18];
    pub const LENS: f32 = 1.40;
    pub const IGNITE: f32 = 1.72;
    pub const TRAVEL: f32 = 2.30;
    pub const DOCK: f32 = 2.92;
    pub const UNLOCK: f32 = 0.16;
    pub const DEEP_CAGE: [f32; 3] = [0.66, 0.92, 1.18];
    pub const SPIN: f32 = 1.95;
    pub const PEAK: f32 = 3.05;
    pub const DEEP_END: f32 = 3.9;
    pub const RELAX_LOCK: f32 = 0.62;
    pub const RELAX_END: f32 = 0.9;
}

pub fn sat(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}
/// Mo.Ease: duong cong bac 5
pub fn ease(t: f32) -> f32 {
    let t = sat(t);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}
pub fn out(t: f32) -> f32 {
    1.0 - (1.0 - sat(t)).powi(4)
}
/// Mot khoi nang tren ray: tang toc, toi noi thi dung han
pub fn seat(t: f32, at: f32, travel: f32) -> f32 {
    let u = sat((t - at + travel) / travel);
    u * u * (2.2 - 1.2 * u)
}
/// Rung vai mili giay khi mot khoi cham vao khung
pub fn knock(t: f32, at: f32) -> f32 {
    let u = t - at;
    if !(0.0..=0.5).contains(&u) {
        return 0.0;
    }
    (-u / 0.055).exp() * (u * 26.0 * TAU).sin()
}

/// Lo xo co khoi luong (Motion.cs Spring)
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub v: f32,
    pub to: f32,
    pub vel: f32,
    w: f32,
    z: f32,
}
impl Spring {
    pub const fn new(v: f32, speed: f32, damping: f32) -> Self {
        Self { v, to: v, vel: 0.0, w: speed, z: damping }
    }
    pub fn still(&self) -> bool {
        let s = self.to.abs().max(1.0);
        (self.to - self.v).abs() < 0.0015 * s && self.vel.abs() < 0.01 * s
    }
    pub fn step(&mut self, dt: f32) {
        let n = ((dt / 0.006) as usize).max(1);
        let h = dt / n as f32;
        for _ in 0..n {
            self.vel += (self.w * self.w * (self.to - self.v) - 2.0 * self.z * self.w * self.vel) * h;
            self.v += self.vel * h;
        }
        if self.still() {
            self.v = self.to;
            self.vel = 0.0;
        }
    }
    pub fn jump(&mut self, v: f32) {
        self.v = v;
        self.to = v;
        self.vel = 0.0;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeState {
    Ambient,
    Listening,
    Thinking,
    Speaking,
}

/// Kieu mat luc nghi sau: Sharingan (do, 3 dau -> banh xe), mat vang goc cua ITACHI, hoac khong bien
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeepStyle {
    Sharingan,
    Original,
    Off,
}
impl DeepStyle {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "goc" | "gốc" | "vang" | "vàng" | "original" => Self::Original,
            "tat" | "tắt" | "off" => Self::Off,
            _ => Self::Sharingan,
        }
    }    pub fn key(self) -> &'static str {
        match self {
            Self::Sharingan => "sharingan",
            Self::Original => "goc",
            Self::Off => "tat",
        }
    }
}

/// Moi so lieu shader can cho 1 khung hinh
#[derive(Clone, Copy, Debug)]
pub struct EyeUniforms {
    pub col: [f32; 4],
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub cm: [f32; 4],
    pub m1: [f32; 4],
    pub m2: [f32; 4],
    pub m3: [f32; 4],
    pub m4: [f32; 4],
    pub m5: [f32; 4],
    pub m6: [f32; 4],
    pub m7: [f32; 4],
    pub tone: [f32; 3],
    pub pale: [f32; 3],
    pub hist: [f32; 96],
}

pub struct Oculus {
    pub pupil: Spring,
    voice: Spring,
    ign: Spring,
    work: Spring,
    pub look: Spring,
    pub look_y: Spring,
    pub state: EyeState,
    pub deep: bool,
    pub style: DeepStyle,
    pub still: bool,
    /// T137V6: co game / app toan man hinh: dung chuyen dong nen (xoay, lac), doan chuyen vao / ra van chay
    pub calm: bool,
    boot: f32,
    deep_t: f32,
    relax: f32,
    turn: f32,
    run: f32,
    pub level: f32,
    hist: [f32; 96],
    hist_acc: f32,
    /// Moc thoi gian lay tu am thanh dang phat (neu co) de hinh khop tieng
    pub deep_clock: Option<f32>,
}

impl Default for Oculus {
    fn default() -> Self {
        Self {
            pupil: Spring::new(0.36, 13.0, 0.7),
            voice: Spring::new(0.0, 10.0, 0.9),
            ign: Spring::new(1.0, 9.0, 1.0),
            work: Spring::new(0.0, 5.0, 1.0),
            look: Spring::new(0.0, 5.0, 0.9),
            look_y: Spring::new(0.0, 5.0, 0.9),
            state: EyeState::Ambient,
            deep: false,
            style: DeepStyle::Sharingan,
            still: false,
            calm: false,
            boot: -1.0,
            deep_t: -1.0,
            relax: -1.0,
            turn: 0.0,
            run: 0.0,
            level: 0.0,
            hist: [0.0; 96],
            hist_acc: 0.0,
            deep_clock: None,
        }
    }
}

impl Oculus {
    /// Khoi dong: 3 cung ghep vao giua, roi sang len (2,92 s). Giam chuyen dong -> hien ngay
    pub fn start_boot(&mut self) {
        self.deep = false;
        self.deep_t = -1.0;
        self.relax = -1.0;
        if self.still {
            self.boot = -1.0;
            self.ign.jump(1.0);
        } else {
            self.boot = 0.0;
            self.ign.jump(0.0);
        }
    }
    pub fn skip_boot(&mut self) {
        if self.boot >= 0.0 {
            self.boot = -1.0;
            self.ign.jump(1.0);
        }
    }
    pub fn booting(&self) -> bool {
        self.boot >= 0.0
    }
    pub fn set_state(&mut self, s: EyeState) {
        self.state = s;
        self.pupil.to = match s {
            EyeState::Listening => 0.44,
            EyeState::Thinking => 0.28,
            EyeState::Speaking => 0.34,
            EyeState::Ambient => 0.36,
        };
        self.voice.to = if matches!(s, EyeState::Listening | EyeState::Speaking) { 1.0 } else { 0.0 };
        self.work.to = if s == EyeState::Thinking { 1.0 } else { 0.0 };
    }
    pub fn deepen(&mut self) {
        if self.deep || self.style == DeepStyle::Off {
            return;
        }
        self.skip_boot();
        self.deep = true;
        self.deep_t = if self.still { cue::DEEP_END } else { 0.0 };
        self.relax = -1.0;
    }
    pub fn relax(&mut self) {
        if !self.deep {
            return;
        }
        self.deep = false;
        self.deep_t = -1.0;
        self.deep_clock = None;
        self.relax = if self.still { cue::RELAX_END } else { 0.0 };
    }
    /// Dat thang vao 1 diem cua dong bien (xem truoc / chup anh)
    pub fn set_deep_time(&mut self, t: f32) {
        self.deep = true;
        self.deep_t = t.min(cue::DEEP_END);
        self.relax = -1.0;
        self.boot = -1.0;
        self.ign.jump(1.0);
    }
    pub fn set_boot_time(&mut self, t: f32) {
        self.boot = t;
        self.ign.jump(if t >= cue::IGNITE { 1.0 } else { 0.0 });
    }
    pub fn changing(&self) -> bool {
        self.deep && self.deep_t < cue::DEEP_END
    }
    /// dang chay doan chuyen ngan (khoi dong / vao / ra FOCUS MODE)
    fn in_transition(&self) -> bool {
        self.boot >= 0.0 || self.changing() || self.relax >= 0.0
    }
    /// moc thoi gian doan vao (-1 = khong) / doan ra (-1 = khong) — xem truoc + test
    pub fn deep_time(&self) -> f32 {
        if self.deep { self.deep_t } else { -1.0 }
    }
    pub fn relax_time(&self) -> f32 {
        self.relax
    }
    pub fn look_at(&mut self, x: f32, y: f32) {
        self.look.to = x.clamp(-1.0, 1.0);
        self.look_y.to = y.clamp(-1.0, 1.0);
    }

    /// Tra ve true khi co chuyen dong nhanh can ve 60 khung/giay
    pub fn step(&mut self, dt: f32, hud_open: bool) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        for s in [&mut self.pupil, &mut self.voice, &mut self.ign, &mut self.work, &mut self.look, &mut self.look_y] {
            s.step(dt);
        }
        if self.boot >= 0.0 {
            self.boot += dt;
            if self.boot >= cue::IGNITE {
                self.ign.to = 1.0;
            }
            if self.boot >= cue::DOCK {
                self.boot = -1.0;
            }
        }
        if self.deep_t >= 0.0 {
            self.deep_t = match self.deep_clock {
                Some(c) => c,
                None => self.deep_t + dt,
            };
            if self.deep_t >= cue::DEEP_END {
                self.deep_t = cue::DEEP_END;
                self.deep_clock = None;
            }
        }
        if self.relax >= 0.0 {
            self.relax += dt;
            if self.relax > cue::RELAX_END {
                self.relax = -1.0;
            }
        }
        let live = self.state != EyeState::Ambient || self.deep || hud_open;
        // co game: chi quay trong luc doan chuyen (cung nhip voi mat), xong thi dung lai
        if !self.still && live && (!self.calm || self.in_transition()) {
            self.turn += dt * if self.deep { 0.16 } else { 0.05 + 0.25 * self.work.v };
            self.run += dt * (0.35 + 0.25 * self.work.v);
        }
        // muc am that: 96 mau, moi 0,022 s, moi nhat dau tien
        self.hist_acc += dt;
        while self.hist_acc >= 0.022 {
            self.hist_acc -= 0.022;
            self.hist.copy_within(0..95, 1);
            self.hist[0] = (self.level * self.voice.v).clamp(0.0, 1.0);
        }
        let springs_still = [&self.pupil, &self.voice, &self.ign, &self.work, &self.look, &self.look_y].iter().all(|s| s.still());
        // chi cac chuyen dong nhanh (khoi dong, bien, ve, lo xo, song am) moi can 60 khung/giay; xoay cham khi dang mo thi 30 la du
        self.in_transition() || !springs_still || self.voice.v > 0.01 || (self.work.v > 0.01 && !self.still && !self.calm)
    }

    pub fn uniforms(&self, r_px: f32, hud: bool, accent: [f32; 3]) -> EyeUniforms {
        let small = r_px < 40.0;
        let t = self.boot;
        let boot = t >= 0.0;
        let back = if self.relax < 0.0 { 0.0 } else { 1.0 - ease(self.relax / cue::RELAX_LOCK) };
        let d = self.deep_t;
        let flood = if d >= 0.0 { sat((d - cue::UNLOCK) / 0.62) } else { sat(back * 1.6) };
        let open = if d >= 0.0 { out((d - cue::UNLOCK) / 0.5) } else { back };
        let mark = |i: usize| if d >= 0.0 { out((d - cue::DEEP_CAGE[i] + 0.20) / 0.30) } else { sat(back * 2.2 - i as f32 * 0.25) };
        let run_d = if d >= 0.0 { sat((d - cue::SPIN) / (cue::PEAK - cue::SPIN)) } else { 0.0 };
        let melt = if d >= 0.0 { ease((d - cue::SPIN - 0.38) / (cue::PEAK - cue::SPIN - 0.38)) } else { sat(back * 2.0 - 1.0) };
        let turn = if d >= 0.0 { 7.0 / 3.0 * run_d.powf(2.2) } else { 1.0 - back };
        let blur = if d >= 0.0 && run_d < 1.0 { 7.0 / 3.0 * 2.2 * run_d.powf(1.2) / (cue::PEAK - cue::SPIN) * 0.011 * TAU } else { 0.0 };
        let mut flash = if d >= cue::PEAK { (-(d - cue::PEAK) / 0.22).exp() } else if d > cue::SPIN { 0.30 * run_d * run_d } else { 0.0 };
        if d >= 0.0 {
            for k in cue::DEEP_CAGE {
                if d > k {
                    flash = flash.max(0.28 * (-(d - k) / 0.10).exp());
                }
            }
        }
        if boot && t >= cue::IGNITE {
            flash = flash.max((-(t - cue::IGNITE) / 0.16).exp());
        }
        let mut kn = 0.0;
        if boot {
            for (i, k) in cue::CAGE.iter().chain(cue::GIMBAL.iter()).chain(std::iter::once(&cue::LENS)).enumerate() {
                kn += knock(t, *k) * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        if d >= 0.0 {
            for k in cue::DEEP_CAGE.iter().chain(std::iter::once(&cue::UNLOCK)) {
                kn += knock(d, *k) * 0.7;
            }
            kn += knock(d, cue::PEAK) * 1.8;
        }
        if self.relax >= 0.0 {
            kn += knock(self.relax, cue::RELAX_LOCK);
        }
        if self.still {
            kn = 0.0;
        }
        let sway = if self.still || !(self.state != EyeState::Ambient || self.deep) { 0.0 } else { (self.turn * 2.2).sin() * 0.07 };
        // (calm: turn dung yen ngoai doan chuyen nen sway cung dung)
        let lerp3 = |a: [f32; 3], b: [f32; 3], k: f32| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
        let red = if self.style == DeepStyle::Original { [1.0, 0.64, 0.15] } else { [1.0, 0.20, 0.20] };
        let tone = lerp3(accent, red, flood);
        let pale = lerp3([0.46, 0.82, 1.0], if self.style == DeepStyle::Original { [1.0, 0.84, 0.56] } else { [1.0, 0.62, 0.56] }, flood);
        let gx = self.look.v * 0.36 + sway * 0.5;
        let gy = self.look_y.v * 0.30;
        let lit = self.ign.v;
        let presence = if boot { sat(t / 0.35) } else { 1.0 };
        let swing = if d >= 0.0 { ease((d - 0.3) / 1.2) } else { back };
        let ga = if boot { seat(t, cue::GIMBAL[0], 0.36) } else { 1.0 };
        let gb = if boot { seat(t, cue::GIMBAL[1], 0.36) } else { 1.0 };
        let mut q = [1.0f32; 3];
        let mut hot = [0.0f32; 3];
        for i in 0..3 {
            if boot {
                q[i] = seat(t, cue::CAGE[i], 0.40);
                if t > cue::CAGE[i] {
                    hot[i] = (-(t - cue::CAGE[i]) / 0.16).exp();
                }
            }
            if d > cue::DEEP_CAGE[i] {
                hot[i] = hot[i].max((-(d - cue::DEEP_CAGE[i]) / 0.16).exp());
            }
        }
        let lens = if boot { seat(t, cue::LENS, 0.34) } else { 1.0 };
        let pupil = self.pupil.v + self.level * 0.05 * self.voice.v - if d >= 0.0 { 0.10 * ease(d / 0.5) } else { 0.0 };
        let peak_u = if d > cue::PEAK && d < cue::PEAK + 0.7 && !self.still { (d - cue::PEAK) / 0.7 } else { -1.0 };
        EyeUniforms {
            col: [(turn * TAU + self.turn * 0.8) % TAU, gx, gy, lens],
            a: [lit, pupil, flood, self.level * self.voice.v],
            b: [self.turn, flash, lens, blur],
            cm: [mark(0), mark(1), mark(2), melt],
            m1: [open, self.turn * 0.10, self.work.v, self.run],
            m2: [swing, if small { 1.0 } else { 0.0 }, kn, if hud { 1.0 } else { 0.0 }],
            m3: [ga, gb, peak_u, if self.style == DeepStyle::Original { 1.0 } else { 0.0 }],
            m4: [self.voice.v, if self.state == EyeState::Speaking { 1.0 } else { 0.0 }, sway, 1.0],
            m5: [q[0], q[1], q[2], 0.0],
            m6: [hot[0], hot[1], hot[2], 0.0],
            m7: [if d >= 0.0 { 1.0 } else { 0.0 }, run_d, turn, presence],
            tone,
            pale,
            hist: self.hist,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_and_stops() {
        let mut s = Spring::new(0.0, 7.5, 0.92);
        s.to = 1.0;
        for _ in 0..200 {
            s.step(1.0 / 60.0);
        }
        assert!(s.still() && s.v == 1.0);
    }

    /// T137V6: co game toan man hinh (calm) van chay du cac moc vao / ra; GIAM CHUYEN DONG (still) thi nhay thang
    #[test]
    fn focus_transition_runs_with_fullscreen_app() {
        let step_to = |o: &mut Oculus, secs: f32| {
            for _ in 0..(secs * 60.0) as usize {
                o.step(1.0 / 60.0, true);
            }
        };
        let mut o = Oculus { calm: true, ..Default::default() };
        o.set_state(EyeState::Thinking);
        o.deepen();
        assert_eq!(o.deep_time(), 0.0, "co game: doan vao bat dau tu 0");
        let mut last_flood = -1.0;
        let mut t = 0.0;
        for mark in [0.7f32, 1.2, 2.0, 2.6, 3.05, 3.9] {
            step_to(&mut o, mark - t);
            t = mark;
            let u = o.uniforms(200.0, true, [0.14, 0.58, 1.0]);
            assert!(u.a[2] >= last_flood, "mau do tang dan tai moc {mark}");
            last_flood = u.a[2];
            if mark < 3.8 {
                assert!(o.changing(), "moc {mark}: van dang chuyen");
            }
        }
        step_to(&mut o, 0.3);
        assert!(!o.changing() && last_flood > 0.9);
        let turn_done = o.turn;
        step_to(&mut o, 2.0);
        assert_eq!(o.turn, turn_done, "het doan chuyen + co game: dung xoay");
        o.relax();
        assert_eq!(o.relax_time(), 0.0, "co game: doan ra bat dau tu 0");
        step_to(&mut o, 0.45);
        assert!(o.relax_time() > 0.3, "doan ra dang chay");
        step_to(&mut o, 1.0);
        assert!(o.relax_time() < 0.0, "doan ra xong");

        let mut s = Oculus { still: true, ..Default::default() };
        s.deepen();
        assert_eq!(s.deep_time(), cue::DEEP_END, "GIAM CHUYEN DONG: nhay thang toi cuoi");
        s.relax();
        assert_eq!(s.relax_time(), cue::RELAX_END);
    }

    #[test]
    fn deep_timeline_turns_red_and_relaxes_back() {
        let mut o = Oculus::default();
        o.set_state(EyeState::Thinking);
        o.deepen();
        for _ in 0..(5.0 * 60.0) as usize {
            o.step(1.0 / 60.0, false);
        }
        let u = o.uniforms(200.0, true, [0.14, 0.58, 1.0]);
        assert!(u.a[2] > 0.99 && u.cm[3] > 0.99, "het dong bien: do han + thanh banh xe");
        o.relax();
        for _ in 0..60 {
            o.step(1.0 / 60.0, false);
        }
        let u = o.uniforms(200.0, true, [0.14, 0.58, 1.0]);
        assert!(u.a[2] < 0.01, "ve lai xanh");
    }

    #[test]
    fn style_off_never_deepens() {
        let mut o = Oculus { style: DeepStyle::Off, ..Default::default() };
        o.deepen();
        assert!(!o.deep);
    }
}
