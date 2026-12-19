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
    },
    'zh-TW': {
      btn: '加到手機',
      ios: '點擊分享按鈕(□↑) →「加入主畫面」即可像應用一樣使用。',
      android: '開啟瀏覽器選單(⋮) →「安裝應用」(或「加入主畫面」)。',
      desktop: '點擊網址列右側的安裝圖示即可。',
      close: '關閉'
    },
    es: {
      btn: 'Añadir al teléfono',
      ios: 'Toca Compartir (□↑) y luego «Añadir a pantalla de inicio».',
      android: 'Abre el menú del navegador (⋮) y toca «Instalar aplicación» (o «Añadir a pantalla de inicio»).',
      desktop: 'Haz clic en el icono de instalar a la derecha de la barra de direcciones.',
      close: 'Cerrar'
    },
    ar: {
      btn: 'أضف إلى الهاتف',
      ios: 'اضغط مشاركة (□↑) ثم «إضافة إلى الشاشة الرئيسية».',
      android: 'افتح قائمة المتصفح (⋮) واضغط «تثبيت التطبيق» (أو «إضافة إلى الشاشة الرئيسية»).',
      desktop: 'اضغط أيقونة التثبيت على يمين شريط العنوان.',
      close: 'إغلاق'
    },
    hi: {
      btn: 'फ़ोन में जोड़ें',
      ios: 'शेयर (□↑) दबाएँ, फिर «होम स्क्रीन में जोड़ें» चुनें।',
      android: 'ब्राउज़र मेन्यू (⋮) खोलें और «ऐप इंस्टॉल करें» (या «होम स्क्रीन में जोड़ें») दबाएँ।',
      desktop: 'ऐड्रेस बार के दाईं ओर इंस्टॉल आइकन दबाएँ।',
      close: 'बंद करें'
    },
    pt: {
      btn: 'Adicionar ao telefone',
      ios: 'Toque em Compartilhar (□↑) e depois em «Adicionar à Tela de Início».',
      android: 'Abra o menu do navegador (⋮) e toque em «Instalar app» (ou «Adicionar à tela inicial»).',
      desktop: 'Clique no ícone de instalação à direita da barra de endereços.',
      close: 'Fechar'
    },
    fr: {
      btn: 'Ajouter au téléphone',
      ios: 'Touchez Partager (□↑) puis « Sur l’écran d’accueil ».',
      android: 'Ouvrez le menu du navigateur (⋮) et touchez « Installer l’application » (ou « Ajouter à l’écran d’accueil »).',
      desktop: 'Cliquez sur l’icône d’installation à droite de la barre d’adresse.',
      close: 'Fermer'
    }
  };

  function normLang(v) {
    if (!v) return null;
    if (window.__LANGNORM) return window.__LANGNORM(v);
    v = String(v).toLowerCase();
    if (v.indexOf('zh') === 0) return 'zh-TW';
    if (v.indexOf('ko') === 0) return 'ko';
    if (v.indexOf('en') === 0) return 'en';
    if (v.indexOf('ja') === 0) return 'ja';
    if (v.indexOf('es') === 0) return 'es';
    if (v.indexOf('ar') === 0) return 'ar';
    if (v.indexOf('hi') === 0) return 'hi';
    if (v.indexOf('pt') === 0) return 'pt';
    if (v.indexOf('fr') === 0) return 'fr';
    return null;
  }

  /* 페이지가 정한 언어(9개국어 자동 감지 결과)를 그대로 쓴다.
     언어 선택을 바꾸면 <html lang> 이 먼저 바뀌므로 그것을 최우선으로 읽는다 */
  function lang() {
    var picked = normLang(document.documentElement && document.documentElement.getAttribute('lang'));
    if (!picked) picked = normLang(window.__PICKED_LANG) || normLang(window.__LANG__);
    if (!picked) picked = normLang(new URLSearchParams(location.search).get('lang'));
    if (!picked) { try { picked = normLang(localStorage.getItem('invites-lang')); } catch (e) {} }
    if (!picked) {
      var list = (navigator.languages && navigator.languages.length) ? navigator.languages : [navigator.language || ''];
      for (var j = 0; j < list.length; j++) { var n = normLang(list[j]); if (n) { picked = n; break; } }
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

  var hintKind = null;

  function paint() {
    if (btn) {
      var span = btn.querySelector('span');
      if (span) span.textContent = label(); else btn.textContent = label();
    }
    /* 열려 있는 설치 안내 문구(hint)도 현재 언어로 즉시 바꾼다 */
    if (hintKind) {
      var hp = document.querySelector('.install-hint p');
      if (hp) hp.textContent = (T[lang()] || T.ko)[hintKind] || '';
      var hx = document.querySelector('.install-hint-x');
      if (hx) hx.setAttribute('aria-label', (T[lang()] || T.ko).close);
    }
  }

  function showBtn() {
    if (!btn || standalone) return;
    btn.hidden = false;
  }

  function banner(kind) {
    if (!kind) return;
    if (sessionStorage && sessionStorage.getItem('install-hint-dismissed') === '1') return;
    var old = document.querySelector('.install-hint');
    if (old) old.remove();
    hintKind = kind;
    var box = document.createElement('div');
    box.className = 'install-hint';
    box.setAttribute('role', 'status');
    var p = document.createElement('p');
    p.textContent = (T[lang()] || T.ko)[kind] || '';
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
    banner(isIOS ? 'ios' : (isMobile ? 'android' : 'desktop'));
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

    // 초대코드 보드: 상단 네비게이션 바 맨 오른쪽 · 🌐 언어 선택기 바로 왼쪽
    var langbox = document.querySelector('.site-header .hdr-right .langsel-wrap') || document.querySelector('.ib-row .langsel-wrap') || document.querySelector('.ib-row .langbar');
    if (langbox && langbox.parentNode) {
      langbox.parentNode.insertBefore(btn, langbox);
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
    // 언어를 바꾸면 설치 버튼 라벨도 같이 바뀐다(셀렉트 change + 예전 버튼 클릭 모두)
    document.addEventListener('change', function (ev) {
      if (ev.target && ev.target.id === 'langSel') setTimeout(paint, 0);
    });
    document.addEventListener('click', function (ev) {
      var b = ev.target && ev.target.closest ? ev.target.closest('[data-lang]') : null;
      if (b) setTimeout(paint, 0);
    });
    /* 언어를 바꾸면 페이지는 <html lang> 을 갱신한다 — 그 변경을 감시해 버튼·안내를 즉시 다시 그린다 */
    try {
      if (window.MutationObserver && document.documentElement) {
        new MutationObserver(function () { paint(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
      }
    } catch (e) {}
    registerSW();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
