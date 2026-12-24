// Giao dien HUD cho khung Facebook / Messenger trong DCB (anh 16/12/2026: chon phuong an 2,
/ "Nen va vien di theo tong cua giao dien nhay rgb").
// - Chi doi MAU (bam bien mau chung cua Facebook: --surface-background, --primary-text, ...) + an thanh tren cung
//   (div[role=banner]); khong bam class ten ngau nhien, khong doc noi dung, khong dung cookie / tai khoan / tin nhan.
// - Mau nen / vien lay tu mau HUD dang chay: HUD goi window.__dcbSkin(r,g,b) moi lan mau doi (vong RGB, do khi dang lam...).
(function () {
  if (window.__dcbSkinInit) return;
  window.__dcbSkinInit = 1;
  var host = location.hostname || '';
  if (!/(^|\.)(facebook|messenger)\.com$/.test(host)) return;

  // moi bien cua Facebook tro ve bien --dcb-* (dat tren <html>); "*" de thang ca cac cay con tu khai bao lai bien
  // (chu de cuoc tro chuyen, che do sang / toi trong tung khoi)
  var map = {
    'surface-background': 'bg', 'card-background': 'bg', 'card-background-flat': 'bg', 'messenger-card-background': 'bg',
    'nav-bar-background': 'bg', 'mwp-header-background-color': 'bg', 'mwp-message-row-background': 'bg',
    'ui-background': 'bg', 'background-deemphasized': 'wash', 'web-wash': 'wash', 'wash': 'wash',
    'popover-background': 'pop', 'popover-card-background': 'pop', 'tooltip-background': 'pop', 'toast-background': 'pop',
    'comment-background': 'raised', 'fds-comment-background': 'raised', 'secondary-button-background': 'raised',
    'secondary-button-background-floating': 'raised', 'input-background': 'field', 'search-input-background': 'field',
    'text-input-bar-background': 'field', 'attachment-footer-background': 'raised', 'comment-footer-background': 'raised',
    'messenger-reply-background': 'raised', 'chat-replied-message-background-color': 'raised',
    'chat-incoming-message-bubble-background-color': 'raised', 'bubbleContentUserBackgroundColor': 'out',
    'chat-outgoing-message-bubble-background-color': 'out', 'primary-deemphasized-button-background': 'raised',
    'hover-overlay': 'hover', 'press-overlay': 'press', 'nav-list-selected': 'press',
    'divider': 'line', 'media-inner-border': 'line2', 'media-outer-border': 'line2', 'card-border-color': 'line',
    'input-border-color': 'line', 'popover-border-color': 'line', 'secondary-button-stroke': 'line', 'list-border-color': 'line',
    'primary-text': 'text', 'fds-primary-text': 'text', 'section-header-text': 'text', 'bubbleContentUserColor': 'text',
    'secondary-text': 'mute', 'placeholder-text': 'dim', 'disabled-text': 'dim',
    'primary-icon': 'text', 'fds-primary-icon': 'text', 'secondary-icon': 'mute', 'placeholder-icon': 'dim', 'disabled-icon': 'dim',
    'accent': 'acc', 'blue-link': 'acc', 'primary-web-focus-indicator': 'acc', 'focus-ring-blue': 'acc',
    'primary-button-background': 'btn', 'messenger-blue': 'acc', 'nav-list-selected-accent': 'acc',
    'primary-deemphasized-button-text': 'acc', 'header-height': 'zero',
    // thanh cuon (anh 16/12 "phan scroll dang sao sao"): Facebook to mau thanh cuon bang
    // scrollbar-color + cac bien rieng (ca chu de mau cua tung cuoc tro chuyen) -> mot mau HUD mo, ranh nen trong suot
    'scroll-thumb': 'thumb', 'scrollbar-thumb-color': 'thumb', 'chat-scrollbar-thumb-color': 'thumb',
    'abra-composer-scroll-thumb': 'thumb', 'scrollbar-track-color': 'clear', 'chat-scrollbar-track-color': 'clear',
    // mau chu de rieng cua tung cuoc tro chuyen (icon (i), emoji, nut like, con tro, o nhap, bong tin gradient)
    'chat-composer-accent-color': 'acc', 'chat-composer-button-color': 'acc', 'chat-composer-caret-color': 'acc',
    'composer-highlight': 'acc', 'communication-liked': 'acc', 'chat-composer-background-color': 'bg',
    'chat-composer-input-background-color': 'raised', 'chat-composer-input-text-color': 'text',
    'chat-composer-input-text-placeholder-color': 'dim', 'chat-incoming-message-text-color': 'text',
    'chat-message-text-color': 'text', 'mwp-header-text-color': 'text', 'mwp-subheader-text-color': 'mute',
    'reaction-pill-background-color': 'pop', 'chat-outgoing-message-background-gradient': 'grad',
    'chat-incoming-message-border-color': 'line2', 'chat-message-border-color': 'line2',
    // nut phu "nhan manh" (vd "Create new account": vien + chu xanh) va cac diem nhan / o dang chon con xanh Facebook
    'secondary-emphasized-button-stroke': 'edge', 'secondary-emphasized-button-text': 'acc',
    'secondary-emphasized-button-icon': 'acc', 'button-secondary-emphasized-border-color': 'edge',
    'primary-button-stroke': 'edge', 'border-focused': 'acc', 'text-input-border-focus': 'acc',
    'text-input-focus-accent': 'acc', 'switch-active-accent': 'acc', 'toggle-active-background': 'btn',
    'date-picker-accent': 'acc', 'accent-deemphasized': 'line'
  };
  var decl = '';
  for (var k in map) decl += '--' + k + ':var(--dcb-' + map[k] + ')!important;';
  var css =
    '*{' + decl + '}' +
    'html,body{background:var(--dcb-wash)!important;color-scheme:dark;overscroll-behavior:none}' +
    // thanh cuon cua ca trang (Messenger cao hon khung 1 chut): an di, khung HUD da co vien
    'html{scrollbar-width:none!important}html::-webkit-scrollbar{display:none!important}' +
    // moi thanh cuon ve 1 kieu (anh 16/12 "lech mau va hoi to"): bo scrollbar-color / -width cua
    // Facebook (chu de cuoc tro chuyen) de dung ::-webkit-scrollbar mau HUD, manh 5px. Thanh Facebook an bang
    // scrollbar-width:none van an: fixHidden() chep lai cac quy tac do (the #dcb-skin-hide)
    '*{scrollbar-color:auto!important;scrollbar-width:auto!important}' +
    // thanh cuon tu ve cua Facebook (div data-thumb): bo dai mau chu de, dung 1 mau HUD
    'div[data-thumb]{background-image:none!important}' +
    // an thanh tren cung cua Facebook (logo, o tim, nut trang chu / video / ..., chuong, avatar)
    // chi thanh dieu huong chung (co link ve trang chu "/"); thanh tieu de cuoc tro chuyen (nut goi thoai / video) giu nguyen
    'div[role="banner"]:has(a[href="/"]),div[role="banner"]:has(a[href="https://www.facebook.com/"]){display:none!important}' +
    // vien khung theo mau HUD
    'html::after{content:"";position:fixed;inset:0;border:1px solid var(--dcb-edge);pointer-events:none;z-index:2147483647}' +
    '::-webkit-scrollbar{width:5px;height:5px;background:transparent}' +
    '::-webkit-scrollbar-thumb{background:var(--dcb-thumb)!important;border-radius:3px}' +
    '::-webkit-scrollbar-thumb:hover{background:var(--dcb-thumbh)!important}' +
    '::-webkit-scrollbar-track,::-webkit-scrollbar-corner{background:transparent!important}' +
    '::-webkit-scrollbar-button{display:none}' +
    '::selection{background:var(--dcb-press)}';

  function put() {
    var d = document.documentElement;
    if (!d) return false;
    if (!document.getElementById('dcb-skin')) {
      var s = document.createElement('style');
      s.id = 'dcb-skin';
      s.textContent = css;
      (document.head || d).appendChild(s);
    }
    return true;
  }

  // Facebook tai CSS dan dan: moi khi so stylesheet doi, tim cac quy tac "scrollbar-width:none" va giu chung (an)
  var nSheets = -1;
  function fixHidden() {
    var ss = document.styleSheets;
    if (!ss || ss.length === nSheets) return;
    nSheets = ss.length;
    var set = {};
    function walk(rs) {
      for (var i = 0; i < rs.length; i++) {
        var r = rs[i];
        if (r.selectorText && r.style && r.style.getPropertyValue('scrollbar-width') === 'none') set[r.selectorText] = 1;
        if (r.cssRules && r.cssRules.length) { try { walk(r.cssRules); } catch (e) {} }
      }
    }
    for (var i = 0; i < ss.length; i++) {
      var o = ss[i].ownerNode;
      if (o && (o.id === 'dcb-skin' || o.id === 'dcb-skin-hide')) continue;
      var rs = null;
      try { rs = ss[i].cssRules; } catch (e) {}
      if (rs) walk(rs);
    }
    var st = document.getElementById('dcb-skin-hide');
    if (!st) {
      st = document.createElement('style');
      st.id = 'dcb-skin-hide';
      (document.head || document.documentElement).appendChild(st);
      nSheets = document.styleSheets.length;
    }
    var sel = Object.keys(set);
    st.textContent = sel.length ? sel.join(',') + '{scrollbar-width:none!important}' : '';
  }

  var last = '';
  // mau HUD (r,g,b) -> bo mau --dcb-* (cung cach HUD tinh: nen = mau HUD toi, vien / chi bao = mau HUD)
  window.__dcbSkin = function (r, g, b) {
    var key = r + ',' + g + ',' + b;
    var d = document.documentElement;
    if (!d) return;
    put();
    try { fixHidden(); } catch (e) {}
    if (key === last && d.style.getPropertyValue('--dcb-bg')) return;
    last = key;
    function k(f) { return 'rgb(' + Math.round(r * f) + ',' + Math.round(g * f) + ',' + Math.round(b * f) + ')'; }
    function a(x) { return 'rgba(' + r + ',' + g + ',' + b + ',' + x + ')'; }
    function l(x) { return 'rgb(' + Math.round(r + (255 - r) * x) + ',' + Math.round(g + (255 - g) * x) + ',' + Math.round(b + (255 - b) * x) + ')'; }
    var v = {
      wash: k(0.045), bg: k(0.075), pop: k(0.11), raised: k(0.16), field: k(0.05), out: k(0.42), btn: k(0.55),
      hover: a(0.13), press: a(0.24), line: a(0.32), line2: a(0.18), edge: a(0.62), thumb: a(0.55), thumbh: a(0.85), clear: 'transparent', grad: 'linear-gradient(' + k(0.42) + ',' + k(0.42) + ')',
      acc: l(0.3), text: 'rgb(225,245,255)', mute: 'rgb(168,176,184)', dim: 'rgb(118,126,134)', zero: '0px'
    };
    for (var n in v) d.style.setProperty('--dcb-' + n, v[n]);
  };

  var c = window.__DCB_ACC || [0, 200, 255];
  if (!put()) {
    var mo = new MutationObserver(function () { if (put()) { mo.disconnect(); window.__dcbSkin(c[0], c[1], c[2]); } });
    mo.observe(document, { childList: true, subtree: true });
  } else {
    window.__dcbSkin(c[0], c[1], c[2]);
  }
  // Facebook doi <head> khi chuyen trang: giu the style
  document.addEventListener('DOMContentLoaded', function () { put(); });
})();
