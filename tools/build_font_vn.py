"""Dung font HUD "DCB Oxa VN" tu Oxanium (OFL 1.1) - them du 134 chu co dau tieng Viet.
Oxanium goc thieu 98/134 chu Viet (thieu dau hoi, nang, moc o/u va dau chong). Font nay:
- tach ban tinh Medium (500) va SemiBold (600) tu font bien thien,
- ghep chu thieu = chu goc + dau co san; dau chong kieu Viet (sac/huyen/hoi ben phai mu, nga tren mu; dau tren trang),
- ve them dau hoi, dau nang (U+0323 = dau cham vuong cua font), moc o/u theo net vuong cua Oxanium,
- dat lai ascent cho chu hoa co dau chong khong vuot dong (chieu cao dong ~1.2 em, gan Bahnschrift),
- doi ten (khong dung ten Oxanium), giu giay phep OFL.
Chay: python -I tools/build_font_vn.py <Oxanium.ttf> <thu muc ra>   (can fonttools)"""
import sys, unicodedata
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.boundsPen import BoundsPen

TONES = {'\u0300': 'uni0300', '\u0301': 'uni0301', '\u0303': 'uni0303', '\u0309': 'hook', '\u0323': 'dotb'}
MODS = {'\u0302': 'uni0302', '\u0306': 'uni0306'}

def vn_chars():
    out = []
    for b in 'aăâeêioôơuưy':
        for t in ['', '\u0300', '\u0301', '\u0303', '\u0309', '\u0323']:
            out.append(unicodedata.normalize('NFC', b + t))
    out.append('đ')
    out = [c for c in out if c not in 'aeiouy']
    return out + [c.upper() for c in out]

def build(src, weight, outp, style):
    f = instancer.instantiateVariableFont(TTFont(src), {'wght': weight})
    for t in ('fpgm', 'prep', 'cvt ', 'gasp'):  # bo hinting (egui khong dung; glyph moi khong co lenh hint)
        if t in f:
            del f[t]
    gs = f.getGlyphSet(); glyf = f['glyf']; hm = f['hmtx'].metrics; cm = f.getBestCmap()
    order = f.getGlyphOrder()

    def bounds(name_or_rec):
        bp = BoundsPen(gs)
        if isinstance(name_or_rec, str):
            gs[name_or_rec].draw(bp)
        else:
            name_or_rec.replay(bp)
        return bp.bounds

    def rec(name):
        r = DecomposingRecordingPen(gs); gs[name].draw(r); return r

    stem = bounds('dotlessi'); stem = stem[2] - stem[0]
    t = round(stem * 0.66)  # net dau ~ net dau sac

    # vi tri ghep dau cua tung chu goc (lay tu chu co san trong font: vd aacute = a + uni0301 dich 560)
    anchor = {}
    for n in order:
        g = glyf[n]
        if g.isComposite() and len(g.components) == 2 and g.components[1].glyphName.startswith('uni03'):
            anchor.setdefault(g.components[0].glyphName, g.components[1].x)
    anchor.setdefault('dotlessi', anchor.get('i', anchor.get('dotlessi')))

    new = {}  # ten -> (danh sach (ham ve), advance)

    def poly(pen, pts):
        a = sum(pts[i][0] * pts[(i + 1) % len(pts)][1] - pts[(i + 1) % len(pts)][0] * pts[i][1] for i in range(len(pts)))
        if a > 0:  # TrueType: duong ngoai chieu kim dong ho
            pts = pts[::-1]
        pen.moveTo(pts[0])
        for p in pts[1:]:
            pen.lineTo(p)
        pen.closePath()

    def hook_pts(cx, y0, w, h):
        x0 = cx - w / 2; x1 = cx + w / 2; ym = y0 + h * 0.48; xs = cx - t / 2 + w * 0.06; c = t * 0.55
        return [(x0, y0 + h), (x1 - c, y0 + h), (x1, y0 + h - c), (x1, ym - t), (xs + t, ym - t), (xs + t, y0),
                (xs, y0), (xs, ym), (x1 - t, ym), (x1 - t, y0 + h - t), (x0, y0 + h - t)]

    circ_lo = bounds('uni0302'); circ_cap = bounds('uni0302.cap')
    mid_lo = (circ_lo[0] + circ_lo[2]) / 2; mid_cap = (circ_cap[0] + circ_cap[2]) / 2
    ac_lo = bounds('uni0301'); ac_cap = bounds('uni0301.cap')
    # dau hoi (mark, toa do giong dau khac: advance 0, nam ben trai goc)
    for nm, mid, y0 in (('hook', mid_lo, ac_lo[1]), ('hook.cap', mid_cap, ac_cap[1])):
        p = TTGlyphPen(None); poly(p, hook_pts(mid + t * 0.25, y0, t * 2.5, (ac_lo[3] - ac_lo[1]) * 0.9))
        new[nm] = (p.glyph(), 0)
    # dau nang = dau cham vuong cua font, nho lai, duoi chan chu
    per = bounds('period'); s = 0.78
    for nm, mid in (('dotb', mid_lo), ('dotb.cap', mid_cap)):
        p = TTGlyphPen(None); w = (per[2] - per[0]) * s; hh = (per[3] - per[1]) * s; top = -48
        rec('period').replay(TransformPen(p, (s, 0, 0, s, mid - w / 2 - per[0] * s, top - hh - per[1] * s)))
        new[nm] = (p.glyph(), 0)

    def mark_rec(name):
        if name in new:
            r = DecomposingRecordingPen(gs); new[name][0].draw(r, glyf); return r
        return rec(name)

    def mark_bounds(name):
        bp = BoundsPen(None); mark_rec(name).replay(bp); return bp.bounds

    # chu co moc: o u O U + moc vuong o goc tren phai
    for base, nm in (('o', 'ohorn'), ('u', 'uhorn'), ('O', 'Ohorn'), ('U', 'Uhorn')):
        b = bounds(base); adv = hm[base][0]; rsb = adv - b[2]
        up = base.isupper(); w = stem * (1.15 if up else 1.05); h = stem * (1.2 if up else 1.05); th = round(stem * 0.92)
        x0 = b[2] - th; x1 = b[2] + w; yb = b[3] - th; yt = b[3] + h
        p = TTGlyphPen(None); rec(base).replay(p)
        poly(p, [(x0, b[3]), (x1 - th, b[3]), (x1 - th, yt), (x1, yt), (x1, yb), (x0, yb)])
        new[nm] = (p.glyph(), round(x1 + rsb))
        anchor[nm] = anchor[base]
    cm_new = {0x01A1: 'ohorn', 0x01B0: 'uhorn', 0x01A0: 'Ohorn', 0x01AF: 'Uhorn', 0x0309: 'hook', 0x0323: 'dotb'}

    def place(p, name, dx, dy, s=1.0, sy=None, at=None):
        """ve dau `name`, co s; `at`=(x_min, y_min) dat goc duoi trai cua dau (sau khi co) vao do"""
        sy = s if sy is None else sy
        r = mark_rec(name)
        if at is not None:
            mb = mark_bounds(name); dx = at[0] - mb[0] * s; dy = at[1] - mb[1] * sy
        r.replay(TransformPen(p, (s, 0, 0, sy, dx, dy)))

    def glyph_of(ch):
        return cm.get(ord(ch)) or cm_new.get(ord(ch))

    made = 0
    for ch in vn_chars():
        if glyph_of(ch):
            continue
        d = unicodedata.normalize('NFD', ch)
        up = d[0].isupper()
        mods = [c for c in d[1:] if c in MODS]; horn = '\u031b' in d; tone = next((c for c in d[1:] if c in TONES), None)
        base = d[0]
        if horn:
            bname = {'o': 'ohorn', 'u': 'uhorn', 'O': 'Ohorn', 'U': 'Uhorn'}[base]
        elif base == 'i' and tone != '\u0323':
            bname = 'dotlessi'  # i co dau tren: bo cham; i nang (ị) giu cham
        else:
            bname = cm[ord(base)]
        ax = anchor[bname if bname in anchor else cm[ord(base)]]
        p = TTGlyphPen(None)
        if bname in new:
            r = DecomposingRecordingPen(gs); new[bname][0].draw(r, glyf); r.replay(p); adv = new[bname][1]
        else:
            rec(bname).replay(p); adv = hm[bname][0]
        cap = '.cap' if up else ''
        if mods:
            m = MODS[mods[0]]
            if tone in (None, '\u0323'):
                place(p, m + cap, ax, 0)
            else:
                # chu hoa: dau duoi (ban thuong) thap + dau tren nho de khong vuot dong
                if up:
                    mb = mark_bounds(m); sy0 = 0.85
                    place(p, m, 0, 0, 1.0, sy0, at=(ax + mb[0], 715))
                    mb_y = (715, 715 + (mb[3] - mb[1]) * sy0); mx = (ax + mb[0], ax + mb[2]); ts = 0.75
                else:
                    mb = mark_bounds(m); place(p, m, ax, 0)
                    mb_y = (mb[1], mb[3]); mx = (ax + mb[0], ax + mb[2]); ts = 1.0
                tn = TONES[tone]; tb = mark_bounds(tn); tw = (tb[2] - tb[0]) * ts
                if m == 'uni0302' and tone != '\u0303':
                    # mu + sac/huyen/hoi: dau thanh ben phai mu, cao nua mu
                    place(p, tn, 0, 0, ts, at=(mx[1] - tw * 0.18, mb_y[0] + (mb_y[1] - mb_y[0]) * 0.5))
                else:
                    # mu + nga, trang + dau: chong len tren
                    place(p, tn, 0, 0, ts, at=((mx[0] + mx[1]) / 2 - tw / 2, mb_y[1] + (12 if up else 16)))
        if tone == '\u0323':
            place(p, 'dotb' + cap, ax, 0)
        elif tone and not mods:
            place(p, TONES[tone] + cap, ax, 0)
        g = p.glyph()
        name = 'uni%04X' % ord(ch)
        new[name] = (g, adv); cm_new[ord(ch)] = name; made += 1

    # ghi vao font
    for name, (g, adv) in new.items():
        if name not in glyf.glyphs:
            order.append(name)
        glyf[name] = g
        g.recalcBounds(glyf)
        hm[name] = (adv, getattr(g, 'xMin', 0))
    f.setGlyphOrder(order)
    for st in f['cmap'].tables:
        if st.isUnicode():
            for cp, nm in cm_new.items():
                if st.format != 4 or cp <= 0xFFFF:
                    st.cmap[cp] = nm
    if 'post' in f and f['post'].formatType == 2:
        f['post'].extraNames = []; f['post'].mapping = {}
    # khong de chu nao vuot dong
    ymax = max(getattr(glyf[cm_new.get(ord(c)) or cm[ord(c)]], 'yMax', 0) for c in vn_chars())
    asc = max(1000, int(ymax) + 4)
    f['hhea'].ascent = asc; f['hhea'].descent = -250; f['hhea'].lineGap = 0
    o = f['OS/2']; o.sTypoAscender = asc; o.sTypoDescender = -250; o.sTypoLineGap = 0; o.usWinAscent = asc; o.usWinDescent = 250
    o.fsSelection |= 1 << 7  # USE_TYPO_METRICS
    fam = 'DCB Oxa VN'
    nmt = f['name']
    for rid in list({r.nameID for r in nmt.names}):
        if rid in (1, 2, 3, 4, 6, 16, 17, 25):
            nmt.removeNames(nameID=rid)
    ps = 'DCBOxaVN-' + style.replace(' ', '')
    for rid, val in ((1, fam + ' ' + style), (2, 'Regular'), (3, ps + ';DCB'), (4, fam + ' ' + style), (6, ps), (16, fam), (17, style)):
        nmt.setName(val, rid, 3, 1, 0x409)
    old5 = nmt.getDebugName(5) or ''
    nmt.removeNames(nameID=5)
    nmt.setName((old5 + '; DCB: them chu tieng Viet').strip('; '), 5, 3, 1, 0x409)
    for t in ('STAT',):
        if t in f:
            del f[t]
    f.save(outp)
    chk = TTFont(outp).getBestCmap()
    miss = [c for c in vn_chars() if ord(c) not in chk]
    print(f'{outp}: {made} chu moi, thieu {len(miss)}/{len(vn_chars())}, ascent {asc}, ymax {ymax:.0f}')
    return miss

if __name__ == '__main__':
    src, out = sys.argv[1], sys.argv[2]
    m = build(src, 500, out + '/DCBOxaVN-Medium.ttf', 'Medium')
    m += build(src, 600, out + '/DCBOxaVN-SemiBold.ttf', 'SemiBold')
    sys.exit(1 if m else 0)
