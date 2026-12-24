// Khung Google AN cua DCB (viec Google tren web qua phien da dang nhap, anh 15/12/2026).
// Chi doc chu / tim / bam / dien tren trang *.google.com dang mo. Khong doc cookie/token; ket qua chi gui ve Rust cua DCB.
// Tu choi: trang dang nhap / tai khoan / thanh toan; o mat khau / the; nut mua / thanh toan.
var __gweb = (function () {
  const BLOCKED = /^(accounts|myaccount|passwords|pay|payments|wallet|admin|takeout|security|families|one|play|store|ads)\.google\.com$/;
  const PAYWORD = /(thanh toán|mua ngay|mua gói|nâng cấp gói|đăng ký gói|buy|purchase|checkout|subscribe|upgrade plan|payment)/i;
  const send = o => window.ipc.postMessage(JSON.stringify(o));
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const norm = s => String(s || '').normalize('NFC').replace(/\s+/g, ' ').trim();
  const vis = e => {
    if (!e || !e.getBoundingClientRect) return false;
    const r = e.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = getComputedStyle(e);
    return s.visibility !== 'hidden' && s.display !== 'none';
  };
  const blocked = () => BLOCKED.test(location.host) || !/(^|\.)google\.com$/.test(location.host) || /ServiceLogin|\/signin/.test(location.href);
  const label = e => norm(e.getAttribute('aria-label') || e.getAttribute('data-tooltip') || e.getAttribute('title') || '');
  const txt = e => norm(e.innerText || e.value || '');
  const secret = e => {
    const t = (e.getAttribute('type') || '').toLowerCase();
    const ac = (e.getAttribute('autocomplete') || '').toLowerCase();
    return t === 'password' || /^cc-|password/.test(ac);
  };
  function pick(a) {
    let els = [...document.querySelectorAll(a.sel || '*')].filter(vis);
    // khop dung nhan nut (aria-label), khong phan biet hoa thuong
    if (a.aria) {
      const want = norm(a.aria).toLowerCase();
      els = els.filter(e => label(e).toLowerCase() === want);
    }
    if (a.text) {
      const want = norm(a.text).toLowerCase();
      els = els.filter(e => (txt(e) + ' ' + label(e)).toLowerCase().includes(want));
      // uu tien phan tu nho nhat chua chu (khong lay ca trang)
      els = els.filter(e => !els.some(o => o !== e && e.contains(o)));
    }
    return els;
  }
  function one(a) {
    const els = pick(a);
    if (!els.length) throw new Error('KHONG_THAY: ' + (a.sel || '') + (a.text ? ' "' + a.text + '"' : ''));
    const i = a.nth || 0;
    if (i >= els.length) throw new Error('chỉ có ' + els.length + ' phần tử khớp');
    if (els.length > 1 && a.nth === undefined && a.unique) throw new Error('NHIEU: ' + els.length + ' phần tử khớp, dùng --nth');
    return els[i];
  }
  function state() {
    return { url: location.href, host: location.host, title: document.title, ready: document.readyState === 'complete', blocked: blocked() };
  }
  function guard() {
    if (blocked()) throw new Error('trang đăng nhập / tài khoản / thanh toán hoặc không phải Google (' + location.host + '): DCB không thao tác');
  }
  async function op(o, a) {
    switch (o) {
      case 'state': return state();
      case 'text': {
        guard();
        const root = a.sel ? one(a) : document.body;
        const max = Math.min(a.max || 15000, 60000);
        return Object.assign(state(), { text: String(root.innerText || '').slice(0, max) });
      }
      case 'find': {
        guard();
        return Object.assign(state(), {
          items: pick(a).slice(0, a.max || 40).map((e, i) => ({
            i, tag: e.tagName.toLowerCase(), role: e.getAttribute('role') || '', aria: label(e),
            type: e.getAttribute('type') || '', name: e.getAttribute('name') || '',
            text: secret(e) ? '(ô mật khẩu)' : txt(e).slice(0, 160),
            href: (e.getAttribute('href') || '').slice(0, 200),
            attrs: Object.fromEntries((a.attrs || []).map(k => [k, (e.getAttribute(k) || '').slice(0, 200)])),
          })),
        });
      }
      case 'click': {
        guard();
        const e = one(a);
        if (PAYWORD.test(txt(e) + ' ' + label(e))) throw new Error('nút mua / thanh toán: DCB không bấm, anh tự làm');
        e.scrollIntoView({ block: 'center' });
        e.click();
        await sleep(a.wait || 900);
        return Object.assign(state(), { clicked: (label(e) || txt(e)).slice(0, 80) });
      }
      case 'fill':
      case 'clear': {
        guard();
        const e = one(a);
        if (secret(e)) throw new Error('ô mật khẩu / thẻ: DCB không bao giờ điền');
        const v = o === 'clear' ? '' : String(a.value ?? '');
        e.focus();
        if (e.isContentEditable) {
          e.textContent = v;
        } else {
          const proto = e.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
          const setter = Object.getOwnPropertyDescriptor(proto, 'value').set;
          setter.call(e, v);
        }
        e.dispatchEvent(new Event('input', { bubbles: true }));
        e.dispatchEvent(new Event('change', { bubbles: true }));
        await sleep(300);
        return Object.assign(state(), { value_len: v.length });
      }
      case 'key': {
        guard();
        const k = String(a.key || '');
        if (!/^(Enter|Escape|Tab|Backspace|Delete|ArrowUp|ArrowDown)$/.test(k)) throw new Error('phím không được phép');
        const t = document.activeElement || document.body;
        for (const type of ['keydown', 'keyup']) t.dispatchEvent(new KeyboardEvent(type, { key: k, code: k, bubbles: true }));
        await sleep(400);
        return state();
      }
      default: throw new Error('lệnh lạ: ' + o);
    }
  }
  return async function (id, o, a) {
    try {
      send({ k: 'res', id, ok: true, data: await op(o, JSON.parse(a || '{}')) });
    } catch (e) {
      send({ k: 'res', id, ok: false, err: String((e && e.message) || e) });
    }
  };
})();
