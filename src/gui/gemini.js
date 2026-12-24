// Khung Gemini AN cua DCB (t061 chinh anh). Chi thao tac giao dien Gemini cua tai khoan Google trong DCB:
// bat tro chuyen tam thoi (khong vao lich su Gemini cua anh), danh dau o chon anh (Rust gan file bang DevTools),
// go prompt (Rust go bang DevTools), bam Gui, doc trang thai cau tra loi, bam tai anh kich thuoc day du.
// Khong doc cookie/token; noi dung trang khong gui di dau ngoai Rust cua DCB.
// SEL/LBL: MOI bo chon giao dien Gemini nam o day — Gemini doi giao dien thi chi sua cho nay roi chay `agentbot.exe gemini-image --selftest`.
var __gem = (function () {
  const SEL = {
    editor: 'rich-textarea [contenteditable="true"], .ql-editor[contenteditable="true"], div[contenteditable="true"][role="textbox"]',
    signIn: 'a[href*="accounts.google.com/ServiceLogin"], a[href*="accounts.google.com/v3/signin"], a[href*="accounts.google.com/signin"]',
    imageInput: 'input[type="file"][accept^="image"]',
    attachment: 'gem-media-attachment img',
    response: 'model-response',
    resultImg: 'generated-image img, single-image img, img.image.loaded',
    busy: 'thinking-dots-animation, luma-veil-loader, .loading-animation',
    buttons: 'button,[role="button"],[role="menuitem"],[role="menuitemcheckbox"]',
  };
  // nhan nut theo aria-label (tieng Viet + tieng Anh)
  const LBL = {
    tempOn: /^(Bật cuộc trò chuyện tạm thời|Turn on temporary chat|Temporary chat)$/i,
    tempOff: /^(Tắt cuộc trò chuyện tạm thời|Turn off temporary chat)$/i,
    send: /^(Gửi tin nhắn|Send message)$/i,
    stop: /^(Dừng câu trả lời|Dừng|Stop response|Stop)$/i,
    removeAtt: /^(Xoá tệp đính kèm|Xóa tệp đính kèm|Remove attachment|Remove file)$/i,
    download: /(Tải hình ảnh có kích thước đầy đủ|Download full size|Download full-size)/i,
    agree: /^(Đồng ý|Tôi đồng ý|Agree|I agree)$/i,
    cancel: /^(Huỷ|Hủy|Cancel)$/i,
  };
  const send = o => window.ipc.postMessage(JSON.stringify(o));
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const norm = s => String(s || '').normalize('NFC');
  const vis = e => {
    if (!e) return false;
    const r = e.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = getComputedStyle(e);
    return s.visibility !== 'hidden' && s.display !== 'none';
  };
  const label = b => norm(b.getAttribute('aria-label') || b.getAttribute('mattooltip') || '').replace(/\s+/g, ' ').trim();
  const btn = (re, root) => [...(root || document).querySelectorAll(SEL.buttons)].filter(vis).find(b => re.test(label(b)));
  const anyBtn = (re, root) => [...(root || document).querySelectorAll(SEL.buttons)].find(b => re.test(label(b)));
  const editor = () => [...document.querySelectorAll(SEL.editor)].filter(vis)[0];
  const responses = () => [...document.querySelectorAll(SEL.response)];
  const last = () => { const rs = responses(); return rs[rs.length - 1]; };
  // hop thoai nhac quyen noi dung khi tai video/am thanh len
  function noticeDlg() {
    return [...document.querySelectorAll('mat-dialog-container, [role="dialog"], [role="alertdialog"]')].filter(vis)
      .find(d => /quyền đối với mọi nội dung|Lời nhắc về việc|rights to (all|any) (the )?content|reminder/i.test(norm(d.innerText)));
  }
  function imgsOf(r) {
    if (!r) return [];
    return [...r.querySelectorAll(SEL.resultImg)].filter(i => i.complete && i.naturalWidth >= 256 && /^(blob:|https:|data:image)/.test(i.src || ''));
  }
  function status() {
    const ed = editor();
    return {
      host: location.host,
      path: location.pathname,
      ready: document.readyState === 'complete' && !!ed,
      signIn: location.host !== 'gemini.google.com' || [...document.querySelectorAll(SEL.signIn)].filter(vis).length > 0,
      temp: !!btn(LBL.tempOff),
      canTemp: !!btn(LBL.tempOn),
      n: responses().length,
      att: document.querySelectorAll(SEL.attachment).length,
    };
  }
  function state() {
    const r = last();
    const imgs = imgsOf(r).map(i => ({ w: i.naturalWidth, h: i.naturalHeight }));
    const working = !!btn(LBL.stop) || (r ? r.querySelectorAll(SEL.busy).length > 0 : false);
    const text = r ? norm(r.innerText).replace(/\s+/g, ' ').trim().slice(0, 600) : '';
    return { n: responses().length, working, imgs, text, dl: r ? !!anyBtn(LBL.download, r) : false, path: location.pathname };
  }
  async function op(o, a) {
    switch (o) {
      case 'status': return status();
      case 'state': return state();
      case 'temp': {
        // bat tro chuyen tam thoi (neu trang co nut). Khong co nut thi van chay binh thuong.
        if (btn(LBL.tempOff)) return { temp: true };
        const b = btn(LBL.tempOn);
        if (!b) return { temp: false };
        b.click();
        await sleep(1500);
        return { temp: !!btn(LBL.tempOff) };
      }
      case 'clear': {
        for (let k = 0; k < 12; k++) {
          const b = btn(LBL.removeAtt);
          if (!b) break;
          b.click();
          await sleep(300);
        }
        const ed = editor();
        if (ed && norm(ed.innerText).trim()) {
          ed.focus();
          document.execCommand('selectAll');
          document.execCommand('delete');
        }
        return { att: document.querySelectorAll(SEL.attachment).length, text: ed ? norm(ed.innerText).trim().length : -1 };
      }
      case 'cleartext': {
        const ed = editor();
        if (ed && norm(ed.innerText).trim()) {
          ed.focus();
          document.execCommand('selectAll');
          document.execCommand('delete');
        }
        return { text: ed ? norm(ed.innerText).trim().length : -1 };
      }
      case 'markfile': {
        document.querySelectorAll('input[data-dcb-file]').forEach(i => i.removeAttribute('data-dcb-file'));
        const i = document.querySelector(SEL.imageInput);
        if (!i) throw new Error('KHONG_O_ANH');
        i.setAttribute('data-dcb-file', '1');
        return { ok: true };
      }
      case 'att': {
        const b = btn(LBL.send);
        // dang tai len: anh dinh kem con vong quay
        const up = [...document.querySelectorAll('gem-media-attachment')].some(x => x.querySelector('mat-progress-spinner,[role="progressbar"]'));
        return { att: document.querySelectorAll(SEL.attachment).length, uploading: up, sendOk: !!b && !b.disabled && b.getAttribute('aria-disabled') !== 'true' };
      }
      case 'focus': {
        const ed = editor();
        if (!ed) throw new Error('KHONG_O_NHAP');
        ed.focus();
        const s = getSelection();
        s.selectAllChildren(ed);
        s.collapseToEnd();
        return { focused: document.activeElement === ed || ed.contains(document.activeElement) };
      }
      case 'edtext': {
        const ed = editor();
        return { text: ed ? norm(ed.innerText).trim() : null };
      }
      case 'send': {
        const b = btn(LBL.send);
        if (!b) throw new Error('KHONG_NUT_GUI');
        if (b.disabled || b.getAttribute('aria-disabled') === 'true') throw new Error('NUT_GUI_KHOA');
        b.click();
        return { ok: true };
      }
      case 'download': {
        // bam tai anh cuoi trong cau tra loi cuoi (kich thuoc day du)
        const r = last();
        const imgs = imgsOf(r);
        if (!imgs.length) throw new Error('KHONG_ANH');
        const host = imgs[imgs.length - 1].closest('generated-image, single-image') || r;
        host.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
        await sleep(300);
        const b = anyBtn(LBL.download, host) || anyBtn(LBL.download, r);
        if (!b) throw new Error('KHONG_NUT_TAI');
        b.click();
        return { ok: true };
      }
      case 'blob': {
        // du phong: lay thang anh dang hien -> base64
        const imgs = imgsOf(last());
        if (!imgs.length) throw new Error('KHONG_ANH');
        const i = imgs[imgs.length - 1];
        try {
          const bl = await (await fetch(i.src)).blob();
          const b64 = await new Promise((ok, no) => { const fr = new FileReader(); fr.onload = () => ok(String(fr.result).split(',')[1] || ''); fr.onerror = no; fr.readAsDataURL(bl); });
          return { type: bl.type, w: i.naturalWidth, h: i.naturalHeight, b64, how: 'fetch' };
        } catch (e) {
          // link blob da thu hoi: ve lai anh dang hien (du kich thuoc goc) ra PNG
          const c = document.createElement('canvas');
          c.width = i.naturalWidth; c.height = i.naturalHeight;
          c.getContext('2d').drawImage(i, 0, 0);
          return { type: 'image/png', w: c.width, h: c.height, b64: c.toDataURL('image/png').split(',')[1] || '', how: 'canvas' };
        }
      }
      case 'markvid': {
        // o tai len nhan video (Gemini web: accept="image/*,video/*")
        document.querySelectorAll('input[data-dcb-file]').forEach(i => i.removeAttribute('data-dcb-file'));
        const i = [...document.querySelectorAll('input[type="file"]')].find(x => /video/.test(x.getAttribute('accept') || ''));
        if (!i) throw new Error('KHONG_O_VIDEO');
        i.setAttribute('data-dcb-file', '1');
        return { ok: true };
      }
      case 'notice': {
        // hop "Loi nhac..." (xac nhan quyen noi dung tai len) — chi doc, khong bam
        const d = noticeDlg();
        return d ? { present: true, text: norm(d.innerText).replace(/\s+/g, ' ').trim().slice(0, 400) } : { present: false };
      }
      case 'notice-cancel':
      case 'notice-ok': {
        const d = noticeDlg();
        if (!d) return { present: false };
        const re = o === 'notice-ok' ? LBL.agree : LBL.cancel;
        const b = [...d.querySelectorAll(SEL.buttons)].filter(vis).find(x => re.test(label(x) || norm(x.innerText).trim()));
        if (!b) throw new Error('KHONG_NUT_HOP_NHAC');
        b.click();
        await sleep(1200);
        return { present: !!noticeDlg(), clicked: norm(b.innerText).trim() };
      }
      case 'lasttext': {
        const r = last();
        return { n: responses().length, text: r ? norm(r.innerText).slice(0, 60000) : '' };
      }
      default: throw new Error('lệnh lạ: ' + o);
    }
  }
  return async function (id, o, a) {
    try {
      send({ k: 'res', id, ok: true, data: await op(o, a) });
    } catch (e) {
      send({ k: 'res', id, ok: false, err: String((e && e.message) || e) });
    }
  };
})();
