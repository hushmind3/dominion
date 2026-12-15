/* DOMINION — PWA 설치 버튼 + 서비스 워커 등록.
   - Android/Chrome: beforeinstallprompt 를 잡아 두었다가 버튼 클릭 시 바로 설치 창을 띄운다.
   - iOS Safari: 설치 프롬프트가 없으므로 공유 → 홈 화면에 추가 안내를 띄운다.
   - 이미 앱(standalone)으로 열려 있으면 버튼을 숨긴다. */
(function () {
  'use strict';

  var T = {
    ko: {
      btn: '폰에 추가',
      ios: '공유 버튼(□↑) → "홈 화면에 추가"를 누르면 앱처럼 설치됩니다.',
      android: '브라우저 메뉴(⋮) → "앱 설치"(또는 "홈 화면에 추가")를 누르면 앱처럼 설치됩니다.',
      desktop: '주소창 오른쪽의 설치 아이콘을 누르면 앱처럼 설치됩니다.',
      close: '닫기'
    },
    en: {
      btn: 'Add to Phone',
      ios: 'Tap Share (□↑), then "Add to Home Screen" to install the app.',
      android: 'Open the browser menu (⋮) and tap "Install app" (or "Add to Home screen").',
      desktop: 'Click the install icon at the right of the address bar.',
      close: 'Close'
    },
    ja: {
      btn: 'スマホに追加',
      ios: '共有ボタン(□↑) →「ホーム画面に追加」でアプリのように使えます。',
      android: 'ブラウザのメニュー(⋮) →「アプリをインストール」(または「ホーム画面に追加」)。',
      desktop: 'アドレスバー右側のインストールアイコンを押してください。',
      close: '閉じる'
    },
    zh: {
      btn: '加到手機',
      ios: '點擊分享按鈕(□↑) →「加入主畫面」即可像應用一樣使用。',
      android: '開啟瀏覽器選單(⋮) →「安裝應用」(或「加入主畫面」)。',
      desktop: '點擊網址列右側的安裝圖示即可。',
      close: '關閉'
    }
  };

  function normLang(v) {
    if (!v) return null;
    v = String(v).toLowerCase();
    if (v.indexOf('ko') === 0) return 'ko';
    if (v.indexOf('en') === 0) return 'en';
    if (v.indexOf('ja') === 0) return 'ja';
    if (v.indexOf('zh') === 0) return 'zh';
    return null;
  }

  function lang() {
    var picked = normLang(new URLSearchParams(location.search).get('lang'));
    if (!picked) { try { picked = normLang(localStorage.getItem('invites-lang')); } catch (e) {} }
    if (!picked) {
      var list = (navigator.languages && navigator.languages.length) ? navigator.languages : [navigator.language || ''];
      for (var i = 0; i < list.length; i++) { var n = normLang(list[i]); if (n) { picked = n; break; } }
    }
    return picked || 'ko';
  }

  var ua = navigator.userAgent || '';
  var isIOS = /iPad|iPhone|iPod/.test(ua) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  var isMobile = /Android|iPhone|iPad|iPod|Mobile|SamsungBrowser/.test(ua);
  var isChromium = /Chrome\/|Chromium\/|Edg\/|OPR\//.test(ua);   // 데스크톱 크로미움 계열은 설치 아이콘 안내가 맞다
  var standalone = false;
  try {
    standalone = (window.matchMedia && window.matchMedia('(display-mode: standalone)').matches) ||
      (window.matchMedia && window.matchMedia('(display-mode: fullscreen)').matches) ||
      navigator.standalone === true;
  } catch (e) {}

  var deferred = null;
  var btn = null;

  function label() {
    return (T[lang()] || T.ko).btn;
  }

  function paint() {
    if (!btn) return;
    var span = btn.querySelector('span');
    if (span) span.textContent = label(); else btn.textContent = label();
  }

  function showBtn() {
    if (!btn || standalone) return;
    btn.hidden = false;
  }

  function banner(text) {
    if (!text) return;
    if (sessionStorage && sessionStorage.getItem('install-hint-dismissed') === '1') return;
    var box = document.createElement('div');
    box.className = 'install-hint';
    box.setAttribute('role', 'status');
    var p = document.createElement('p');
    p.textContent = text;
    var x = document.createElement('button');
    x.type = 'button';
    x.className = 'install-hint-x';
    x.setAttribute('aria-label', (T[lang()] || T.ko).close);
    x.textContent = '×';
    x.addEventListener('click', function () {
      try { sessionStorage.setItem('install-hint-dismissed', '1'); } catch (e) {}
      box.remove();
    });
    box.appendChild(p);
    box.appendChild(x);
    document.body.appendChild(box);
  }

  function onClick() {
    if (deferred) {
      var ev = deferred;
      deferred = null;
      try {
        ev.prompt();
        if (ev.userChoice && ev.userChoice.then) ev.userChoice.then(function () { paint(); });
      } catch (e) {}
      return;
    }
    var t = T[lang()] || T.ko;
    banner(isIOS ? t.ios : (isMobile ? t.android : t.desktop));
  }

  var SVG = '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2v7.4"/><path d="M5 6.9 8 9.9l3-3"/><path d="M2.8 12.6h10.4"/></svg>';

  function mount() {
    if (document.getElementById('installBtn')) { btn = document.getElementById('installBtn'); return; }
    btn = document.createElement('button');
    btn.id = 'installBtn';
    btn.type = 'button';
    btn.className = 'install-btn';
    btn.hidden = true;
    btn.innerHTML = SVG + '<span>' + label() + '</span>';
    btn.addEventListener('click', onClick);

    // 초대코드 보드: 제목·설명과 언어 버튼 사이(한국어 버튼 바로 왼쪽)
    var langbar = document.querySelector('.ib-row .langbar');
    if (langbar && langbar.parentNode) {
      langbar.parentNode.insertBefore(btn, langbar);
      return;
    }

    // 그 외 페이지: 푸터 위 조용한 보조 버튼
    var row = document.createElement('div');
    row.className = 'install-row';
    row.appendChild(btn);
    var footer = document.querySelector('.site-footer');
    if (footer && footer.parentNode) footer.parentNode.insertBefore(row, footer);
    else document.body.appendChild(row);
  }

  function registerSW() {
    if (!('serviceWorker' in navigator)) return;
    if (location.protocol !== 'https:' && location.hostname !== 'localhost' && location.hostname !== '127.0.0.1') return;
    window.addEventListener('load', function () {
      navigator.serviceWorker.register('/sw.js', { scope: '/' }).catch(function () {});
    });
  }

  window.addEventListener('beforeinstallprompt', function (e) {
    e.preventDefault();
    deferred = e;
    showBtn();
  });
  window.addEventListener('appinstalled', function () {
    deferred = null;
    if (btn) btn.hidden = true;
  });

  function init() {
    mount();
    paint();
    if (standalone) { if (btn) btn.hidden = true; }
    else if (isIOS || isMobile || isChromium) showBtn();   // 프롬프트 전에도 버튼은 보여 주고, 없으면 안내로 잇는다
    // 언어 버튼을 누르면 설치 버튼 라벨도 같이 바뀐다
    document.addEventListener('click', function (ev) {
      var b = ev.target && ev.target.closest ? ev.target.closest('[data-lang]') : null;
      if (b) setTimeout(paint, 0);
    });
    registerSW();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
