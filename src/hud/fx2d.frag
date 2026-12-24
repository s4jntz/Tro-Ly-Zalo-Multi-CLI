// T137V2: kinh bang va khung kim loai cua HUD DCB, ve tung diem anh tren GPU.
// Chuyen tu ITACHI src/Itachi.Spatial/Fx.hlsl: ps_glass (kinh hologram) va ps_metal nhanh b.x > 0 (khung visor).
// Ban goc: MIT, Copyright (c) 2026 the ITACHI project (xem THIRD_PARTY_LICENSES.md).
// Toa do: px trong khung ve, y xuong. Hang so cua ban goc tinh theo "px thiet ke" (man 1080) -> chia u_scale.
// Mau nhan san alpha.

in vec2 v_px;
out vec4 o_col;

uniform float u_mode;   // 0 kinh, 1 kim loai
uniform float u_n;      // so dinh
uniform vec2 u_pts[16]; // dinh hinh (px trong khung ve)
uniform vec4 u_box;     // hop bao hinh: x, y, rong, cao (px trong khung ve)
uniform vec3 u_acc;     // mau trang thai
uniform float u_flood;  // muc do (Sharingan) 0..1
uniform float u_alpha;  // do hien
uniform float u_scale;  // px that / px thiet ke
uniform vec4 u_scr;     // rong, cao man (px), goc khung ve trong man (px)
uniform float u_t;      // giay
uniform float u_lip;    // kim loai: be rong mep cong vao trong (px)

const vec3 ICE = vec3(.93, .97, 1.);

float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f); return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y); }
float sat(float x) { return clamp(x, 0., 1.); }
float ss(float a, float b, float x) { float t = sat((x - a) / (b - a)); return t * t * (3. - 2. * t); }
float ease(float t) { t = sat(t); return t * t * (3. - 2. * t); }

// khoang cach co dau toi da giac (am = ben trong), dung ca da giac lom (phan lom giua canh tren cua khung)
float sdPoly(vec2 p) {
    int n = int(u_n + .5);
    float d = dot(p - u_pts[0], p - u_pts[0]); float s = 1.;
    for (int i = 0; i < 16; i++) {
        if (i >= n) break;
        int j = i == 0 ? n - 1 : i - 1;
        vec2 e = u_pts[j] - u_pts[i]; vec2 w = p - u_pts[i];
        vec2 b = w - e * clamp(dot(w, e) / dot(e, e), 0., 1.);
        d = min(d, dot(b, b));
        bvec3 c = bvec3(p.y >= u_pts[i].y, p.y < u_pts[j].y, e.x * w.y > e.y * w.x);
        if (all(c) || all(not(c))) s = -s;
    }
    return s * sqrt(d);
}

vec4 glass(vec2 p) {
    vec2 s = u_box.zw / u_scale; vec2 q = (p - u_box.xy) / u_scale; vec2 g = (p - u_box.xy) / u_box.zw;
    float d = sdPoly(p) / u_scale;
    float w = max(fwidth(d), .7); float in_ = ss(w * .5, -w * .5, d);
    if (in_ <= 0.) return vec4(0.);
    // nen den cua HUD (ban goc dat tren desktop sang): day hon ban goc de kinh con thay duoc
    float dens = .46;
    vec3 tint = mix(vec3(.004, .058, .135), vec3(.120, .008, .018), u_flood) * mix(1.30, .80, g.y);   // sang tu tren xuong
    vec4 o = vec4(tint * dens, dens); vec3 li = mix(u_acc, ICE, .45);
    o.rgb += u_acc * (exp(min(d, 0.) / 9.) * .13 + exp(min(d, 0.) / 46.) * .075) * sat(max(s.x, s.y) / 120.);   // anh sang gom o mep tam kinh
    vec2 cn = s * .5 - abs(q - s * .5);
    float hot = ss(64., 20., cn.x + cn.y) + ss(3., 0., q.y) * ss(6., 0., abs(q.x - s.x * .30) - s.x * .09) * .8 + ss(3., 0., s.y - q.y) * ss(6., 0., abs(q.x - s.x * .74) - s.x * .07) * .8;
    float edge = ss(w * 1.2, 0., abs(d + .9)) * (.46 + .54 * sat(hot)); li *= 1. + .9 * sat(hot);
    o.rgb = mix(o.rgb, li, edge); o.a = sat(o.a + edge * .8);
    vec2 c2 = abs(fract(q / 9.) - .5);
    o.rgb += li * ss(.40, .50, min(c2.x, c2.y)) * .045 * mix(1., .25, g.y);   // luoi cham min, ro nhat noi anh sang vao
    o.rgb += u_acc * exp(-g.y * 6.) * .060;
    float sheen = ss(.30, 0., abs(g.x * .75 + g.y * .5 - .34 - sin(u_t * .21) * .05)) * .035; o.rgb += li * sheen;
    return o * in_;
}

vec4 metal(vec2 p) {
    float d = sdPoly(p);
    float lip = u_lip;
    if (d < -lip - 1.5) return vec4(0.);
    // huong ra ngoai = gradient cua khoang cach
    vec2 gr = vec2(sdPoly(p + vec2(1., 0.)) - d, sdPoly(p + vec2(0., 1.)) - d); gr = length(gr) > 1e-4 ? normalize(gr) : vec2(0.);
    vec3 n;
    if (d < 0.) {
        // mep cong (go tron) phia trong duong vien
        float sx = clamp((d + lip) / lip, 0., 1.) * 2. - 1.;
        n = normalize(vec3(gr * sx * .85, -sqrt(max(.05, 1. - .7 * sx * sx))));
    } else {
        // mat tam: nghieng nhe ve phia giua man, sat mep ngoai thi bo tron lai
        n = normalize(vec3(-gr * .22, -1.));
    }
    vec2 sp = p + u_scr.zw;                       // px trong man
    vec2 qd = sp / u_scale;                       // px thiet ke
    vec3 wv = vec3(sp, 0.) - vec3(u_scr.x * .5, u_scr.y * .5, -1900. * u_scale);
    vec3 v = normalize(wv); if (dot(n, v) > 0.) n = -n;
    vec3 r = reflect(v, n);
    float worn = noise(qd * vec2(.9, .9)) * .5 + noise(qd * .055) * .8 + noise(qd * vec2(.012, .31)) * .5;
    float f2 = pow(1. - sat(-dot(n, v)), 2.); float side = sign(qd.x - u_scr.x / u_scale * .5);
    float cold = pow(sat(dot(r, normalize(vec3(-.15 * side, -.80, -.58)))), 5.);
    float warm = pow(sat(dot(r, normalize(vec3(.25 * side, .74, -.62)))), 7.);
    float blue = pow(sat(dot(r, normalize(vec3(-.80 * side, .05, -.60)))), 4.);
    vec3 base = vec3(.030, .036, .044);
    vec3 k = base * (.35 + .5 * worn) + (vec3(.17, .22, .29) * cold + mix(vec3(.21, .150, .105), vec3(.24, .09, .07), u_flood) * warm + u_acc * .24 * blue) * (.35 + .75 * worn) + u_acc * .05 * f2;
    vec2 sx2 = abs(fract(qd / vec2(157., 211.) + .13) - .5); k *= 1. - .55 * ss(.0045, .002, min(sx2.x, sx2.y * .74));   // khe giua cac tam
    // anh den chay doc khung khi cac phan dang chuyen dong (env() ban goc: run)
    float run = ss(.16, 0., abs(r.x * .8 + r.y * .6 - (fract(u_t * .07) * 2.4 - 1.2))); k += vec3(1.) * run * .10 * (.4 + .6 * worn);
    // ranh toi ngay tai duong vien + vien sang mong o mep trong cua go
    k *= 1. - .6 * ss(2.2, 0., abs(d));
    k += u_acc * .35 * ss(1.4, 0., abs(d + lip));
    float al = ss(-lip - 1.5, -lip, d);
    return vec4(k * al, al);
}

void main() {
    vec4 o = u_mode < .5 ? glass(v_px) : metal(v_px);
    o_col = o * u_alpha;
}
