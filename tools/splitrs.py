"""splitrs.py <file.rs> <mods_dir> name:start_line[:next_item_line] ...
next_item_line: dòng của mục cấp cao KẾ TIẾP ở lại file gốc (doc/attr phía trên nó cũng ở lại).
Chuyển các khoảng dòng (bắt đầu ở 1 mục cấp cao, kèm doc/attr phía trên) sang src/<mod>/<name>.rs.
Mục private trong phần chuyển đổi thành pub(super); file gốc thêm `mod name; pub use name::*;`."""
import io, re, sys
path, mdir = sys.argv[1], sys.argv[2]
L = io.open(path, encoding='utf-8').read().split('\n')
specs = []
for a in sys.argv[3:]:
    p = a.split(':')
    specs.append((p[0], int(p[1]), int(p[2]) if len(p) > 2 else None))
def back(n):  # lùi qua doc comment / attr / dòng trống liền trên
    i = n - 1
    while i - 1 >= 0 and (L[i-1].startswith('///') or L[i-1].startswith('#[') or L[i-1].startswith('//')):
        i -= 1
    return i  # 0-based start
starts = sorted([(back(s), name, e) for name, s, e in specs])
top = re.compile(r'^(async fn|fn|const|static|struct|enum|type|trait) ')
meth = re.compile(r'^    (async fn|fn|const) ')
out_idx = set()
chunks = []
for k, (s0, name, e) in enumerate(starts):
    if e is None:
        e0 = starts[k+1][0] if k + 1 < len(starts) else len(L)
    else:
        e0 = back(e)  # dừng trước mục kế tiếp (kèm doc/attr của nó)
        if k + 1 < len(starts):
            e0 = min(e0, starts[k+1][0])
    seg = L[s0:e0]
    out = []
    depth_struct = False
    trait_impl = False
    for ln in seg:
        if re.match(r'^(unsafe )?impl\b', ln):
            trait_impl = ' for ' in ln
        if top.match(ln):
            ln = 'pub(super) ' + ln
            depth_struct = ln.startswith('pub(super) struct') and ln.rstrip().endswith('{')
        elif meth.match(ln) and not trait_impl:
            ln = '    pub(super) ' + ln[4:]
        elif depth_struct and re.match(r'^    [a-z_][a-z0-9_]*: ', ln):
            ln = '    pub(super) ' + ln[4:]
        if ln == '}':
            depth_struct = False
        out.append(ln)
    chunks.append((name, out))
    out_idx.update(range(s0, e0))
import os
os.makedirs(mdir, exist_ok=True)
for name, out in chunks:
    body = '\n'.join(out).strip('\n')
    io.open(os.path.join(mdir, name + '.rs'), 'w', encoding='utf-8', newline='').write(
        '//! Tách từ ' + os.path.basename(path) + ' (t113 P4: chia file lớn, không đổi hành vi).\n#![allow(unused_imports)]\nuse super::*;\n\n' + body + '\n')
keep = [l for i, l in enumerate(L) if i not in out_idx]
# chèn khai báo mod sau khối use đầu tiên
decl = []
for name, _ in chunks:
    decl += ['mod ' + name + ';', '#[allow(unused_imports)]', 'pub use ' + name + '::*;']
ins = max(i for i, l in enumerate(keep[:80]) if l.startswith('use ') or l.startswith('    ') and keep[i-1].startswith('use ') or l == '};') + 1
keep = keep[:ins] + [''] + decl + keep[ins:]
io.open(path, 'w', encoding='utf-8', newline='').write('\n'.join(keep))
print('ok', [(n, len(o)) for n, o in chunks], 'goc còn', len(keep))
