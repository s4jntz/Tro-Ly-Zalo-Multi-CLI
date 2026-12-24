"""Tao assets/dcb.ico (16..256, khu rang cua 4x) - cung hinh voi gui::icon_rgba (o chat xanh, bong chat trang, 2 mat).
Chay: python -I tools/make_icon.py <thu muc repo>"""
import sys
from PIL import Image

def draw(n, ss=4):
    N = n * ss
    f = float(N)
    im = Image.new('RGBA', (N, N), (0, 0, 0, 0))
    px = im.load()
    for y in range(N):
        for x in range(N):
            fx, fy = x + 0.5, y + 0.5
            r = f * 0.22
            dx = abs(fx - min(max(fx, r), f - r)); dy = abs(fy - min(max(fy, r), f - r))
            if dx * dx + dy * dy > r * r:
                continue
            c = (31, 111, 235, 255)
            bx0, bx1, by0, by1 = f * 0.2, f * 0.8, f * 0.24, f * 0.68
            br = f * 0.12
            ddx = abs(fx - min(max(fx, bx0 + br), bx1 - br)); ddy = abs(fy - min(max(fy, by0 + br), by1 - br))
            in_b = bx0 <= fx <= bx1 and by0 <= fy <= by1 and ddx * ddx + ddy * ddy <= br * br
            in_t = by1 - ss < fy < f * 0.82 and f * 0.3 < fx < f * 0.3 + (f * 0.82 - fy) * 0.9
            if in_b or in_t:
                c = (255, 255, 255, 255)
                for ex in (0.39, 0.61):
                    if (fx - f * ex) ** 2 + (fy - f * 0.46) ** 2 <= (f * 0.065) ** 2:
                        c = (31, 111, 235, 255)
            px[x, y] = c
    return im.resize((n, n), Image.LANCZOS)

root = sys.argv[1]
sizes = [16, 20, 24, 32, 40, 48, 64, 256]
big = draw(256)
imgs = {s: (big if s == 256 else draw(s)) for s in sizes}
big.save(root + '/assets/dcb.ico', format='ICO', sizes=[(s, s) for s in sizes], append_images=[imgs[s] for s in sizes if s != 256])
chk = Image.open(root + '/assets/dcb.ico')
print('dcb.ico sizes:', sorted(chk.info.get('sizes', [])))
