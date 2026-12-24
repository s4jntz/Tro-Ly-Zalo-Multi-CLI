// Khung Facebook an cua DCB. CHI dem / nhan biet trang thai trang; khong doc noi dung tin nhan,
// khong nhap / doc gia tri o PIN (chi biet o PIN co dang hien hay khong).
// Che do ban (t053): chi doc CAU TRUC danh sach (chua doc / nhom / tin cuoi cua anh / vua toi) va ten nguoi trong
// o soan tin; KHONG doc noi dung tin cua nguoi khac. Chu duy nhat bot dua vao la mau tra loi anh da duyet.
var __fbm = (function () {
  const send = o => window.ipc.postMessage(JSON.stringify(o));
  const vis = e => {
    if (!e) return false;
    const r = e.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = getComputedStyle(e);
    return s.visibility !== 'hidden' && s.display !== 'none';
  };
  const norm = s => String(s || '').normalize('NFC');
  function status() {
    const path = location.pathname;
    const inputs = [...document.querySelectorAll('input')].filter(vis);
    // o PIN: o ma ngan / one-time-code / nhan "PIN" (chi xem thuoc tinh, khong doc gia tri)
    const pinInput = inputs.some(i => {
      const l = norm((i.getAttribute('aria-label') || '') + ' ' + (i.getAttribute('placeholder') || ''));
      return i.autocomplete === 'one-time-code' || /\bPIN\b|mã pin/i.test(l) || (i.maxLength > 0 && i.maxLength <= 6 && /^(tel|number|password|text)$/.test(i.type) && /messages/.test(path));
    });
    const pinDialog = [...document.querySelectorAll('[role="dialog"]')].filter(vis).some(d => /\bPIN\b|mã PIN|khôi phục tin nhắn|restore (your )?(chat|message)/i.test(norm(d.textContent).slice(0, 2000)));
    const links = [...document.querySelectorAll('a[href*="/messages/t/"],a[href*="/messages/e2ee/t/"]')].filter(vis);
    const convs = new Set(links.map(a => a.getAttribute('href'))).size;
    const body = norm((document.body && document.body.innerText) || '').slice(0, 3000);
    const checkpoint = /\/checkpoint\b/.test(location.href) || /tài khoản của bạn đã bị (khóa|khoá|tạm khóa|vô hiệu hóa)|your account (has been|is) (locked|suspended|disabled)|we suspended your account/i.test(body);
    return { path, pin: pinInput || pinDialog, convs, checkpoint };
  }
  // ---- che do ban: tra loi thay tren Messenger
  const leafs = r => [...r.querySelectorAll('span')].filter(s => vis(s) && s.textContent.trim() && !s.querySelector('span'));
  const YOU = /^(Bạn|You)(\s*:|\s+(đã|vừa)\s)/;
  function rowInfo(r) {
    const a = r.querySelector('a[href*="/messages/t/"],a[href*="/messages/e2ee/t/"]');
    if (!a) return null;
    const labs = [...r.querySelectorAll('[aria-label]')].map(e => norm(e.getAttribute('aria-label')));
    const sp = leafs(r);
    const texts = sp.map(s => norm(s.textContent).trim());
    return {
      key: a.getAttribute('href'),
      unread: sp.some(s => +getComputedStyle(s).fontWeight >= 600),
      group: labs.some(l => /^(Nhóm chat|Group chat)\b/i.test(l)),
      you: texts.some(t => YOU.test(t)),
      recent: labs.some(l => /giây|vừa xong|just now|second/i.test(l)) || texts.some(t => /^(vừa xong|just now)$/i.test(t) || (/^\d+\s*(phút|m)$/i.test(t) && parseInt(t, 10) <= 5)),
    };
  }
  function scan() {
    const st = status();
    const rows = [...document.querySelectorAll('[role="grid"] [role="row"]')].filter(vis).map(rowInfo).filter(x => x);
    return Object.assign(st, { rows: rows.slice(0, 40) });
  }
  // "Lúc 10:20 26 Tháng 11, 2026, Long: ..." -> "Long"; khong tra ve noi dung
  function senderOf(label) {
    const m = label.match(/^(?:Lúc|At) .*?\d{1,2}:\d{2}(?: [^,]*?)?(?:, \d{4})?, (.+?): /);
    return m ? m[1] : null;
  }
  const flat = t => norm(t).replace(/\s+/g, ' ').trim();
  function chat(key) {
    const nk = x => String(x || '').replace(/\/+$/, '');
    if (nk(location.pathname) !== nk(key)) throw new Error('chưa mở đúng cuộc trò chuyện');
    const main = document.querySelector('[role="main"]');
    if (!main) throw new Error('chưa thấy khung chat');
    const log = main.querySelector('[role="log"]');
    const logLab = norm(log ? log.getAttribute('aria-label') : '');
    const titled = [...main.querySelectorAll('[aria-label]')].some(e => /^(Cuộc trò chuyện có tiêu đề|Conversation titled)/i.test(norm(e.getAttribute('aria-label'))));
    const one = /trong cuộc trò chuyện với |conversation with /i.test(logLab) && !titled;
    const eds = [...main.querySelectorAll('[contenteditable="true"][role="textbox"]')].filter(vis);
    const ed = eds.length === 1 ? eds[0] : null;
    const name = ((ed ? norm(ed.getAttribute('aria-label') || '') : '').match(/^(?:Viết cho|Write to) (.+)$/) || [])[1] || '';
    const labs = [...main.querySelectorAll('[aria-label]')].map(e => norm(e.getAttribute('aria-label'))).filter(x => /^(Lúc|At) /.test(x));
    const senders = labs.map(senderOf).filter(x => x);
    return { ed, one, name, last: senders.length ? senders[senders.length - 1] : null, labs, text: ed ? flat(ed.innerText) : '' };
  }
  function openKey(key) {
    const a = [...document.querySelectorAll('a[href]')].filter(vis).find(x => x.getAttribute('href') === key);
    if (!a) throw new Error('không thấy cuộc trò chuyện trong danh sách');
    a.click();
    return { ok: true };
  }
  function prep(key) {
    const c = chat(key);
    if (!c.one) throw new Error('NHOM: không phải chat 1-1');
    if (!c.ed || !c.name) throw new Error('chưa thấy ô soạn tin');
    if (!c.last) throw new Error('chưa đọc được người gửi tin cuối');
    if (/^(Bạn|You)$/.test(c.last)) throw new Error('ANH_DA_TRA_LOI');
    if (c.text) throw new Error('CO_NHAP: ô soạn tin đang có chữ');
    c.ed.focus();
    const sel = getSelection();
    sel.selectAllChildren(c.ed);
    sel.collapseToEnd();
    return { name: c.name.slice(0, 80), focused: document.activeElement === c.ed || c.ed.contains(document.activeElement) };
  }
  function check(a) {
    const c = chat(a.key);
    return { match: c.text === flat(a.tpl), empty: !c.text, focused: !!c.ed && (document.activeElement === c.ed || c.ed.contains(document.activeElement)) };
  }
  function sent(a) {
    const c = chat(a.key);
    const head = flat(a.tpl).slice(0, 40);
    const last = c.labs.length ? c.labs[c.labs.length - 1] : '';
    return { sent: /^(Bạn|You)$/.test(c.last || '') && flat(last).includes(head), empty: !c.text };
  }
  function selectAll(key) {
    const c = chat(key);
    if (!c.ed) throw new Error('chưa thấy ô soạn tin');
    c.ed.focus();
    getSelection().selectAllChildren(c.ed);
    return { ok: true };
  }

  return async function (id, op, arg) {
    try {
      let data;
      const A = () => JSON.parse(arg || '{}');
      if (op === 'status') data = status();
      else if (op === 'scan') data = scan();
      else if (op === 'open') data = openKey(A().key);
      else if (op === 'prep') data = prep(A().key);
      else if (op === 'check') data = check(A());
      else if (op === 'sent') data = sent(A());
      else if (op === 'selectall') data = selectAll(A().key);
      else throw new Error('lệnh lạ: ' + op);
      send({ k: 'res', id, ok: true, data });
    } catch (e) {
      send({ k: 'res', id, ok: false, err: String((e && e.message) || e) });
    }
  };
})();
