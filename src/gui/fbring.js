// Khung Facebook cua DCB: bao cuoc goi Messenger dang do chuong cho HUD (anh 16/12/2026).
// CHI nhan biet hop "cuoc goi den" (ten nguoi goi + thoai/video) va bam nut khi ANH bam NHAN / TU CHOI tren HUD.
// KHONG tu nhan, khong tu goi di, khong doc tin nhan. Mic / loa uu tien thiet bi anh chon trong DCB.
(function () {
  if (window.__dcbRing) return;
  window.__dcbRing = 1;
  if (!/(^|\.)(facebook|messenger)\.com$/i.test(location.hostname)) return;
  const MIC = String(window.__DCB_MIC || '').toLowerCase();
  const SPK = String(window.__DCB_SPK || '').toLowerCase();
  const send = o => { try { window.ipc.postMessage(JSON.stringify(o)); } catch (e) {} };
  const vis = e => {
    if (!e) return false;
    const r = e.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = getComputedStyle(e);
    return s.visibility !== 'hidden' && s.display !== 'none';
  };
  const norm = s => String(s || '').normalize('NFC').trim();
  const ACC = /^(chấp nhận|trả lời|nghe máy|accept|answer|join call|tham gia)\b/i;
  const DEC = /^(từ chối|bỏ qua|decline|ignore|reject)\b/i;
  const CALLING = /đang gọi|gọi cho bạn|cuộc gọi (đến|video|thoại)|is calling|calling you|incoming (video |audio )?call|wants to (video )?call/i;
  function find() {
    let acc = null, dec = null;
    for (const b of document.querySelectorAll('[role="button"],button')) {
      if (!vis(b)) continue;
      const l = norm(b.getAttribute('aria-label') || b.textContent).slice(0, 40);
      if (!acc && ACC.test(l)) acc = b;
      else if (!dec && DEC.test(l)) dec = b;
      if (acc && dec) break;
    }
    if (!acc || !dec) return null;
    let box = acc;
    while (box && !box.contains(dec)) box = box.parentElement;
    if (!box || box === document.body) return null;
    const t = norm(box.innerText).slice(0, 400);
    if (!CALLING.test(t)) return null;
    // ten nguoi goi: chu tren hop, ngoai cac nut
    const leaf = [...box.querySelectorAll('span,h1,h2,h3,h4,strong,div')].filter(e => !e.closest('[role="button"],button') && !e.querySelector('span,h1,h2,h3,h4,strong,div') && vis(e));
    const lines = leaf.map(e => norm(e.textContent)).filter(x => x && !ACC.test(x) && !DEC.test(x) && !CALLING.test(x) && x.length <= 60);
    return { acc, dec, who: lines[0] || '', video: /video/i.test(t) };
  }
  // ghi log khi anh bam nut goi thoai / video (anh 17/12: bam goi khong duoc) va khi trang mo cua so (chi ten mien + duong dan)
  const DIAL = /(gọi thoại|gọi video|cuộc gọi thoại|cuộc gọi video|voice call|video call|audio call)/i;
  document.addEventListener('click', ev => {
    try {
      const b = ev.target && ev.target.closest && ev.target.closest('[role="button"],button,a');
      const l = b ? norm(b.getAttribute('aria-label') || '') : '';
      if (l && DIAL.test(l) && !ACC.test(l) && !DEC.test(l)) send({ k: 'dial', video: /video/i.test(l) });
    } catch (e) {}
  }, true);
  const wopen = window.open;
  window.open = function (u) {
    try {
      let p = 'trang trống';
      const s = String(u || '');
      if (s && s !== 'about:blank') { const x = new URL(s, location.href); p = x.host + x.pathname; }
      send({ k: 'open', u: p.slice(0, 100) });
    } catch (e) {}
    return wopen.apply(this, arguments);
  };
  window.__dcbCall = function (a) {
    const r = find();
    if (!r) return send({ k: 'call', ok: false });
    (a === 'accept' ? r.acc : r.dec).click();
    send({ k: 'call', ok: true, a });
  };
  // mic: lay dung micro anh chon (vd Focusrite) neu trang xin micro mac dinh
  if (MIC && navigator.mediaDevices && navigator.mediaDevices.getUserMedia) {
    const orig = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getUserMedia = async function (c) {
      const s = await orig(c);
      try {
        const tr = s.getAudioTracks()[0];
        if (c && c.audio && tr) {
          const d = (await navigator.mediaDevices.enumerateDevices()).find(x => x.kind === 'audioinput' && x.label.toLowerCase().includes(MIC));
          if (d && tr.getSettings().deviceId !== d.deviceId) {
            const a = Object.assign({}, typeof c.audio === 'object' ? c.audio : {}, { deviceId: { exact: d.deviceId } });
            const s2 = await orig({ audio: a });
            const t2 = s2.getAudioTracks()[0];
            if (t2) { s.removeTrack(tr); tr.stop(); s.addTrack(t2); }
          }
        }
      } catch (e) {}
      return s;
    };
  }
  let spkId = null, spkAt = 0;
  async function speaker() {
    if (!SPK || !navigator.mediaDevices) return;
    const now = Date.now();
    if (spkId === null && now - spkAt > 10000) {
      spkAt = now;
      try {
        const d = (await navigator.mediaDevices.enumerateDevices()).find(x => x.kind === 'audiooutput' && x.label.toLowerCase().includes(SPK));
        if (d) spkId = d.deviceId;
      } catch (e) {}
    }
    if (!spkId) return;
    for (const el of document.querySelectorAll('audio,video')) {
      if (el.setSinkId && el.sinkId !== spkId) el.setSinkId(spkId).catch(() => {});
    }
  }
  let last = '', lastAt = 0;
  setInterval(() => {
    const r = find();
    const key = r ? r.who + '|' + r.video : '';
    const now = Date.now();
    if (key !== last || (r && now - lastAt > 5000)) {
      last = key;
      lastAt = now;
      send(r ? { k: 'ring', on: true, who: r.who, video: r.video } : { k: 'ring', on: false });
    }
    speaker();
  }, 1000);
})();
