/* DOMINION service worker — 앱 셸만 가볍게 캐시하고, API·분석 요청은 절대 캐시하지 않는다. */
const CACHE = 'dominion-shell-v58';
const SHELL = ['/', '/styles.css', '/assets/board.css?v=56', '/assets/board.js?v=56', '/i18n9.js', '/app.js', '/install.js', '/support-widget.css', '/support-widget.js', '/assets/char-sup-06.webp', '/manifest.webmanifest', '/icon-192.png', '/icon-512.png'];

self.addEventListener('install', function (e) {
  e.waitUntil(
    caches.open(CACHE)
      .then(function (c) { return c.addAll(SHELL); })
      .catch(function () { /* 일부 자산이 없어도 설치는 계속 */ })
      .then(function () { return self.skipWaiting(); })
  );
});

self.addEventListener('activate', function (e) {
  e.waitUntil(
    caches.keys()
      .then(function (keys) {
        return Promise.all(keys.map(function (k) { return k === CACHE ? null : caches.delete(k); }));
      })
      .then(function () { return self.clients.claim(); })
  );
});

self.addEventListener('fetch', function (e) {
  const req = e.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;                 // 외부(GitHub API·분석 등)는 그대로 통과
  if (url.pathname.indexOf('/api/') === 0 || url.pathname.indexOf('/cdn-cgi/') === 0) return; // API·분석은 네트워크 직통

  if (req.mode === 'navigate') {
    // 페이지는 네트워크 우선, 실패하면 마지막으로 받아 둔 셸
    e.respondWith(
      fetch(req)
        .then(function (res) {
          const copy = res.clone();
          caches.open(CACHE).then(function (c) { return c.put('/', copy); }).catch(function () {});
          return res;
        })
        .catch(function () { return caches.match('/'); })
    );
    return;
  }

  e.respondWith(
    caches.match(req).then(function (hit) {
      const net = fetch(req).then(function (res) {
        if (res && res.ok) {
          const copy = res.clone();
          caches.open(CACHE).then(function (c) { return c.put(req, copy); }).catch(function () {});
        }
        return res;
      }).catch(function () { return hit; });
      return hit || net;
    })
  );
});
