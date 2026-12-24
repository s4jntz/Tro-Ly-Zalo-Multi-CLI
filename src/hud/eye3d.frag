// T137: con mat cua HUD DCB, ve tung diem anh tren GPU.
// Chuyen tu ITACHI src/Itachi.Spatial/Fx.hlsl (ps_iris, ps_metal, env, ps_arc, ps_glow, ps_disc, ps_flare, ps_voice)
// va thu tu lop trong Oculus.cs Draw(). Ban goc: MIT, Copyright (c) 2026 the ITACHI project (xem THIRD_PARTY_LICENSES.md).
// Don vi: "don vi thiet ke" (mat ban kinh 100), y huong xuong, z ra xa nguoi xem. Mau nhan san alpha.
// smoothstep cua GLSL khong xac dinh khi canh dao nguoc -> dung ss().

in vec2 v_px;
out vec4 o_col;

uniform vec2 u_c;      // tam mat, px trong khung ve (y xuong)
uniform float u_s;     // px / don vi thiet ke
uniform vec2 u_scr;    // tam mat lech tam man hinh, px (cho phoi canh kim loai)
uniform vec4 u_col;    // goc hoa van, liec x, liec y, kinh (lens)
uniform vec4 u_a;      // bat sang, con nguoi, do lan do, muc am
uniform vec4 u_b;      // xoay soi, loe, hien dien, nhoe
uniform vec4 u_cm;     // 3 dau, muc bien thanh banh xe
uniform vec4 u_m1;     // open, drift, work, run
uniform vec4 u_m2;     // swing, small, knock, hud
uniform vec4 u_m3;     // ga, gb, vong lan (u, <0 = khong), mat vang goc
uniform vec4 u_m4;     // giong hien dien, giong cua bot, lac, alpha chung
uniform vec4 u_m5;     // 3 cung ghep (boot), lens seat (khong dung)
uniform vec4 u_m6;     // nong cua 3 cung
uniform vec4 u_m7;     // dang bien sau (0/1), run sau, vong xoay sau, hien dien (boot)
uniform vec3 u_tone;
uniform vec3 u_pale;
uniform float u_hist[96];

const float PI = 3.14159265, TAU = 6.2831853;
const vec3 ICE = vec3(.93, .97, 1.), CYAN = vec3(.14, .58, 1.), CRIM = vec3(1., .13, .15), GOLD = vec3(1., .64, .15);

float ss(float e0, float e1, float x) { float t = clamp((x - e0) / (e1 - e0), 0., 1.); return t * t * (3. - 2. * t); }
float sat(float x) { return clamp(x, 0., 1.); }
float sq(float x) { return x * x; }
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f); return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y); }
float ease(float t) { t = sat(t); return t * t * (3. - 2. * t); }
float easeOut(float t) { t = sat(t); return 1. - pow(1. - t, 4.); }
float wrapA(float x) { return x - TAU * floor(x / TAU + .5); }
void over(inout vec4 acc, vec4 s) { acc = s + acc * (1. - s.a); }

// ---- tu the: nhin lech = xoay quanh Y roi X (quy uoc vector hang cua System.Numerics) ----
float TY, TX;
vec3 rotY(vec3 v, float t) { float c = cos(t), s = sin(t); return vec3(v.x * c + v.z * s, v.y, -v.x * s + v.z * c); }
vec3 rotX(vec3 v, float t) { float c = cos(t), s = sin(t); return vec3(v.x, v.y * c - v.z * s, v.y * s + v.z * c); }
vec3 rotZ(vec3 v, float t) { float c = cos(t), s = sin(t); return vec3(v.x * c - v.y * s, v.x * s + v.y * c, v.z); }
vec3 poseInv(vec3 w) { return rotY(rotX(w, -TX), -TY); }
vec3 poseFwd(vec3 o) { return rotX(rotY(o, TY), TX); }
// diem anh P (mat phang man hinh) roi xuong mat phang z cua vat da xoay theo tu the
vec2 onPlane(vec2 P, float z) { vec3 o0 = poseInv(vec3(P, 0.)), od = poseInv(vec3(0., 0., 1.)); float t = (z - o0.z) / od.z; return o0.xy + od.xy * t; }

vec3 accent() { return u_tone; }

// ---- kim loai duoi hai den hop (env + ps_metal) ----
vec3 env(vec3 r)
{
    float up = -r.y * .5 + .5; vec3 e = mix(vec3(.015, .020, .026), vec3(.11, .135, .155), up * up);
    float key = ss(.78, .93, dot(r, normalize(vec3(-.52, -.70, -.49)))); e += key * vec3(.95, 1.0, 1.04) * 1.25;
    float rim = ss(.10, 0., abs(r.x - .62)) * ss(-.7, .1, -r.y); e += rim * accent() * .38;
    return e;
}
vec3 metalShade(vec3 n, vec2 P, float z, vec3 col, float glowAmt)
{
    vec3 v = normalize(vec3(P * u_s + u_scr, z * u_s + 1900.)); if (dot(n, v) > 0.) n = -n;
    vec3 r = reflect(v, n); float f = .42 + .58 * pow(1. - sat(-dot(n, v)), 4.);
    return col * (.30 + .5 * sat(dot(n, normalize(vec3(-.4, -.75, -.5))))) + env(r) * f * .62 + accent() * glowAmt;
}
// mot vanh kim loai (Forge.Arc): ban kinh rin..rout, tu goc d0 (do, tinh tu dinh, theo chieu kim dong ho) rong span do, vat canh bev
vec4 metalArc(vec2 lp, float rin, float rout, float d0, float span, float bev, float segAng, vec2 P, float z, vec3 col, float al, float glowAmt)
{
    float r = length(lp); float th = atan(lp.x, -lp.y); float fw = max(fwidth(r), 1e-3) * .7;
    vec2 u = lp / max(r, 1e-4), T = vec2(cos(th), sin(th));
    float e = min(r - rin, rout - r); vec2 dir = (r - rin < rout - r) ? -u : u;
    if (span < 360.) { float k = mod(degrees(th) - d0, 360.); if (k > span + 30.) k -= 360.; float ea = radians(k) * r, eb = radians(span - k) * r; if (ea < e) { e = ea; dir = -T; } if (eb < e) { e = eb; dir = T; } }
    float cov = ss(-fw, fw, e); if (cov <= 0.) return vec4(0.);
    float bt = sat(1. - e / bev), ang = bt * 1.15; vec3 n = vec3(dir * sin(ang), -cos(ang));
    n = poseFwd(rotZ(n, segAng));
    vec3 k = metalShade(n, P, z, col, glowAmt);
    // vach tien may tinh rat manh tren mat phang
    k *= .92 + .10 * noise(vec2(r * 2.3, 0.)) ;
    return vec4(k, 1.) * al * cov;
}

// ---- vong sang (ps_arc) ----
vec4 arc(vec2 p, float rad, float wd, float start, float sweep, vec4 col, float glow, float tail, float ticks)
{
    if (col.a < .003) return vec4(0.);
    float r = length(p), th = atan(p.x, -p.y) / TAU; float k = fract(th - start); if (sweep < 0.) k = fract(-(th - start)); float sw = abs(sweep);
    float w = max(fwidth(r), .6), ring = ss(wd * .5 + w * .5, wd * .5 - w * .5, abs(r - rad)); float edge = w / (TAU * max(r, 1.));
    float on = sw >= 1. ? 1. : ss(sw + edge, sw - edge, k) * ss(0., edge, k + edge * .5);
    if (ticks > 0.) { float q = abs(fract(th * ticks) - .5) / ticks * TAU * r; on *= ss(.5 + w, .5 - w * .2, (.5 / ticks * TAU * r) - q); }
    on *= mix(1., sat(k / max(sw, .001)), tail);
    float past = sw >= 1. ? 0. : max(0., min(k - sw, 1. - k)) * TAU * r; float fall = wd * 1.1 + 2.5;
    float g = exp(-(sq(r - rad) + past * past) / (fall * fall)) * glow * (sw >= 1. ? on : mix(1., sat(k > sw + (1. - sw) * .5 ? 0. : k / max(sw, .001)), tail)) * (abs(r - rad) < fall * 3. ? 1. : 0.);
    float al = ring * on * col.a; return vec4(col.rgb * (al + g * col.a), sat(al + g * .22 * col.a));
}
// vong dat trong tu the: Ring(rad, w, start, sweep, col, glow, z, m) voi m = RotZ(rz)
vec4 ring(vec2 P, float rad, float wd, float start, float sweep, vec4 col, float glow, float z, float rz, float tail, float ticks)
{
    vec2 lp = onPlane(P, z); lp = rotZ(vec3(lp, 0.), -rz).xy; return arc(lp, rad, wd, start, sweep, col, glow, tail, ticks);
}
vec4 glowQ(vec2 P, float half_, vec4 col, float ax) { vec2 p = P / half_; float r = dot(p, p); float g = exp(-r * 5.) * sat(1. - r); return vec4(col.rgb * g * col.a, g * col.a * ax); }
vec4 disc(vec2 P, float rad, float fade, vec4 col) { float r = length(P); float w = max(fwidth(r), .6 / u_s); float m = ss(rad + w * .5, rad - w * .5, r) * col.a; m *= mix(1., ss(rad, rad * .2, r), fade); return vec4(col.rgb * m, m); }

// ---- con mat (ps_iris va cac ham no goi) ----
struct Eye { float ang, red, m, blur, pupil; vec3 on; };
float marks(float r, float th, vec3 on)
{
    float d = r - mix(.02, .225, sat(on.x * 3.));
    for (int k = 0; k < 3; k++)
    {
        float q = on[k]; if (q < .01) continue; float a1 = wrapA(th - float(k) * TAU / 3. - .2 + (1. - q) * 2.2), R = mix(.16, .575, q), z = .128 * q;
        vec2 h = vec2(r * sin(a1), r * cos(a1) - R); d = min(d, length(h) - z);
        float s1 = a1 / .74, rc = R + z * 1.35 * s1 * (1.7 - s1); if (s1 > 0. && s1 < 1.) d = min(d, (abs(r - rc) - z * pow(1. - s1, .72)) * .86);
    }
    return d;
}
float wheel(float r, float th)
{
    float u = r - .34, L = -1.047 + 2.27 * u - .593 * u * u, R = .75 * exp(-(r - .31) / .07) - .017 + .21 * pow(sat((r - .31) / .69), 1.2), d = r - .325;
    float m_ = (L + R) * .5, h = max((R - L) * .5, 0.); for (int k = 0; k < 3; k++) { float a1 = wrapA(th - float(k) * TAU / 3. - m_); d = min(d, (abs(a1) - h) * r * .82); }
    return d;
}
float melt(float x, float y, float m)
{
    if (m <= .001) return x; if (m >= .999) return y; x += .16 * ease((m - .60) / .40); y += .34 * (1. - ease(m / .80)); float k = .11 * sin(m * PI) + .001, h = sat(.5 + .5 * (y - x) / k); return mix(y, x, h) - k * h * (1. - h);
}
float lattice(float r, float th, Eye y)
{
    const float R = .80, IN = .80 * .258819; float d = r - mix(.02, .155, sat(y.on.x * 3.)), open_ = r - R;
    for (int j = 0; j < 12; j++) { float g = y.on[j % 3]; float t = th - float(j) * TAU / 12. + (1. - g) * 1.4; float l = max(abs(r * cos(t) - IN) - mix(-.02, .017, g), open_); d = min(d, l); vec2 n = vec2(r * sin(t), r * cos(t) - R * g); d = min(d, length(n) - mix(-.02, .040, g) - .012 * y.m); }
    return min(d, abs(r - R) - mix(-.02, .016, y.m));
}
float inkAt(vec2 e, Eye y) { float r = length(e) / .945, th = atan(e.x, -e.y) - y.ang; if (u_m3.w > .5) return lattice(r, th, y); return melt(marks(r, th, y.on), wheel(r, th), y.m); }
float relief(vec2 e, Eye y)
{
    float r = length(e), z = -.30 * (1. - r * r); float hole = mix(y.pupil, .212, y.red); z -= .20 * ss(hole + .02, hole - .05, r) * (1. - y.m);
    if (y.red > .01) { float d = inkAt(e, y); z += .135 * ss(.022, -.040, d) * y.red * sat(1. - y.blur * 5.) * mix(ss(.215, .30, r), 1., y.m); float g = .165 * ease((y.m - .72) / .28); z += .05 * sqrt(sat(1. - r * r / (g * g + 1e-5))) * step(.001, g); }
    return z * .80;
}
vec4 iris(vec2 p0)
{
    vec4 col = u_col, a = u_a, b = u_b, c = u_cm;
    vec2 p = p0 * 1.05; float r0 = length(p), w = max(fwidth(r0), .003); if (r0 > 1. + w) return vec4(0.);
    vec3 N = vec3(p, sqrt(sat(1. - r0 * r0))), ray = normalize(vec3(p * .16, -1.)); float sy = sin(col.g), cy = cos(col.g), sx = sin(col.b), cx = cos(col.b);
    vec3 F = vec3(sy * cx, sx, cy * cx), X = vec3(cy, 0., -sy), Y = normalize(vec3(0., 1., 0.) - F * F.y); X = normalize(X - F * dot(X, F)); mat3 to = mat3(X, Y, F);
    vec3 n = N * to, v = ray * to, Lw = normalize(vec3(-.50, -.62, .60)), L = Lw * to; Eye y; y.ang = col.r; y.red = sat(a.z * 1.4 - .2); y.m = c.w; y.blur = b.w; y.pupil = a.y; y.on = c.xyz; const float Z0 = .60, RI = .80;
    vec3 glow = mix(CYAN, vec3(1., .10, .10), a.z), k; float lit = .30 + .70 * a.x;
    float r = 0.;
    if (n.z > Z0)
    {
        vec3 d = refract(v, n, 1. / 1.22); vec3 q = n; float t0 = (n.z - (Z0 + .12)) / max(-d.z, .2); q += d * max(t0, 0.); float dt = (.12 + .46) / 30. / max(-d.z, .2); vec3 last = q;
        for (int s1 = 0; s1 < 30; s1++) { if (q.z < Z0 + relief(q.xy / RI, y)) break; last = q; q += d * dt; }
        for (int s2 = 0; s2 < 5; s2++) { vec3 h = (last + q) * .5; if (h.z < Z0 + relief(h.xy / RI, y)) q = h; else last = h; }
        vec2 e = q.xy / RI; r = length(e); float w1 = w * 1.5, dd = .006; float h0 = relief(e, y); vec3 nn = normalize(vec3(-(relief(e + vec2(dd, 0.), y) - h0) / (dd * RI), -(relief(e + vec2(0., dd), y) - h0) / (dd * RI), 1.));
        float tq = atan(e.y, e.x) + b.x, u = sat((r - a.y) / (1. - a.y)); vec2 c1 = vec2(cos(tq), sin(tq)); float f1 = noise(c1 * 17. + u * 1.1 + 3.), f2 = noise(c1 * 41. + u * 2.3 + 9.), f3 = noise(c1 * 88. + u * 3. + 21.); float fib = sat(f1 * .5 + f2 * .36 + f3 * .30 - .22); fib = fib * fib * 1.9;
        float jag = (f2 - .5) * .34, red = ease((a.z * 1.5 - u - .18 + jag) / .20), front = exp(-sq((a.z * 1.5 - u - .18 + jag) / .07)) * step(.001, a.z) * step(a.z, .995);
        float dif = sat(dot(nn, L)); vec3 H = normalize(L - v);
        k = mix(vec3(.006, .050, .170), vec3(.05, .36, .92), fib); k = mix(k, vec3(.62, .92, 1.12), sat(fib * 1.5 - .62) * (1. - u * .55)); k += vec3(.40, .85, 1.1) * exp(-sq((u - .14) / .05)) * .40 * (.5 + fib); k *= (.45 + .75 * dif) * lit * (1. + .55 * a.w);
        k *= mix(1., .40, ease((r - .62) / .38)); k = mix(k, vec3(.001, .008, .024) + vec3(.45, .85, 1.1) * exp(-r * r / (.0016 + .006 * a.w + .02 * b.y)) * a.x * 1.4, ss(a.y + w1, a.y - w1, r)); k += CYAN * exp(-sq((r - a.y) / .016)) * .55 * a.x;
        if (a.z > .001)
        {
            float th = atan(e.x, -e.y) - col.r, m = c.w; vec3 g = mix(vec3(.46, .008, .018), vec3(.95, .070, .060), ease((r - .14) / .42)); g *= .80 + .42 * fib; float band = ss(.775 - w1, .775 + w1, r); g = mix(g, vec3(.34, .022, .060) * (.85 + .35 * fib), band * mix(.62, 1., m));
            float ta = fract(th / TAU * 60.), tk = ss(.5 * w1 * 60. / (TAU * max(r, .1)) + .10, .06, abs(ta - .5)), dial = ss(.040, .040 - w1, abs(r - .405)) * tk * sat(c.z) * (1. - m) * .75;
            float sect = wrapA((th - .90) * 3.) / 3., ar = ss(.40, .37, abs(sect)), tb = fract(sect / .105 + .5), bow = r - .715 + sect * sect * .10; float scale_ = (ss(.006 + w1, .006, abs(bow)) + ss(.5 * w1 / (.105 * .7) + .07, .05, abs(tb - .5)) * step(0., bow) * ss(.062, .062 - w1, bow)) * ar * ease(m * 2. - 1.);
            float ink = 0.; int cnt = b.w > .004 ? 12 : 1; for (int j = 0; j < cnt; j++) { Eye y1 = y; y1.ang += cnt > 1 ? ((float(j) + .5) / float(cnt) - .5) * b.w : 0.; ink += ss(w1 * .8, -w1 * .8, inkAt(e, y1)); } ink /= float(cnt);
            float sh = ss(.05, -.05, inkAt(e + L.xy * .085, y)) * (1. - ink) * sat(1. - b.w * 5.);
            g *= (.52 + .72 * dif) * (1. - .62 * sh); g += vec3(1., .16, .10) * exp(-sq((r - .50) / .20)) * .16 * (1. - band); g = mix(g, vec3(.05, .003, .008), sat(max(dial, scale_)) * .9);
            vec3 metal = vec3(.012, .004, .007) + vec3(.07, .026, .030) * dif * dif + vec3(1., .80, .78) * pow(sat(dot(nn, H)), 90.) * .30 + vec3(1., .10, .08) * pow(1. - sat(nn.z), 1.6) * .85;
            float hollow = ss(.235, .20, r) * (1. - m); metal = mix(metal, vec3(.006, .001, .002), hollow); g = mix(g, metal, ink);
            float ge = .165 * ease((m - .72) / .28), gm = ss(ge + w1, ge - w1, r) * step(.001, ge); g = mix(g, vec3(.95, .060, .055) * (.55 + .70 * dif) + pow(sat(dot(nn, H)), 24.) * .5, gm);
            g *= 1. + .18 * a.w; g += vec3(1., .25, .18) * front * 1.4; k = mix(k, g, red);
        }
        k *= mix(1., .12, ss(.93, 1.0, r)); k += glow * exp(-sq((r - .985) / .020)) * .55 * lit;
        k += mix(CYAN, vec3(1.3, .35, .28), a.z) * b.y * exp(-r * r * 3.2) * .8;
    }
    else
    {
        k = mix(vec3(.008, .030, .068), vec3(.050, .006, .012), a.z) * (.5 + 1.6 * sat(dot(n, L))); float la = atan(n.x, -n.y) / TAU; float ln = exp(-sq((n.z - .47) / .010)) + .6 * exp(-sq((n.z - .20) / .008)); float tick = ss(.16, .08, abs(fract(la * 48.) - .5)) * step(.30, n.z) * step(n.z, .40);
        k += glow * (ln * .55 + tick * .38) * lit; k += glow * .30 * exp(-(Z0 - n.z) / .07) * lit;
    }
    vec3 rf = reflect(ray, N); float fr = pow(1. - sat(N.z), 3.); vec2 hl = vec2((p.x + .36) * .88 + (p.y + .43) * -.47, (p.y + .43) * .88 + (p.x + .36) * .47);
    k += vec3(1., .99, .98) * ss(1.10, .80, length(hl / vec2(.200, .070))) * .95 * lit; vec2 h2 = vec2(p.x - .34, p.y - .47); k += mix(vec3(.5, .8, 1.), vec3(1., .62, .58), a.z) * ss(1.2, .2, length(h2 / vec2(.11, .040))) * .30 * lit;
    float strip = ss(.10, 0., abs(r0 - .90)) * ss(.15, .85, dot(normalize(p + 1e-4), normalize(vec2(.45, .89)))); k += glow * strip * .42 * lit; k += mix(glow, vec3(1.), .25) * fr * .75 * lit;
    if (u_m3.w > .5) k = mix(k, vec3(k.r, max(k.g, k.r * .64), k.b), a.z);
    float al = ss(1. + w, 1. - w, r0) * col.a * sat(.25 + a.x * 2.) * b.z; return vec4(k, .985) * al;
}

// ---- vet loe ngang (ps_flare) va song am (ps_voice) ----
vec4 flare(vec2 p, vec4 col, float core, float skew) { p.y += p.x * p.x * skew; float x = abs(p.x), th = core * pow(sat(1. - x), 1.6) + .001; float g = exp(-p.y * p.y / (th * th)) * sat(1. - x), h = exp(-p.y * p.y / (th * th * .05)) * sat(1. - x * 1.15); vec3 k = col.rgb * g * .55 + mix(col.rgb, vec3(1.), .7) * h; return vec4(k * col.a, sat(g * .5 + h) * col.a); }
vec4 voice(vec2 p, float inner, float reach, float owner, float pres)
{
    float r = length(p), th = atan(p.x, p.y); const float NN = 96.; float s = (th / TAU + .5) * NN; float id = floor(s), fr = abs(fract(s) - .5); float age = abs(id + .5 - NN * .5);
    int n = int(min(95., age * 1.9)); float lv = u_hist[n]; float len = 1.5 / u_s + lv * reach; float w = max(fwidth(r), .6 / u_s);
    float arcw = TAU * r / NN; float bw = 1.25 / u_s; float bar = ss(bw + w * .5, bw - w * .5, fr * arcw) * ss(inner - w, inner, r) * ss(inner + len + w, inner + len, r); float fade = 1. - age / (NN * .5);
    vec3 k = mix(ICE, accent(), .25 + .6 * owner); float al = bar * (.20 + .80 * fade) * pres; return vec4(k * al * (1. + lv * .7), al);
}

void orbits(inout vec4 acc, vec2 P, bool near, float thin)
{
    float swing = u_m2.x; if (swing < .01 || u_m2.y > .5) return;
    float turnS = u_m7.z;
    for (int i = 0; i < 2; i++)
    {
        float sg = i == 0 ? 1. : -1.; float ax = .98 * swing + u_m4.z, az = sg * (.60 + u_b.x * .30) + turnS * 1.4 * sg;
        // nghich: tu the -> RotZ -> RotX
        vec3 o0 = rotX(rotZ(poseInv(vec3(P, 0.)), -az), -ax), od = rotX(rotZ(poseInv(vec3(0., 0., 1.)), -az), -ax);
        vec2 lp = o0.xy + od.xy * (-o0.z / od.z);
        float o = near ? .25 : -.25; over(acc, arc(lp, 118., thin * 1.4, o, .5, vec4(u_tone, (near ? .85 : .30) * swing), near ? .25 : 0., 0., 0.));
        float at = fract(u_b.x * .35 + u_m7.y * 2.5 + float(i) * .4); bool isNear = at > .25 && at < .75;
        if (isNear == near)
        {
            vec3 bead = poseFwd(rotZ(rotX(vec3(sin(at * TAU) * 118., -cos(at * TAU) * 118., 0.), ax), az)); float q = near ? 7. : 4.; vec2 d = P - bead.xy;
            over(acc, glowQ(d, q * 5., vec4(u_tone, .7 * swing), 1.)); over(acc, disc(d, q * .8, .6, vec4(u_pale, swing)));
        }
    }
}

void main()
{
    vec2 P = (v_px - u_c) / u_s; vec4 acc = vec4(0.);
    if (length(P) > 430.) { o_col = vec4(0.); return; }
    float lens = u_col.w, flood = u_a.z, lit = u_a.x, pres = u_m7.w, open_ = u_m1.x, drift = u_m1.y, work = u_m1.z, run = u_m1.w, knock = u_m2.z;
    bool small = u_m2.y > .5; float thin = small ? 3.2 : max(1.1, 1.25 / u_s);
    TY = -u_col.y * .85 + knock * .05; TX = u_col.z * .85 + knock * .035;
    vec3 tone = u_tone; vec3 pale = u_pale;
    // nen toi de anh sang co cho dua, ke ca khi desktop phia sau sang trang
    vec3 back = mix(u_m2.w > .5 ? vec3(.006, .070, .190) : vec3(.010, .050, .125), vec3(.22, .008, .020), flood);
    over(acc, disc(P, 205., 1., vec4(back, (small ? .85 : .96) * pres)));
    over(acc, glowQ(P, 260., vec4(tone, .16 * lit * pres + .22 * flood), 1.));
    if (u_b.y > .004) over(acc, glowQ(P, 420., vec4(tone, u_b.y * .55), 1.));
    orbits(acc, P, false, thin);
    vec3 mcol = mix(vec3(.030, .066, .120), vec3(.100, .018, .026), flood);
    // de mat so tinh + vach chia 72
    float ga = u_m3.x, gb = u_m3.y;
    if (!small && ga > 0.)
    {
        float rz = (1. - ga) * 2., zS = (1. - ga) * 500. - 6. * ga; float kz = 1900. / (1900. + zS * u_s);
        vec2 Q = P / kz; vec2 lp = rotZ(vec3(onPlane(Q, -9. + zS), 0.), -rz).xy;
        over(acc, metalArc(lp, 68., 76., 0., 360., 2.4, rz, Q, -9. + zS, mcol, ga, 0.));
        over(acc, ring(Q, 72., 3.4, 0., 1., vec4(pale, .75 * ga), 0., -9.6 + zS, rz, 0., 72.));
        over(acc, ring(Q, 68.4, thin, 0., 1., vec4(pale, .9 * ga), .30 + .35 * u_b.y, -8. + zS, rz, 0., 0.));
    }
    // ba cung kim loai, moi cung den tu mot do sau
    const vec3 PA = vec3(-20., 100., 184.), PB = vec3(88., 172., 328.), DT = vec3(38., -318., 41.);
    for (int i = 0; i < 3; i++)
    {
        float q = u_m5[i]; if (q <= 0.) continue; float away = 1. - q; float a0 = PA[i], a1 = PB[i]; float st = (a0 + 5.) / 360., sw = (a1 - a0 - 10.) / 360.;
        float hot = u_m6[i]; float fi = float(i);
        float zA = away * (i == 1 ? 900. : -760.); float kz = 1900. / (1900. + zA * u_s); vec2 Q = P / kz;
        float rz = radians(open_ * DT[i] + away * 60.) + drift * TAU * (i == 1 ? -1. : 1.) * .5; float rad = 86. + open_ * (3. + fi * 3.);
        vec4 tq = vec4(tone, q * (.85 + .15 * hot));
        if (small) { over(acc, ring(Q, rad, 11., st, sw, vec4(tone, q * .85), .1 + .9 * hot, -2., rz, 0., 0.)); continue; }
        float zf = 5. + fi * 8. + open_ * (fi - 1.) * 16.; vec2 lp = rotZ(vec3(onPlane(Q, zf), 0.), -rz).xy * (86. / rad);
        over(acc, metalArc(lp, 81., 94., a0 + 5., a1 - a0 - 10., 2.2, rz, Q, zf, mcol, q, .25 * hot));
        float zz = 4.4 + fi * 8. + open_ * (fi - 1.) * 16.;
        over(acc, ring(Q, rad + 2., 3.4, st + .012, sw - .024, tq, .45 + .9 * hot, zz, rz, 0., 0.));
        over(acc, ring(Q, rad - 4., thin, st + .012, sw - .024, vec4(pale, q * .7), 0., zz, rz, 0., 0.));
    }
    // qua cau: luon nhin thang ra, chi ben trong xoay
    if (lens > 0.)
    {
        float er = 70. * (1. + (1. - lens) * 2.2); vec2 ip = (P - vec2(knock * 1.6, 0.)) / er; over(acc, iris(ip));
    }
    if (small) { if (work > .01) over(acc, ring(P, 86., 6., fract(run), -.2, vec4(ICE, work), .9, -4., 0., 1., 0.)); o_col = acc * u_m4.w; return; }
    if (gb > 0.)
    {
        float o = open_ * 12.; float rx = (1. - gb) * 2.;
        over(acc, ring(P, 101. + o, thin * .8, 0., 1., vec4(tone, .50 * gb), 0., 2., 0., 0., 0.));
        over(acc, ring(P, 105.5 + o, 4.5, .06 + drift, .30, vec4(pale, .65 * gb), 0., 2., 0., 0., 120.));
        over(acc, ring(P, 105.5 + o, 3., .62 + drift, .045, vec4(pale, .95 * gb), .35, 2., 0., 0., 0.));
        over(acc, ring(P, 105.5 + o, 3., .68 + drift, .015, vec4(pale, .95 * gb), .35, 2., 0., 0., 0.));
    }
    if (work > .01) { over(acc, ring(P, 101. + open_ * 12., 2.6, fract(run), -.24, vec4(pale, work), .9, -7., 0., 1., 0.)); over(acc, ring(P, 101. + open_ * 12., 2.6, fract(run + .5), -.14, vec4(pale, work * .8), .9, -7., 0., 1., 0.)); }
    if (u_m3.z >= 0.) { float u = u_m3.z; over(acc, ring(P, 112. + 130. * easeOut(u), 3. * (1. - u) + .6, 0., 1., vec4(tone, (1. - u) * (1. - u)), .5, -10., 0., 0., 0.)); }
    if (flood > .2 && u_m7.x > .5) { float stv = max(u_b.y, .13 * flood); vec2 fp = vec2(P.x / 360., (P.y + 17.) / 45.); if (abs(fp.x) < 1. && abs(fp.y) < 1.) over(acc, flare(fp, vec4(1., .20, .20, sat(stv * 1.1)), .16 + .22 * u_b.y, -.9)); }
    orbits(acc, P, true, thin);
    if (u_m4.x > .01) over(acc, voice(P, 115. + open_ * 14., 62., u_m4.y > .5 ? 0. : 1., u_m4.x));
    // nen sang nhu buoc cuoi cua ban goc: phan qua sang bi ep mem, khong chay trang
    vec3 x = acc.rgb; vec3 ov = max(x - .82 * acc.a, 0.); x = min(x, .82 * acc.a) + .18 * acc.a * (1. - exp(-ov / max(.18 * acc.a, 1e-4)));
    o_col = vec4(x, acc.a) * u_m4.w;
}
