// Gmail cua anh, chay TRONG khung Gmail an cua DCB (cung phien anh da dang nhap).
// Primary t044 (anh 14/12): HUD tu ve hop thu, khong hien web Google.
// Chi doc: danh sach (tren trang Gmail) + noi dung thu (ban in cua Gmail). Ket qua gui ve DCB qua window.ipc,
// khong gui ra ngoai may. Khong doc cookie / token.
var __dcb = (function () {
  const send = o => window.ipc && window.ipc.postMessage(JSON.stringify(o));
  // NFC: Gmail co cho ghi dau tach roi (a + dau sac), so chu phai chuan hoa truoc
  const clean = s => String(s || '').normalize('NFC').replace(/\s+/g, ' ').trim();
  const vis = el => !!el && el.getClientRects().length > 0;
  // Gmail co the viet lai dia chi trang (vd %20 -> +): so sanh sau khi giai ma
  const norm = h => { try { return decodeURIComponent(String(h).replace(/\+/g, ' ')).toLowerCase().trim(); } catch (e) { return String(h); } };
  // Gmail bat Trusted Types: phan tich HTML phai qua 1 policy rieng (chi de doc ban in, khong chen vao trang)
  function html(s) {
    if (!window.trustedTypes) return s;
    if (!window.__dcbPol) window.__dcbPol = trustedTypes.createPolicy('dcb-mail', { createHTML: x => x });
    return window.__dcbPol.createHTML(s);
  }

  function empty() {
    return [...document.querySelectorAll('td.TC')].some(vis);
  }

  function rows() {
    const out = [];
    for (const tr of document.querySelectorAll('tr.zA')) {
      if (!vis(tr)) continue;
      const lg = tr.querySelector('[data-legacy-thread-id]');
      const th = tr.querySelector('[data-thread-id]');
      const ppl = [...tr.querySelectorAll('span[email]')];
      const f = ppl[0];
      const dt = tr.querySelector('td.xW span[title]') || tr.querySelector('td.xW span');
      const sn = tr.querySelector('span.y2');
      out.push({
        id: lg ? lg.getAttribute('data-legacy-thread-id') : '',
        tid: th ? th.getAttribute('data-thread-id').replace(/^#/, '') : '',
        from: f ? clean(f.getAttribute('name') || f.textContent) : '',
        email: f ? clean(f.getAttribute('email')) : '',
        n: ppl.length,
        subj: clean((tr.querySelector('span.bog') || {}).textContent),
        snip: sn ? clean(sn.textContent).replace(/^[-–]\s*/, '') : '',
        date: dt ? clean(dt.textContent) : '',
        full_date: dt ? clean(dt.getAttribute('title')) : '',
        unread: tr.classList.contains('zE'),
      });
    }
    return out;
  }

  // doi trang danh sach `want` hien xong (dau hieu: danh sach thoi doi 0,7 giay); khong dung rAF (trang dang an)
  function waitList(want, before, maxMs) {
    return new Promise(res => {
      const t0 = Date.now();
      let last = null, changed = Date.now(), done = false, iv = 0;
      const obs = new MutationObserver(() => check());
      function check() {
        if (done) return;
        const r = rows();
        const sig = r.map(x => x.id + (x.unread ? '*' : '')).join(',') + '|' + (r.length ? 'r' : empty() ? 'e' : '');
        if (sig !== last) { last = sig; changed = Date.now(); }
        const moved = sig !== before || Date.now() - t0 > 2500;
        const ready = norm(location.hash) === norm(want) && (r.length || empty()) && moved;
        if ((ready && Date.now() - changed > 700) || Date.now() - t0 > maxMs) {
          done = true; obs.disconnect(); clearInterval(iv);
          res({ rows: r, ok: !!ready });
        }
      }
      obs.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'style'] });
      iv = setInterval(check, 250);
      check();
    });
  }

  async function list(q) {
    const want = q ? '#search/' + encodeURIComponent(q) : '#inbox';
    const r0 = rows();
    const before = r0.map(x => x.id + (x.unread ? '*' : '')).join(',') + '|' + (r0.length ? 'r' : empty() ? 'e' : '');
    const was = location.hash;
    if (norm(was) !== norm(want)) location.hash = want;
    // da o dung trang: khong can doi danh sach doi; vua chuyen trang: doi danh sach moi thay danh sach cu
    const r = await waitList(want, norm(was) === norm(want) ? null : before, 9000);
    if (q) setTimeout(() => { location.hash = '#inbox'; }, 50); // tieu de trang (so chua doc) theo hop thu den
    if (!r.ok && !r.rows.length) throw new Error('trang Gmail chưa hiện danh sách thư');
    return r.rows;
  }

  async function fullcount() {
    try {
      const r = await fetch('/mail/u/0/feed/atom', { credentials: 'include', cache: 'no-store' });
      if (!r.ok) return -1;
      const x = new DOMParser().parseFromString(html(await r.text()), 'text/xml');
      const f = x.querySelector('fullcount');
      return f ? +f.textContent || 0 : -1;
    } catch (e) { return -1; }
  }

  // ---- doc thu: ban in cua Gmail -> chu (bo script / anh / style), link danh so [n]
  function unwrap(h) {
    try {
      const u = new URL(h, 'https://mail.google.com/');
      if (/(^|\.)google\.[a-z.]+$/.test(u.hostname) && u.pathname === '/url') return u.searchParams.get('q') || u.searchParams.get('url') || h;
      return u.href;
    } catch (e) { return ''; }
  }
  const BLOCK = /^(P|DIV|TR|LI|H[1-6]|TABLE|BLOCKQUOTE|HR|UL|OL|PRE|SECTION|ARTICLE|HEADER|FOOTER|CENTER)$/;
  function walk(node, links) {
    let s = '';
    for (const n of node.childNodes) {
      if (n.nodeType === 3) { s += n.nodeValue.replace(/[ \t\r\n ]+/g, ' '); continue; }
      if (n.nodeType !== 1) continue;
      const t = n.tagName;
      if (/^(SCRIPT|STYLE|IMG|HEAD|NOSCRIPT|SVG|IFRAME|OBJECT|EMBED|TITLE|META|LINK|BUTTON|INPUT|SELECT|FORM)$/.test(t)) continue;
      if (t === 'BR') { s += '\n'; continue; }
      let inner = walk(n, links);
      if (t === 'A') {
        const h = unwrap(n.getAttribute('href') || '');
        if (/^https?:\/\//i.test(h) && inner.trim() && links.length < 60) {
          let k = links.indexOf(h);
          if (k < 0) { links.push(h); k = links.length - 1; }
          inner = inner + ' [' + (k + 1) + ']';
        }
      }
      if (t === 'LI') inner = '• ' + inner;
      if (t === 'TD' || t === 'TH') inner = inner + ' ';
      s += BLOCK.test(t) ? '\n' + inner + '\n' : inner;
    }
    return s;
  }
  const tidy = s => s.split('\n').map(l => l.replace(/ +/g, ' ').trim()).join('\n').replace(/\n{3,}/g, '\n\n').trim().slice(0, 60000);

  function parsePrint(d) {
    const links = [];
    const sj = d.querySelector('.maincontent font[size="+1"]') || d.querySelector('.maincontent b');
    const subj = clean(sj ? sj.textContent : d.title);
    const msgs = [];
    for (const t of d.querySelectorAll('table.message')) {
      const rs = t.rows;
      const head = rs[0];
      const from = head && head.cells[0] ? clean(head.cells[0].textContent) : '';
      const date = head && head.cells.length > 1 ? clean(head.cells[head.cells.length - 1].textContent) : '';
      const rec = t.querySelector('.recipient');
      const to = rec ? clean(rec.textContent) : '';
      const body = rs.length > 1 ? tidy(walk(rs[rs.length - 1], links)) : '';
      msgs.push({ from, date, to, body });
    }
    if (!msgs.length) {
      const mc = d.querySelector('.maincontent') || d.body;
      msgs.push({ from: '', date: '', to: '', body: tidy(walk(mc, links)) });
    }
    return { subj, msgs, links };
  }

  function ik() {
    try { if (window.GLOBALS && /^[0-9a-f]{6,16}$/.test(String(GLOBALS[9]))) return String(GLOBALS[9]); } catch (e) { }
    for (const s of document.scripts) {
      const m = (s.textContent || '').match(/GLOBALS\s*=\s*\[(?:[^,\]]*,){9}\s*"([0-9a-f]{6,16})"/);
      if (m) return m[1];
    }
    return '';
  }

  async function read(a) {
    const k = ik();
    const base = '/mail/u/0/?' + (k ? 'ik=' + k + '&' : '') + 'view=pt&search=all&';
    const urls = [];
    if (/^thread-[a-z]:\d+$/.test(a.tid || '')) urls.push(base + 'permthid=' + encodeURIComponent(a.tid));
    if (/^[0-9a-f]{6,24}$/.test(a.id || '')) urls.push(base + 'th=' + a.id);
    if (!urls.length) throw new Error('mã thư không hợp lệ');
    let last = '';
    for (const u of urls) {
      try {
        const r = await fetch(u, { credentials: 'include', cache: 'no-store' });
        if (!r.ok) { last = 'HTTP ' + r.status; continue; }
        const d = new DOMParser().parseFromString(html(await r.text()), 'text/html');
        if (!d.querySelector('table.message') && !d.querySelector('.maincontent')) { last = 'trang in không có thư'; continue; }
        return parsePrint(d);
      } catch (e) { last = String(e && e.message || e); }
    }
    throw new Error('không mở được thư (' + last + ')');
  }

  // ---- sua thu (dot B, anh 14/12): mo luong thu trong khung an roi bam nut Gmail
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const press = el => { for (const t of ['mousedown', 'mouseup', 'click']) el.dispatchEvent(new MouseEvent(t, { bubbles: true, cancelable: true, view: window })); };
  const lab = e => (e.getAttribute('aria-label') || e.getAttribute('data-tooltip') || '').normalize('NFC');
  const buttons = () => [...document.querySelectorAll('[role="button"],[act]')].filter(vis);
  const byAct = a => buttons().find(e => e.getAttribute('act') === a);
  const byLab = re => buttons().find(e => re.test(lab(e)));
  // nhan dang gan tren luong thu (nut "Xoa nhan X khoi cuoc tro chuyen nay")
  function chips() {
    const out = [];
    for (const e of buttons()) {
      const m = lab(e).match(/^(?:Xoá|Xóa) nhãn (.+) khỏi cuộc trò chuyện này$/) || lab(e).match(/^Remove label (.+) from this conversation$/i);
      if (m) out.push(m[1]);
    }
    return out;
  }
  function toast() {
    const t = [...document.querySelectorAll('.bAq, [role="alert"]')].filter(vis).map(e => clean(e.textContent)).filter(x => x);
    return t.join(' | ').slice(0, 200);
  }
  async function until(f, ms) {
    const t0 = Date.now();
    while (Date.now() - t0 < ms) { const v = f(); if (v) return v; await sleep(200); }
    return f();
  }
  async function openThread(hex) {
    if (!/^[0-9a-f]{6,24}$/.test(hex)) throw new Error('mã thư không hợp lệ');
    // ve danh sach truoc (Gmail doi dia chi ma cu sang ma moi), roi mo dung luong thu
    if (!/^#inbox$/.test(location.hash)) { location.hash = '#inbox'; await until(() => ![...document.querySelectorAll('h2.hP')].some(vis), 5000); }
    location.hash = '#all/' + hex;
    const ok = await until(() => location.hash.startsWith('#all/') && [...document.querySelectorAll('h2.hP')].some(vis) && (byAct('7') || byAct('10')), 10000);
    if (!ok) throw new Error('không mở được luồng thư trong Gmail');
    await sleep(500);
  }
  // muc (tab) cua Gmail cung hien trong "Gan nhan la": bot KHONG doi muc (bo chon nham -> thu nhay sang tab Chinh)
  const CATS = /^(chính|primary|mạng xã hội|social|cập nhật|updates|diễn đàn|forums|quảng cáo|promotions|hộp thư đến|inbox)$/i;
  async function labelPick(name, on) {
    if (!name.trim()) throw new Error('thiếu tên nhãn');
    if (CATS.test(name.trim())) throw new Error('"' + name + '" là mục / hộp thư của Gmail, không phải nhãn (dùng archive / inbox)');
    const more = byLab(/tuỳ chọn email khác|tùy chọn email khác|more email options/i);
    if (!more) throw new Error('không thấy nút "Tuỳ chọn khác" của Gmail');
    press(more);
    const item = await until(() => [...document.querySelectorAll('[role="menuitem"]')].filter(vis).find(e => /^(gắn nhãn là|label as)/i.test(clean(e.textContent))), 3000);
    if (!item) throw new Error('không thấy mục "Gắn nhãn là"');
    const seen = new Set([...document.querySelectorAll('input')].filter(vis));
    // menu con cua Gmail mo khi re chuot vao muc
    for (const t of ['mouseover', 'mouseenter', 'mousemove']) item.dispatchEvent(new MouseEvent(t, { bubbles: true, view: window }));
    const box = await until(() => [...document.querySelectorAll('input')].filter(vis).find(e => !seen.has(e)), 3000);
    if (!box) throw new Error('không mở được ô chọn nhãn');
    box.focus(); box.value = name; box.dispatchEvent(new Event('input', { bubbles: true })); box.dispatchEvent(new KeyboardEvent('keyup', { bubbles: true, key: 'a' }));
    const cb = await until(() => [...document.querySelectorAll('[role="menuitemcheckbox"]')].filter(vis).find(e => clean(e.textContent).toLowerCase() === name.toLowerCase()), 3000);
    if (!cb) { document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', keyCode: 27, bubbles: true })); throw new Error('không có nhãn "' + name + '" (bot không tự tạo nhãn mới)'); }
    const checked = cb.getAttribute('aria-checked') === 'true';
    if (checked !== on) press(cb);
    const apply = await until(() => [...document.querySelectorAll('[role="menuitem"]')].filter(vis).find(e => /^(áp dụng|apply)$/i.test(clean(e.textContent))), 2000);
    if (apply) press(apply);
    else document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', keyCode: 27, bubbles: true }));
  }
  // 1 thao tac tren 1 luong thu. Tra ve trang thai sau thao tac de DCB kiem lai.
  async function act(a) {
    const hex = a.id, what = a.do;
    await openThread(hex); // mo luong thu = Gmail danh dau da doc
    const before = chips();
    const t0 = toast(); // thong bao cu con tren man hinh: khong tinh
    let b = null;
    if (what === 'read') { /* da mo */ }
    else if (what === 'unread') b = byAct('2') || byLab(/^(đánh dấu là chưa đọc|mark as unread)$/i);
    else if (what === 'archive') { if (!before.some(x => /^(hộp thư đến|inbox)$/i.test(x))) return { done: 'skip', chips: before }; b = byAct('7') || byLab(/^(lưu trữ|archive)$/i); }
    else if (what === 'inbox') b = byAct('8') || byLab(/^(chuyển tới hộp thư đến|move to inbox)$/i);
    else if (what === 'trash') b = byAct('10') || byLab(/^(xóa|xoá|delete)$/i);
    else if (what === 'label' || what === 'unlabel') { await labelPick(String(a.label || ''), what === 'label'); }
    else throw new Error('thao tác lạ: ' + what);
    if (['unread', 'archive', 'inbox', 'trash'].includes(what)) {
      if (!b) throw new Error('không thấy nút Gmail cho thao tác ' + what);
      press(b);
    }
    await sleep(1200);
    const t1 = toast();
    const t = what === 'read' || t1 === t0 ? '' : t1;
    // kiem lai: mo lai luong thu, doc nhan
    let after = [];
    if (what !== 'trash' && what !== 'unread') { try { await openThread(hex); after = chips(); } catch (e) { } }
    setTimeout(() => { location.hash = '#inbox'; }, 50);
    return { done: what, toast: t, before, chips: after };
  }

  // ---- soan / tra loi / gui (dot C). Chi chay khi DCB da kiem: anh bam GUI tren HUD, hoac tin anh xac nhan dung ban nhap.
  const EDITOR = '[contenteditable="true"][aria-label="Nội dung thư"],[contenteditable="true"][aria-label="Message Body"]';
  function discard(root) {
    const d = [...(root || document).querySelectorAll('[role="button"]')].filter(vis).find(e => /^(bỏ (thư|bản) nháp|discard draft)/i.test(lab(e)));
    if (d) press(d);
  }
  function setText(el, v) {
    el.focus();
    const proto = Object.getPrototypeOf(el);
    const desc = Object.getOwnPropertyDescriptor(proto, 'value');
    if (desc && desc.set) desc.set.call(el, v); else el.value = v;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  async function addRecipients(root, field, list) {
    if (!list.length) return;
    let inp = [...root.querySelectorAll('input')].filter(vis).find(e => field.test(e.getAttribute('aria-label') || ''));
    if (!inp && /cc/i.test(String(field))) {
      // nut "Cc" chi hien khi vung nguoi nhan dang mo: bam vao o "Toi" truoc
      const to = [...root.querySelectorAll('input')].filter(vis).find(e => /^(tới người nhận|to recipients)$/i.test(e.getAttribute('aria-label') || ''));
      if (to) { to.focus(); press(to); await sleep(400); }
      const l = [...root.querySelectorAll('[role="link"],span')].filter(vis).find(e => /^cc$/i.test(clean(e.textContent)) || /thêm người nhận cc|add cc recipients/i.test(lab(e)));
      if (l) { press(l); await sleep(500); }
      inp = [...root.querySelectorAll('input')].filter(vis).find(e => field.test(e.getAttribute('aria-label') || ''));
    }
    if (!inp) throw new Error('không thấy ô người nhận');
    for (const a of list) {
      setText(inp, a);
      await sleep(300);
      // Enter = Gmail bien dia chi thanh "the" nguoi nhan
      inp.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', keyCode: 13, which: 13, bubbles: true }));
      await sleep(500);
    }
  }
  // the nguoi nhan (To / Cc) quanh cac o nguoi nhan; khong tinh o "Tu" va goi y
  function chipsOf(root) {
    const out = new Set();
    for (const inp of [...root.querySelectorAll('input')].filter(e => /người nhận|recipients/i.test(e.getAttribute('aria-label') || ''))) {
      let box = inp;
      for (let i = 0; i < 4 && box.parentElement; i++) box = box.parentElement;
      for (const c of box.querySelectorAll('div[data-hovercard-id]')) out.add((c.getAttribute('data-hovercard-id') || '').toLowerCase());
    }
    return [...out].filter(x => x.includes('@'));
  }
  async function compose(a) {
    let root, ed;
    if (a.reply) {
      await openThread(a.reply);
      // nut "Tra loi" cuoi luong thu (chu tren nut) hoac nut bieu tuong (chu goi y)
      const RE = /^(trả lời|reply)$/i;
      const rb = [...document.querySelectorAll('[role="button"],[role="link"]')].filter(vis).filter(e => RE.test(lab(e)) || RE.test(clean(e.textContent)) || RE.test((e.querySelector('[data-tooltip]') || { getAttribute: () => '' }).getAttribute('data-tooltip'))).pop();
      if (!rb) throw new Error('không thấy nút Trả lời');
      press(rb);
      ed = await until(() => [...document.querySelectorAll(EDITOR)].filter(vis).pop(), 8000);
      if (!ed) throw new Error('không mở được khung trả lời');
      root = ed.closest('.M9') || ed.closest('td') || document.body;
      for (let i = 0; i < 6 && root.parentElement && !root.querySelector('[role="button"]') ; i++) root = root.parentElement;
    } else {
      const cm = [...document.querySelectorAll('[gh="cm"]')].find(vis);
      if (!cm) throw new Error('không thấy nút Soạn thư');
      press(cm);
      const sb = await until(() => [...document.querySelectorAll('input[name="subjectbox"]')].filter(vis).pop(), 8000);
      if (!sb) throw new Error('không mở được cửa sổ soạn thư');
      root = sb.closest('[role="dialog"]') || sb.closest('table') || document.body;
      ed = [...root.querySelectorAll(EDITOR)].find(vis);
      if (!ed) throw new Error('không thấy ô nội dung thư');
      await addRecipients(root, /^(tới người nhận|to recipients|tới|to)$/i, a.to || []);
      await addRecipients(root, /(cc)/i, a.cc || []);
      setText(sb, a.subject || '');
    }
    // noi dung: chen o dau (giu chu ky / trich dan cua Gmail phia sau)
    ed.focus();
    const sel = window.getSelection(); const rg = document.createRange(); rg.setStart(ed, 0); rg.collapse(true); sel.removeAllRanges(); sel.addRange(rg);
    let okIns = false;
    try { okIns = document.execCommand('insertText', false, a.body || ''); } catch (e) { }
    if (!okIns) { const d = document.createElement('div'); d.innerText = a.body || ''; ed.insertBefore(d, ed.firstChild); ed.dispatchEvent(new Event('input', { bubbles: true })); }
    await sleep(600);
    // kiem lai truoc khi gui
    const got = { to: chipsOf(root), subject: a.reply ? '' : (([...root.querySelectorAll('input[name="subjectbox"]')].find(vis) || {}).value || ''), body: (ed.innerText || '').replace(/\s+/g, ' ').trim() };
    // thu moi: dung To+Cc da soan; tra loi: dung nguoi nhan anh da thay trong ban xem truoc (expect)
    const checkTo = !a.reply || (a.expect && a.expect.length);
    const want = (a.reply ? (a.expect || []) : (a.to || []).concat(a.cc || [])).map(x => x.toLowerCase());
    const miss = checkTo ? want.filter(x => !got.to.includes(x)) : [];
    const extra = checkTo ? got.to.filter(x => !want.includes(x)) : [];
    const bodyOk = got.body.startsWith((a.body || '').replace(/\s+/g, ' ').trim().slice(0, 200));
    const subjOk = a.reply || got.subject === (a.subject || '');
    if (miss.length || extra.length || !bodyOk || !subjOk) {
      discard(root);
      throw new Error('Gmail chưa nhận đúng thư (' + [miss.length ? 'thiếu người nhận ' + miss.join(', ') : '', extra.length ? 'thừa người nhận ' + extra.join(', ') : '', bodyOk ? '' : 'nội dung lệch', subjOk ? '' : 'tiêu đề lệch'].filter(x => x).join('; ') + ') — đã bỏ, KHÔNG gửi');
    }
    if (a.dry) { discard(root); await sleep(500); setTimeout(() => { location.hash = '#inbox'; }, 50); return { dry: true, to: got.to, subject: got.subject.length, body: got.body.length }; }
    const send = [...root.querySelectorAll('[role="button"]')].filter(vis).find(e => /^(gửi|send)\b/i.test(lab(e)));
    if (!send) { discard(root); throw new Error('không thấy nút Gửi — đã bỏ, KHÔNG gửi'); }
    const t0 = toast();
    press(send);
    const t = await until(() => { const x = toast(); return x !== t0 && /đã gửi|message sent|sent/i.test(x) ? x : ''; }, 15000);
    setTimeout(() => { location.hash = '#inbox'; }, 50);
    if (!t) throw new Error('đã bấm Gửi nhưng chưa thấy Gmail báo "Đã gửi" (kiểm tra mục Đã gửi trước khi gửi lại)');
    return { sent: true, to: got.to, toast: t.slice(0, 120) };
  }

  return async function (id, op, arg) {
    if (location.host !== 'mail.google.com') { send({ k: 'res', id, ok: false, err: 'khung Gmail chưa ở trang Gmail' }); return; }
    try {
      let data;
      if (op === 'poll') data = { full: await fullcount(), rows: await list('').catch(() => []) };
      else if (op === 'list') data = await list(arg || '');
      else if (op === 'read') data = await read(JSON.parse(arg || '{}'));
      else if (op === 'act') data = await act(JSON.parse(arg || '{}'));
      else if (op === 'compose') data = await compose(JSON.parse(arg || '{}'));
      else throw new Error('lệnh lạ: ' + op);
      send({ k: 'res', id, ok: true, data });
    } catch (e) {
      send({ k: 'res', id, ok: false, err: String(e && e.message || e).slice(0, 300) });
    }
  };
})();
