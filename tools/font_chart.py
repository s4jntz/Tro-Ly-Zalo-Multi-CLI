"""Anh bang chu: 134 chu Viet co dau cua DCB Oxa VN (Medium + SemiBold), co duong ascent/descent de soi dau bi cat/de.
python -I tools/font_chart.py <thu muc font> <anh ra.png>"""
import sys, unicodedata
from PIL import Image, ImageDraw, ImageFont
sys.path.insert(0, __file__.rsplit('\\', 1)[0].rsplit('/', 1)[0])
from build_font_vn import vn_chars
d, out = sys.argv[1], sys.argv[2]
chars = vn_chars(); low = chars[:67]; up = chars[67:]
SZ = 64; cell = 92; cols = 17
fonts = [('Medium', ImageFont.truetype(d + '/DCBOxaVN-Medium.ttf', SZ)), ('SemiBold', ImageFont.truetype(d + '/DCBOxaVN-SemiBold.ttf', SZ))]
rows_per = (len(low) + cols - 1) // cols
H = 60 + len(fonts) * (2 * rows_per * (cell + 14) + 70) + 160
im = Image.new('RGB', (cols * cell + 40, H), (6, 12, 18)); dr = ImageDraw.Draw(im)
lab = ImageFont.truetype(d + '/DCBOxaVN-Medium.ttf', 22)
dr.text((20, 14), 'DCB Oxa VN — 134 chữ có dấu tiếng Việt (vạch đỏ: đỉnh / đáy dòng)', font=lab, fill=(120, 220, 255))
y = 60
for name, ft in fonts:
    dr.text((20, y), name, font=lab, fill=(255, 190, 90)); y += 34
    asc, desc = ft.getmetrics()
    for group in (low, up):
        for i, ch in enumerate(group):
            cx = 20 + (i % cols) * cell; cy = y + (i // cols) * (cell + 14)
            top = cy; base = cy + asc; bot = cy + asc + desc
            dr.line([(cx, top), (cx + cell - 8, top)], fill=(150, 40, 40)); dr.line([(cx, bot), (cx + cell - 8, bot)], fill=(150, 40, 40))
            dr.line([(cx, base), (cx + cell - 8, base)], fill=(30, 60, 80))
            dr.text((cx + 8, top), ch, font=ft, fill=(225, 240, 255))
        y += rows_per * (cell + 14) + 6
    y += 20
sample = ['ĐANG NGHE · TỔNG QUAN · NHÂN XỬ LÝ · Ổ ĐĨA', 'Trợ lý riêng của Trần Văn An — Thứ Năm, 24 tháng 12', 'ẤẦẨẪẬ ẮẰẲẴẶ ỐỒỔỖỘ ỚỜỞỠỢ ỨỪỬỮỰ ẾỀỂỄỆ']
for s_ in sample:
    dr.text((20, y), s_, font=ImageFont.truetype(d + '/DCBOxaVN-Medium.ttf', 34), fill=(225, 240, 255)); y += 48
im = im.crop((0, 0, im.width, y + 10)); im.save(out); print(out, im.size)
