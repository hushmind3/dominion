
(function () {
  var API = '/api/invites';
  /* 서비스 목록: k = 저장 데이터와 호환되는 영문 키 겸 표시 이름, a = 검색·정규화용 별칭(한국어), l = 언어별 표시 이름 */
  var SERVICES = [
    { k: 'Meta Muse', a: ['메타 뮤즈', '메타무즈', '뮤즈', 'Meta Muse', 'Muse'], l: { ko: 'Muse', en: 'Muse', ja: 'Muse', zh: 'Muse', 'zh-TW': 'Muse', es: 'Muse', ar: 'Muse', hi: 'Muse', pt: 'Muse', fr: 'Muse' } },
    { k: 'Pickle', a: ['피클'], l: { ko: 'Pickle', en: 'Pickle', ja: 'Pickle', zh: 'Pickle', 'zh-TW': 'Pickle', es: 'Pickle', ar: 'Pickle', hi: 'Pickle', pt: 'Pickle', fr: 'Pickle' } },
    { k: 'Manus', a: ['마누스'], l: { ko: 'Manus', en: 'Manus', ja: 'Manus', zh: 'Manus', 'zh-TW': 'Manus', es: 'Manus', ar: 'Manus', hi: 'Manus', pt: 'Manus', fr: 'Manus' } },
    { k: 'Instinct', a: ['인스팅트'], l: { ko: 'Instinct', en: 'Instinct', ja: 'Instinct', zh: 'Instinct', 'zh-TW': 'Instinct', es: 'Instinct', ar: 'Instinct', hi: 'Instinct', pt: 'Instinct', fr: 'Instinct' } },
    { k: 'Keyring', a: ['키링'], l: { ko: 'Keyring', en: 'Keyring', ja: 'Keyring', zh: 'Keyring', 'zh-TW': 'Keyring', es: 'Keyring', ar: 'Keyring', hi: 'Keyring', pt: 'Keyring', fr: 'Keyring' } },
    { k: 'vooy', a: ['부이'], l: { ko: 'vooy', en: 'vooy', ja: 'vooy', zh: 'vooy', 'zh-TW': 'vooy', es: 'vooy', ar: 'vooy', hi: 'vooy', pt: 'vooy', fr: 'vooy' } },
    { k: 'Click', a: ['클릭'], l: { ko: 'Click', en: 'Click', ja: 'Click', zh: 'Click', 'zh-TW': 'Click', es: 'Click', ar: 'Click', hi: 'Click', pt: 'Click', fr: 'Click' } },
    { k: 'Kydanet', a: ['키다넷'], l: { ko: 'Kydanet', en: 'Kydanet', ja: 'Kydanet', zh: 'Kydanet', 'zh-TW': 'Kydanet', es: 'Kydanet', ar: 'Kydanet', hi: 'Kydanet', pt: 'Kydanet', fr: 'Kydanet' } },
    { k: 'Pine Computer', a: ['파인 컴퓨터', '파인컴퓨터', '파인', 'Pine'], l: { ko: 'Pine', en: 'Pine', ja: 'Pine', zh: 'Pine', 'zh-TW': 'Pine', es: 'Pine', ar: 'Pine', hi: 'Pine', pt: 'Pine', fr: 'Pine' } },
    { k: 'Hyv', a: ['하이브'], l: { ko: 'Hyv', en: 'Hyv', ja: 'Hyv', zh: 'Hyv', 'zh-TW': 'Hyv', es: 'Hyv', ar: 'Hyv', hi: 'Hyv', pt: 'Hyv', fr: 'Hyv' } },
    { k: 'Cue', a: ['큐'], l: { ko: 'Cue', en: 'Cue', ja: 'Cue', zh: 'Cue', 'zh-TW': 'Cue', es: 'Cue', ar: 'Cue', hi: 'Cue', pt: 'Cue', fr: 'Cue' } },
    { k: 'Claude', a: ['클로드', '클로드 듀엣', '클로드 프로', '클로드 코드'], l: { ko: 'Claude', en: 'Claude', ja: 'Claude', zh: 'Claude', 'zh-TW': 'Claude', es: 'Claude', ar: 'Claude', hi: 'Claude', pt: 'Claude', fr: 'Claude' } },
    { k: 'Naver Bird', a: ['naver bird (네이버 버드)', '네이버 버드', '네이버버드', '버드', 'Naver Bird'], l: { ko: 'Naver Bird', en: 'Naver Bird', ja: 'Naver Bird', zh: 'Naver Bird', 'zh-TW': 'Naver Bird', es: 'Naver Bird', ar: 'Naver Bird', hi: 'Naver Bird', pt: 'Naver Bird', fr: 'Naver Bird' } },
    { k: 'Momo AI', a: ['모모 AI', '모모ai', '모모', 'Momo'], l: { ko: 'Momo AI', en: 'Momo AI', ja: 'Momo AI', zh: 'Momo AI', 'zh-TW': 'Momo AI', es: 'Momo AI', ar: 'Momo AI', hi: 'Momo AI', pt: 'Momo AI', fr: 'Momo AI' } },
    { k: 'Hark', a: ['하크'], l: { ko: 'Hark', en: 'Hark', ja: 'Hark', zh: 'Hark', 'zh-TW': 'Hark', es: 'Hark', ar: 'Hark', hi: 'Hark', pt: 'Hark', fr: 'Hark' } },
    { k: 'Crack', a: ['crack (크랙)', '크랙', '크랙 (crack)'], l: { ko: 'Crack', en: 'Crack', ja: 'Crack', zh: 'Crack', 'zh-TW': 'Crack', es: 'Crack', ar: 'Crack', hi: 'Crack', pt: 'Crack', fr: 'Crack' } }
,
    { k: 'Aside', a: ['어사이드', 'Aside', '어사이드(Aside)'], l: { 'ko': 'Aside', 'en': 'Aside', 'ja': 'Aside', 'zh': 'Aside', 'zh-TW': 'Aside', 'es': 'Aside', 'ar': 'Aside', 'hi': 'Aside', 'pt': 'Aside', 'fr': 'Aside' } },
    { k: 'Pally', a: ['팔리', 'Pally'], l: { 'ko': 'Pally', 'en': 'Pally', 'ja': 'Pally', 'zh': 'Pally', 'zh-TW': 'Pally', 'es': 'Pally', 'ar': 'Pally', 'hi': 'Pally', 'pt': 'Pally', 'fr': 'Pally' } },
    { k: 'Airbot', a: ['에어봇', 'Airbot'], l: { 'ko': 'Airbot', 'en': 'Airbot', 'ja': 'Airbot', 'zh': 'Airbot', 'zh-TW': 'Airbot', 'es': 'Airbot', 'ar': 'Airbot', 'hi': 'Airbot', 'pt': 'Airbot', 'fr': 'Airbot' } },
    { k: 'Theoma', a: ['테오마', 'Theoma'], l: { 'ko': 'Theoma', 'en': 'Theoma', 'ja': 'Theoma', 'zh': 'Theoma', 'zh-TW': 'Theoma', 'es': 'Theoma', 'ar': 'Theoma', 'hi': 'Theoma', 'pt': 'Theoma', 'fr': 'Theoma' } },
    { k: 'Fellou', a: ['펠로우', '펠로우 AI', 'Fellou', 'Fellou AI'], l: { 'ko': 'Fellou', 'en': 'Fellou', 'ja': 'Fellou', 'zh': 'Fellou', 'zh-TW': 'Fellou', 'es': 'Fellou', 'ar': 'Fellou', 'hi': 'Fellou', 'pt': 'Fellou', 'fr': 'Fellou' } }
  ];
  var BASE_SERVICES = SERVICES.slice(); /* 자동 승격 전 기본 서비스 목록(고정) */
  var KNOWN = SERVICES.map(function (s) { return s.k; });
  /* 서비스별 입력 형식 안내 문구는 i18n 사전의 fmt.* 키에 있다 */
  /* 서버(worker-tail.js 의 invFormatOk)와 같은 규칙: 형식이 맞으면 true */
  var FMT_RE = {
    pickle: /^(?:https?:\/\/)?(?:www\.)?pickle\.com\/i\/[A-Za-z0-9]{6,24}\/?(?:\?\S*)?$/i,
    birdUrl: /^(?:https?:\/\/)?(?:www\.)?bird\.naver\.com\/(?:invite|app\/friends\/link)\/BIRD-[A-Za-z0-9]{4,20}\/?(?:\?\S*)?$/i,
    birdCode: /^BIRD-[A-Za-z0-9]{4,20}$/i,
    momo: /^(?:https?:\/\/)?(?:www\.)?usemomo\.ai\/(?:[a-z]{2}\/)?i\/[A-Za-z0-9_-]{4,32}\/?(?:\?\S*)?$/,
    keyringUrl: /^(?:https?:\/\/)?(?:www\.)?keyringapp\.ai\/invite\?i=[A-Za-z0-9_-]{4,24}(?:&\S*)?$/,
    keyringCode: /^[A-Za-z0-9]{6,12}$/,
    instinct: /^(?:https?:\/\/)?(?:www\.)?app\.instinct\.com\/invite\?t=[A-Za-z0-9_-]{10,64}(?:&\S*)?$/i,
    hark: /^(?:https?:\/\/)?(?:www\.)?hark\.com\/r\/[A-Za-z0-9_-]{4,20}\/?(?:\?\S*)?$/i,
    cueUrl: /^(?:https?:\/\/)?(?:www\.)?cue\.im\/\S*$/i,
    cueCode: /^[A-Za-z0-9]{4,12}$/,
    claude: /^(?:https?:\/\/)?(?:www\.)?claude\.ai\/referral\/[A-Za-z0-9_-]{6,32}\/?(?:\?\S*)?$/i,
    hyv: /^(?:https?:\/\/)?(?:www\.)?app\.hyv\.me\/waitlist\?ref=[A-Za-z0-9_-]{4,20}(?:&\S*)?$/i,
    click: /^(?:https?:\/\/)?(?:www\.)?app\.clickapp\.io\/invite\/[A-Za-z0-9_-]{8,48}\/?(?:\?\S*)?$/i,
    crackUrl: /^(?:https?:\/\/)?(?:www\.)?crack\.wrtn\.ai\/\S*$/i,
    crackCode: /^[A-Za-z0-9]{5,16}$/,
    any: /^\S{4,120}$/
  };
  /* 서비스 이름 → FMT 키: 대소문자·공백·괄호 표기('Naver Bird (네이버 버드)', 'Claude Duet')를 흡수 */
  function fmtKey(name) {
    var k = String(name || '').toLowerCase().replace(/\([^)]*\)/g, ' ').replace(/[^a-z0-9가-힣]/g, '');
    if (k === 'metamuse' || k === 'muse' || k === '메타뮤즈' || k === '뮤즈') return 'Meta Muse';
    if (k === 'pickle' || k === '피클') return 'Pickle';
    if (k === 'naverbird' || k === '네이버버드' || k === '버드' || k === 'bird') return 'Naver Bird';
    if (k === 'momoai' || k === '모모ai' || k === '모모' || k === 'momo') return 'Momo AI';
    if (k === 'keyring' || k === '키링') return 'Keyring';
    if (k === 'instinct' || k === '인스팅트') return 'Instinct';
    if (k === 'hark' || k === '하크') return 'Hark';
    if (k === 'cue' || k === '큐') return 'Cue';
    if (k.indexOf('claude') === 0 || k.indexOf('클로드') === 0) return 'Claude';
    if (k === 'hyv' || k === '하이브') return 'Hyv';
    if (k === 'click' || k === '클릭') return 'Click';
    if (k === 'crack' || k === '크랙') return 'Crack';
    if (k === 'vooy' || k === '부이' || k === 'voy') return 'vooy';
    if (k === 'manus' || k === '마누스') return 'Manus';
    if (k === 'kydanet' || k === '키다넷') return 'Kydanet';
    if (k === 'pinecomputer' || k === '파인컴퓨터' || k === '파인' || k === 'pine') return 'Pine Computer';
    if (k === 'aside' || k === '어사이드') return 'Aside';
    if (k === 'pally' || k === '팔리') return 'Pally';
    if (k === 'airbot' || k === '에어봇') return 'Airbot';
    if (k === 'theoma' || k === '테오마') return 'Theoma';
    if (k === 'fellou' || k === 'fellouai' || k === '펠로우' || k === '펠로우ai') return 'Fellou';
    return '__other';
  }
  /* Muse 는 6자리 코드가 기본이지만 앱이 공유하는 링크(code=)와 공유 문구('코드: XXXXXX')도 인정한다 */
  function museCode(s) {
    if (/^[A-Za-z0-9]{6}$/.test(s)) return s;
    var m = s.match(/[?&]code=([A-Za-z0-9]{6})(?![A-Za-z0-9])/i);
    if (m) return m[1];
    m = s.match(/(?:코드|code)\s*[:：=]?\s*([A-Za-z0-9]{6})(?![A-Za-z0-9])/i);
    if (m) return m[1];
    if (/muse\.ai/i.test(s)) {
      m = s.match(/(?:^|\s)([A-Za-z0-9]{6})(?=$|\s)/);
      if (m) return m[1];
    }
    return null;
  }
  /* 피싱 방지(서버 invUrlHost/invHostAllowed 와 같은 규칙): URL 이 섞인 코드는 공식 도메인 화이트리스트만 허용 */
  var FMT_ALLOW_HOSTS = ["muse.ai","pickle.com","bird.naver.com","usemomo.ai","keyringapp.ai","instinct.com","hark.com","cue.im","claude.ai","hyv.me","clickapp.io","wrtn.ai","vooy.com","vooy.ai","pally.com","aside.com","theoma.ai","fellou.ai","usedream.ai","manus.im","gemini.google.com","g.co","chatgpt.com","openai.com"];
  function fmtHostNorm(h) { return String(h || '').toLowerCase().replace(/^www\./, '').replace(/:\d+$/, ''); }
  function fmtUrlHost(s) {
    var str = String(s == null ? '' : s), m;
    m = str.match(/https?:\/\/([^\s\/?#]+)/i);
    if (m) return fmtHostNorm(m[1]);
    if (/www\./i.test(str)) { m = str.match(/www\.([^\s\/?#]+)/i); if (m) return fmtHostNorm(m[1]); }
    m = str.match(/(?:^|[\s(])((?:[a-z0-9-]+\.)+(?:[a-z]{2,12}))(?::\d+)?(?:[\s\/?#)]|$)/i);
    if (m) return fmtHostNorm(m[1]);
    return '';
  }
  function fmtHostAllowed(h) {
    if (!h) return false;
    for (var i = 0; i < FMT_ALLOW_HOSTS.length; i++) {
      var d = FMT_ALLOW_HOSTS[i];
      if (h === d || h.slice(-(d.length + 1)) === '.' + d) return true;
    }
    return false;
  }
  /* 혜택 메모·닉네임 피싱 유도 차단(서버 invPhishText 와 같은 규칙) */
  var FMT_TEXT_BLOCK_RE = /https?:\/\/|www\.|t\.me\/|open\.kakao|(?:[a-z0-9-]+\.)+(?:com|net|org|io|ai|me|kr|xyz|ly|co|app|dev|site|shop|store|info|biz|tv|cc|to|gg|link|click)(?![a-z0-9])/i;
  function phishText(s) {
    var tx = String(s == null ? '' : s);
    if (!FMT_TEXT_BLOCK_RE.test(tx)) return false;
    var stripped = tx.replace(/(?:https?:\/\/)?(?:www\.)?dominionai\.kr/ig, '');
    return FMT_TEXT_BLOCK_RE.test(stripped);
  }
  /* 기타/신생 서비스 링크 피싱 차단(서버 invShortHost/invHostShapeOk 와 같은 규칙) */
  var FMT_SHORT_HOSTS = ["bit.ly", "tinyurl.com", "t.co", "t.me", "open.kakao.com", "goo.gl", "is.gd", "rb.gy", "cutt.ly", "shorturl.at", "s.id", "lnkd.in", "linktr.ee", "vo.la", "han.gl", "buly.kr", "me2.kr", "url.kr", "kko.to"];
  var FMT_BAD_TLDS = ["example", "invalid", "test", "localhost", "local", "internal", "arpa"];
  function fmtShortHost(h) {
    if (!h) return false;
    for (var i = 0; i < FMT_SHORT_HOSTS.length; i++) {
      var d = FMT_SHORT_HOSTS[i];
      if (h === d || h.slice(-(d.length + 1)) === '.' + d) return true;
    }
    return false;
  }
  function fmtHostShapeOk(h) {
    if (!h || /[@\s]/.test(h)) return false;
    if (h.charAt(0) === '[' || h.indexOf(':') >= 0) return false;
    if (/^\d{1,3}(?:\.\d{1,3}){3}$/.test(h)) return false;
    var m = h.match(/\.([a-z0-9-]+)$/);
    if (!m) return false;
    return FMT_BAD_TLDS.indexOf(m[1].toLowerCase()) < 0;
  }
  function fmtOk(name, code) {
    var s = String(code == null ? '' : code).replace(/[\u0000-\u001f\u007f<>]/g, ' ').replace(/\s+/g, ' ').trim();
    if (!s || s.length > 120) return false;
    /* 위험한 비http 스킴(javascript:, data: 등)만 거절 — 'code: ABC123' 같은 공유 문구는 통과 */
    if (/^(?:javascript|data|vbscript|file|blob):/i.test(s)) return false;
    var k = fmtKey(name);
    var host = fmtUrlHost(s);
    /* 알려진 서비스는 서비스별 정규식 + 공식 도메인 화이트리스트 밖이면 거절 */
    var known = (k === 'Meta Muse' || k === 'Pickle' || k === 'Naver Bird' || k === 'Momo AI' || k === 'Keyring' ||
      k === 'Instinct' || k === 'Hark' || k === 'Cue' || k === 'Claude' || k === 'Hyv' || k === 'Click' || k === 'Crack');
    if (known) {
      if (host && !fmtHostAllowed(host)) return false;
      if (k === 'Meta Muse') return !!museCode(s);
      if (k === 'Pickle') return FMT_RE.pickle.test(s);
      if (k === 'Naver Bird') return FMT_RE.birdUrl.test(s) || FMT_RE.birdCode.test(s);
      if (k === 'Momo AI') return FMT_RE.momo.test(s);
      if (k === 'Keyring') return FMT_RE.keyringUrl.test(s) || FMT_RE.keyringCode.test(s);
      if (k === 'Instinct') return FMT_RE.instinct.test(s);
      if (k === 'Hark') return FMT_RE.hark.test(s);
      if (k === 'Cue') return FMT_RE.cueUrl.test(s) || FMT_RE.cueCode.test(s);
      if (k === 'Claude') return FMT_RE.claude.test(s);
      if (k === 'Hyv') return FMT_RE.hyv.test(s);
      if (k === 'Click') return FMT_RE.click.test(s);
      if (k === 'Crack') return FMT_RE.crackUrl.test(s) || FMT_RE.crackCode.test(s);
    }
    /* 기타/__custom/신생 서비스: 기본 길이·문자 규칙 + 피싱 차단(단축 URL·메신저·IP·비공개 TLD)만 적용해 자유 등록 허용 */
    if (host && (fmtShortHost(host) || !fmtHostShapeOk(host))) return false;
    return FMT_RE.any.test(s) && /[A-Za-z0-9가-힣]{4}/.test(s);
  }
  function fmtHint(name) {
    var k = 'fmt.' + fmtKey(name), d = D[state.lang] || D.ko;
    return (k in d) ? d[k] : (D.ko[k] || '');
  }
  /* 서비스별 앱 아이콘: 공식 사이트 favicon(32px PNG 압축 / 원본 SVG)을 data URI 로 내장 */
  var ICONS = {
    "Meta Muse": "data:image/webp;base64,UklGRiQCAABXRUJQVlA4IBgCAACQCwCdASowADAAPjUWiEMiISEarq1UIANEsoBWGePBC8zws1OsiAPwAtSlimggEHAqbbWclllNfWVoJ+yrPEWS2Yc7Awms8Sg9VtchclZiVyz1/lsT7MHz54rjEm1rzyFM+GdKAAD+/5hOPYB9YTZywFVLmudfi4zrKkSOyu6nIo/h3SA0la9S6IKyaHe91L89+mUi5V2LmrRr7O+wjiC4AaEHDM3nMlqjPbVjVqoTd3MonK32ebtTR6zXeZ5kkPMBM3nzRRLh16KGvVuVCo/9++SEXCqqglRgsDa/lzq6rXEjWvZHalikEK1/q5INcfthCGNPNp+C4gX8/Zz/lX8p/3rPR1gzJaWju+YTkUbdpASMD82fboRJCcYFMm757QBkHNC45TwiqK1nUJ6CP8ky1n2hP4PK/hapt9a4/b2fir8Z7C/CtLywXanLtizRScrUGx3nLDeSHLbVi/j99MvK52F5wm4jFuLWo9CuFtecKMLmU4K9ZGc5RlrP3b/5jz/T+IbgP9ry/2Y1bsuqCO6yUdFPaWLgsqIb8OowE7fqDY8Z25kB7HaPRFVLH9jhdokOCp+8JINq/okt7vLq96SR7ftRlpnZRgOcyWyNCFhr7VnRXl0b3asD60mjeK2ROWS1jmrnLeWZoYZ7+JNPdH5Cv3HTXwovm1FBszLbbiS8fp7TFIly+8EvXBpSI/VpjU9xqALoawhAAA==",
    "Pickle": "data:image/webp;base64,UklGRtoDAABXRUJQVlA4WAoAAAAQAAAALwAALwAAQUxQSDYAAAABUOO2baT/fzrp3Sprh4iYANbxmOMQ7oV0I7SLEE9CXSLkBeJ7jo0CuCiBibmHtYVtA8evWANWUDggfgMAABASAJ0BKjAAMAA+MRSJQqIhIRcaBZggAwS2AE6ZeNmH3PzIqg/a/vF+HeXF8nfk/qAeIZ0xvMT+wHob/sZ2AH9G/4HWR+g9+1Xpteyv+5/ob0g3GD/MA2Ne+j6D9gn9XP9wOiP1SgImc/4M0I2ps+gKX48JwoqoW3/Z1qV8cJPOXuOlF8xhhBvUNdE0xzzWM2zNB/JymOZfQAD+/+K8SXYBKEa2gh/NBnACex8iViAqyOA3ClE2bcYurn/zI8MNBYVNPa39phWf5WtnZlCZ58H/xe0QJNSpFTZ1EYQgz2rFjetfe8hcIdxg50gmJmjW9hsTuv8Iv2FxGXkecrgzWChvdVwU5B5hoF/jHzcqY2qQiGbcTQXa+1MQPgevbV+oF7OFPVYjMMZsU/VKh8BNzjVmARb76FvzUgfFfZo0q4RJegt5VGoIePinqbeSfvO/vln0ToRAS/lFPXpl//yic/yNPv8GZ5LpIqn1D7mNQ75q6SHsI/0uZoP5eIa3QQqRW+BeJoStL7nb7HbZyhKJH0JlpRu0zn3nNMcr9v6wmK0KabBbhMeaGv1en/cwLqiBj8gM0cBPEHqOOBdPG+L+bPa5G+Nbz4iyuLJv2fhZpXPxi7bV5KhVmu7uf/+cx9Kv/5fyRU+z//6fnSlThy/vT5bWsKl/zmOFX6ithMZXbxLtQ3H1ttn8QjK/f+giLdCNivm0NfXcB0Eo117p4cDJgwErjBRKCN1iF0HUfUFl++9Trv+W+kNfIf8YvmkbwWDxB+x3289L//19S0HxIzlKHK7z9tzvdiENchDPHJ1MP/Hb9RJ9tFTOHyr2ZBIvIUVwfawzSjGgF8Xwf2Jbk3o2YQLWJWeIEcC6me/gtJv08J+MYgtxr3urhhvvX8/waw2JqMc5bgCzZKsVhRvr8touPfwQet5Rn7dbE8YAfE6aHowcQb3WLhYxBvcGx0PBbXSB+hKy/uvYK5ATDIefzKuqvXhvuiRdcyR1xF3++2L7LZMIc3i8nZ5RE/k6BKoEYmNI2xtS20/j+/9DIgWeDanfUkPHx2kM3gf3JSD4WTbQ3F1ixAuhXNKE7hFl1WYnrzW4TqccrBR1jj/ykGip0aqsvLvJpaXEihSQ5d3qZFQQIDNRnNj6RDP9gfGgTDzg2sAwMWlIXxflzZev3S3wVVzNTliSDqjsrTbgmG9j2AAAAA==",
    "Manus": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAMAAABEpIrGAAAAwFBMVEX+/v4aGBI2NC+XlpMsKiW3trTn5+fY19aKiYZaWFTHx8WpqKUkIhxMSkUAAABraWb///////96eXb///////9APjkKCAIhHxlgXlqCgX7AwL7g4N9FQz5hYFyhoJ7Av77g398AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD/uScRAAAAQHRSTlP+/////////////////wD/U8v/A37///////////////8AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAqZ6NEAAAAQ9JREFUeNqFU9mOhDAMy9m7FJhhzr3+/yu3g/ZlNQHygJBsJa4Tw2kYJ9ioaRxOMJxhp84DjLBbI0z7hH+wn/vnx22zvy4KTmYbTLl3KDMwZpvQLtEDVaiy0d4FJFCFOWwqUP6TqsnEvzmvQCh4ZQMP2OuDXcaYK73jvsSkgZCInnCTdy8SruI0CoOjaIyo2B5eM/fxTm4G4fmJQl2GNAcN1fRyEU7asPUW1oyuc5XRrh7q4tnSeV919mVEJDQcjcUDp9e2HFMxCHf0rsukV/OlGEtVrKoh+P6bRR6GTBakxsmBr0LmYXmO3QuqJPZD17tIIQpR4b1L7gPI7RG0IO+HQXUrGVZwDqN3GN6j+P8C3AoJMA0//f4AAAAASUVORK5CYII=",
    "Instinct": "data:image/webp;base64,UklGRqoBAABXRUJQVlA4IJ4BAABwCwCdASowADAAPjEWiUOiISETnAUkIAMEtIBpO7UvKA+oGTy+85lGbGf6j+RWyAfxn/D8v35Y/3HuDfxn+S/5H8vf7RyCn7VFwBcZdJkE/38Q26i5Kc4Z3fKIn5/ZM4HT5bAAAP7+mkTN6hagnemwEhyZ8MQ0ezfwTLFAZvqvjFPm7PwLMLiRJf+znX1/FCpl58iYvZP5nKL1qH47uR78jJV32JwQm0svGujfDehgWBufDwt30nf84kmpsuNNMm+n/P0Ef7+T8N+r/6wzzqlSxSd0bP6gwyp7dhuKAfKd6Y3q7QR6QJ3Q/BA6uJqn04UooaDRIsvN91hMPqJrhs13f4akU2Y2+etQutW7+UWZKCdvT/v/3B/DQHOmXGJjm92v4brI1iOVB4QOXD3kWUfTskwXP/6lzbO/wTsWTqlDV5wPBHUUnKEhLiS5NoEh8sgAkK+DSNuLUj40+P17Jn57wh47rA/t3fLge2zF+SZkfqy+n5TDckKluS3/ebE5bFaPycTGfYdVv95EZrT0Se3H8cd767BC0V9fc1VBAAA=",
    "Keyring": "data:image/webp;base64,UklGRjgEAABXRUJQVlA4ICwEAAAwFQCdASowADAAPjEWiUMiISEVXVQAIAMEtgBOmaE688r/ETlXuLvAGTd9APKr76/Ujtm/MB+ufU99A/9dusA9ADysf3G+ET9r/239p+sU8zvqBIv93fz9e7ocf7L8o7mtjH/2Ppy/73mJ+jfYO/lH9Y/3aLw1urXZKw8lQfL7WctWJRi3mO4hcFmUsH0VnbOaehZGq7fNp2Z3jpIEQcKxWz0lTr5zgbzOl7+J1cDidLm4AP7//h3JsqGA1/VumJXHRB9f3uPh3Y7UJb9lev74sMBGa/QYJukPNcmH+auxCSeyv/XH9Ep/RyQqd7ueHUBFDpdveu7ssSC9xBxNeLKIPL/99it+vh7HFcUnvkRoMrH/5XJyNl2FZ/f30/PBlle5l9PgPwSgYtMUeS2+4g28dHXbQyJ5MiNKOA/uD9kpfybYhliInpIfMCwugXUxrTtEi3XgWdUDgA7Jj9J/SBWQhoBX8PnZd08IzM4Z7s/XiK1264nh7yVqIYLnxcjqLgLKIEvJ11LUkIy+fFgDTawd94KskChqf+Px68Jf5W4GycVgTgsiHzHD3G9SYESKsChG+lI8r/8elCg3fZv+Z6GZJ7dQJ3o8US21v3qpqzdTgQ7Zwr+aIbe7sAYGaucTTImYNTFcFxiR0kmoME/3cB/wfSx+8SYwEhY8k8JW3mDNTgaiiTC2Z4WL/nW7EJQdPH1t4SO6R/3wvyKo/R+kD27jzFfvke6ZvDAn5LDDHZfaZ1OtNL0+s5DVZkXwdrLOq8Vd/wjOn7+dONctEJJbTXH/OY+09Iwb5fI4LV8gbRrF9TnTlkkOpA9j/zSensLJYyrzWujLTi6ArHUPgasTKO5xn4o0S2+czZLMAtoTamBF6t64nkV1B5f2SFdpU5oVQnpXGRATo3kvbdb2J687Owt88BhOh2/IJ21UXJCO9AfbESj+2z/568TvR5xUnTTW8KLrlRProSsFEfFoTYjMl1nmLXiFDEm4+inSRLXekHBZ+LVnpv1+x3IhILw97JwANN//VD9z7YJ/f0OkvH6zAowhHm/0yGRbXAkzN5QfchXtdhAajMczKsD9ZHIxz4m32EVEgUfiratfQPv+ze7mcTAAXpgcfe8VGWHc7vN3mX7sorPbqBthwnuwaL7+VejrWMLXyvMOfQVfLp9QIHGZTzwaWmH2nPGdCpnKhQALCLHUxrZYy3tcdp+6W78V294F50r8tRiOXh98acGyUGnHqe6ORsgX8H1onmNc1fXLg9NV1BZXDv2jMin/7GL/JjONHv5sOoCKxazvFd3424DfaVmdyeYj2BWQGgdlJOEkXb4xCFyj5Ih0xRX++3i0XtNxe4nKXMZvw/cOmxu74jp6gTQeh5C6B2WexNuKOUaWwgLPghZGbumXdz6/4s7kVO7LDk4E88djfqOyYWvMQAA=",
    "vooy": "data:image/svg+xml,%3Csvg%20fill=%22none%22%20height=%221024%22%20viewBox=%220%200%201024%201024%22%20width=%221024%22%20xmlns=%22http://www.w3.org/2000/svg%22%20%3E%20%3Ctitle%3Evooy%3C/title%3E%20%3Crect%20fill=%22%2330E4BC%22%20height=%221024%22%20rx=%22200%22%20width=%221024%22%20/%3E%20%3Cpath%20d=%22M841.899%20376.863C808.598%20313.978%20769.029%20301.745%20733.726%20295.134C677.979%20284.692%20637.991%20306.111%20617.432%20346.24C600.23%20379.83%20604.023%20418.881%20604.771%20425.02C608.591%20456.177%20615.669%20512.54%20617.076%20529.486C618.243%20543.599%20615.162%20557.498%20601.566%20560.073C584.025%20563.396%20572.637%20555.885%20567.054%20536.275C546.593%20464.436%20537.449%20406.835%20521.565%20355.239C465.871%20174.283%20183.102%20187.086%20166.132%20344.663C156.765%20431.666%20177.021%20535.946%20251.813%20630.798C391.64%20808.137%20597.007%20800.786%20597.007%20800.786C597.007%20800.786%20727.315%20811.594%20810.797%20679.508C882.055%20566.755%20862.662%20416.075%20841.907%20376.881V376.863H841.899Z%22%20fill=%22black%22%20/%3E%20%3C/svg%3E",
    "Click": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAMAAABEpIrGAAAAwFBMVEUAAADt7e3U1NT4+PjKysoUFBSFhYUoKChoaGinp6dFRUV2dnZZWVm5ubk3NzednZ0AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACVgomGAAAAQHRSTlP/////////////////////AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA++n6ggAAAONJREFUeNrFkluyhCAMBfMAlJfuf7djCErQmevnPVUKVppGUgC+BP4HYHmY2/gEjoJUXXb8zaBljAnAR/mYAXVTWKAl3IDuXj2cqTwA476y4AXc3D3ZbjG7Ne4CrNuHtc/S2YfZHZg3ne0KMNfTnWVtYY6qIm3UnsY/sRDE3Hxr7yRYObUCtzUV74A/2lQEzNoECZE9Vjy3Vx+1wNy5MpqATwD8OG3qdYIf2V8AT/Q3sOILUF8MGw2gbF+AgO4CkFzMab4K3hmDzBHDBJQhIJCXozoBkWgGjtjbuNATwGIvq9mBPqdZBjgbO1+ZAAAAAElFTkSuQmCC",
    "Kydanet": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAMAAABEpIrGAAAAwFBMVEUJDSH9/f0BAxUNEiVkZnLZ2dx1d4Gwsbe+vsOUlZ3Gx8uJi5Soqa9CRFGYmaFUV2QCJJcUZvMlKDnm5ugFF04MR9IxNEMOEB4KJXMCMbUGO8IPRqgEHXACKqwLTOZwcn0AH4kdIDIRIkQSN3sOOYI0Mjw+QE9OUV6/wMXd3eAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACzjIlQAAAAQHRSTlP///////////////////////////////////////////////////////8AAAAAAAAAAAAAAAAAAAAAAAAAAAAA4mF9dgAAAS5JREFUeNp1k1dyxSAMRUFyiQH37tfSy/43GARMBjvy/WKkw0USIEQkDBK8ECFIsIhNd0lhcpOVAMjlJyODVM2YQCYjGXvOYb+m+I/RulK0yuGQT2wwrX2ZJSF6Vwd0dDKCbxSAqpkiwh3QY4iQifWodhaplA8XsNuzqoMvtyHq0Fq+gM9bewVod5R/Fgi1C9JK5FStICyJgIT6QrtA16MdZSFl9g8I+f4DkAegS8m/G155B5h6N41L275BxQHf7hKW+3gfeQcqoIJlW9dVsMCndETTNNeTIksiChjwrAtPaJhPgPcLBoIHbHutCAQDGDFu27jQtdCsuTk0t+Y2zI6oWQCvzwPQ1SotTi4LZ//ifJGPPSDTnfq9Qy0ZJfGj1OrpIFVh/DWAE/fxY/nML1kkDxlCfwRZAAAAAElFTkSuQmCC",
    "Pine Computer": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAMAAABEpIrGAAAAwFBMVEXu7un08+/h4t0UGRa3uLQu15EuMy9Z3aXL69oe1oqFh4Ta7OAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABzwWXCAAAAQHRSTlP///////////////8AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAyD0KzQAAAH9JREFUeNrdktEOgCAIRUVAKP//fzNq1SLD17oPjM2D4JWUfiVY5dKL8iqXnvW5IGJJrRCSpRluAM5EtAEtmdEDdJ2BHoHt0OIDUMiuV7U2dJ9hx6owS4WODy3IxDzJ0ckxyiaFnpmvwEiLtyHDZw4YFVsdfVbw3eHCDKzcp7UAE3oC8R40SHcAAAAASUVORK5CYII=",
    "Hyv": "data:image/svg+xml,%3Csvg%20width=%2248%22%20height=%2248%22%20viewBox=%220%200%2048%2048%22%20fill=%22none%22%20xmlns=%22http://www.w3.org/2000/svg%22%3E%20%3Ccircle%20cx=%2224%22%20cy=%2224%22%20r=%2224%22%20fill=%22%23FFFFFF%22/%3E%20%3Cg%20transform=%22translate(11.75%2011.51)%20scale(0.01710)%22%3E%3Cg%20transform=%22translate(-92.0%201443.0)%20scale(1%20-1)%22%3E%3Cpath%20transform=%22translate(0.0%200)%22%20fill=%22%2311110F%22%20d=%22M92%200L92%201443L443%201443L443%20893L450%20893Q491%20999%20575%201055Q659%201111%20782%201111Q901%201111%20985%201060.5Q1069%201010%201114%20916Q1159%20822%201159%20691L1159%200L808%200L808%20616Q808%20714%20761.5%20769.5Q715%20825%20627%20825Q571%20825%20529.5%20798.5Q488%20772%20465.5%20725Q443%20678%20443%20617L443%200Z%22/%3E%3Cpath%20transform=%22translate(1078.9%200)%22%20fill=%22%23B84339%22%20d=%22M260%20-18Q182%20-18%20128%2036Q74%2090%2074%20168Q74%20246%20128%20300Q182%20354%20260%20354Q338%20354%20392%20300Q446%20246%20446%20168Q446%2090%20392%2036Q338%20-18%20260%20-18Z%22/%3E%3C/g%3E%3C/g%3E%20%3C/svg%3E",
    "Cue": "data:image/webp;base64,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",
    "Claude": "data:image/webp;base64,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",
    "Naver Bird": "data:image/webp;base64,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",
    "Momo AI": "data:image/webp;base64,UklGRoADAABXRUJQVlA4WAoAAAAQAAAALwAALwAAQUxQSMEAAAABcNxIttSM/g8CyACRAyItRCrgICynQgpez7v93xvvy1x9iQiDSdskbCe0vQFABKp2Om52Z3N+odt5txmnbQVE4OmKfkuB26FAfLpmTiYz/wU3S+S8QURAvefFFc8v3NcIIV8xUWTiKguY8EKZF05QHs11uB3LjolCE7uZa/HZSFfiHDdqNjuK3Z3VnE2NuRrn30uXnz5n9Dmmz0l9DutzXt8j+p7S96C+Z0Om7fE86HeCfIc875xBs3P6AhGQ7ygAAFZQOCCYAgAAMAwAnQEqMAAwAD49GotDoiGhE5W0IAPEoAwrMmBx+su1hgNtzdqu8nz4JpVVBO+nMSqnux2jckMvvm38g+kv+x+eepBSTjdP3ibG/ynFMh2vjl9EyxAv0n+18OBQjZbHmDGERSKrdj+xAAD+//6UI3kysBQNGcI77dW6Tm/jWxmh+FYbQLDKa+bAlWLwyWjukGycHyXBJF0Y53YRVn9mj8NqZNPGDUpN8bAjPinKphg/2kKS5IeTfvav/HrZBX8Xn8aUNnbuM3FBbc8vz6+1SnRBosVYj2pTCK3tuQg5/gYT0zRG/Jksz5pIo2BnVd4ZiH2/I0Vnx6Yyt2YF9vOgNhvYH50DgKxtKS/nnpiKHL8GblS5ncVokJAw+fRolDT4iSlGncullkg3+EmbXm/zyulrJvyMonpKZWj8/smj4MP6CGCO2wJpF/MX/RrOhQYuBGy55Bu0SsEW9n2DFMOg8tzkHzvUDqV/0mZ1uSoJujTS8A0p/8tlIEj+oHSY9ZPqKPf+2df0wPmwZ+dsou8HcttMl3fhDrKoq00Ov967P+vGfL4685/Fs+7WB2WSq/E1iBSmz0mcTp2HkEU6puyHi0xMEl2y/TN5xAM3OBtdFofR6YW9+L8rNlSnufu1/yOvb7AV7gHTfVq0am9CvKVagRQ+EyullI8vWIq6n6+PjswkP5XO+3UkfoAIaK4fOEQC6Shvg6hwE0mAZyDwXREfuosBGJ0LG+pOsASu9gZW6c2HvkJd6d9ME69SW4VpQF/Sz6fJuWd4pj+N+wHoE7myQTuA2qXfzkCDQ/GCv18KVarARDy+spc9ryu9dPPXngtGi35JFfGMcPKLffaABjAVtdYV5XWIQvrlft/z7/eFcQDQ1QZT5FQAAA==",
    "Hark": "data:image/webp;base64,UklGRlICAABXRUJQVlA4WAoAAAAQAAAALwAALwAAQUxQSN4BAAABoENtmyHb+v6/6tjnRLZt21ZkK7PtE53QtjLbvrYZ2VZV9ReMujfTiJgAFIMFmrcEgMlLBi1edIPNOyoV3+Wfo2Hzihi5zv/oh8PmDTE4TscQ/dkOmhfEYDcdSc9PK6kkp4L9dEx1PA6TmEXJs3RM7zgIJiGL6g/pmNHzdaOJqKLXl3TM0nMcTHxigZWOnllFD6CxGaDFbTIw+8g1g8YiRlB23Z90EXN0XAEbg1hAJr9PeubseROaixgDlJj4Eukj5h74TTlIFqLWAKi15F3SB8YbWkBTxFirAFBtwrlfSR8Yc+AQmJS05TstvPg9SR8Yu+dkWEBQY9qm06/8QJLeR0zQcV66Ogt2Xf3wj7yTsWqftXd/J+lCEpPTibVGAKDW9Kt/kz7EFTgYJiWtGKsAGm38jPQhHoZm0CxSxShQbs7bpI9iCPyqLCQHAGqBEvO/IH1untehiFMMUHnnf3Q5OS6FjQUQC3R4yhByiP5vDI0JEAvdQvqsfHQHigRVMPRruqw4CiYJiEW9V+gyeb6iioQtyl2my+DYFyYpKPQEXRrHwzBIXhXH6Eh6flReJQ9AFBfoGPh7SyjypGiJB/yP/wyEQR5VVP2Evw2GRZ416PCiAyzysABQ5GmBojgJVlA4IE4AAACwBACdASowADAAPjEShkMiIQ8ffBABglpABUgAQi9K1ARuKF24zm/w5XedPEoAAP7+fMd/+oM4f/yTiV/liT3/pTSv/r1IHP/+TKgAAAA=",
    "Crack": "data:image/webp;base64,UklGRuwBAABXRUJQVlA4IOABAACwDACdASowADAAPj0ai0OiIaETlbQgA8S2AFiSoL8A/EDpzmEdL/Jb8burB3CIRWoD9XPXb52DrAPQA8r72NP2g/Zz2lniwVcrO9mmqTay+Taw4Vu4M5XkPZefP617F+gRViZzN21ExmuYSJfsAAD+nEmvxnf9IPn+/4mPaXxxH8zz6zGDNJmW/ljaDDcYnnJHkP3kP38HOwUZyiVJW+LaL0wN742uvUv3QhlRDRi7e8QXHzgp4ueC7PJ+J/vop2Rubn27v3VnRhdftyiLgitYH5/Oq4vS25ir2PNKRfxUvYT5HW0mi3b6Krtze4Df5ejeDzkCYO8zlR40ZLz0ein8GVjDiKYPTqRYobyTUubP+67P5O7ExBF7GPv6vPmLGx/a1cZxKhRNp7cc+n3/5E/0cmROedyGOND1tI5n+94gobAFmlrAFq8iQWiFCz0n/rZcdIjyJihzQwAU2LgCGfcrgeKviyYjrpXJ0aVtps6QlZ2PVmlTruzBBv9o0rfK70r4jVeBf+9eP/BA/0iRBnrR47pXCLo4rzI9J9+9dnPVeHY2Gu81iSpkDvgM705xjYblb9TSN88ztU0/5+pY+bD5GfjnukT+dJ+aRUeYQFj/sp3K/3+Z2G5/84GxhChAAAA=",
    "Aside": "data:image/webp;base64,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",
    "Pally": "data:image/webp;base64,UklGRgYDAABXRUJQVlA4WAoAAAAQAAAAPwAAPwAAQUxQSIwAAAABcFRbexN9sJqugWIjfrIDH0RE9BAPU/bNAr2+/ZyIQNC2bWKdw3oImrgZWze7qa25aUFW3Zud3V0+V1S+G8C7jCYdfAPxh1GxbzA+HioaUCEp+ZH9Esk1KKfri+11NQ3MWDob6ELz90/AH38383c7vxvw3cLvJny38bsR3638bp6Ru/13e5VpBP83EFZQOCBUAgAAcA4AnQEqQABAAD5VIo5FI6IhFA3+qDgFRLSAC24WTH1zk1D278HuAWHfXQd5r/Hd8eWBySP+z5PvoP/q+4T+qP/K4EBEby+Yh8zYtm4X8ROfwv5c0k8UBVnjk4bSJnfOocU8BtFkAwMomNTrvVHdN/Slv5EB2VB3nQLyAAD+/gc+/+i99/+37f4lzGfgXYsJdOAmm5Hh2A/6dL+LnQoq67s4JD9zGLVs347elMuvvHJ9/pfYw57/aNf4SSqscQgKX/R//3jfSgutPxKtB6+0TGz0sgBC/XvtW115cWCWv9DTp2a2TDFY45p1EMk46mg4SRHD46rcFPxbhd9PNdE0/W1fI84aIi2TgN/jDH4suU3YftNNRpz9SkzvWAx6f+iN5yB3gcbpe8INsZQ19e9C/HBphIeydmTltf+kUYKRyCiz0xfdvIpIcdEpD+HVFNzaSZHXgsSRvDced/criptnp/A6VqczNDbFBAo3WkBQ2Ycpk4pgz4MtMoGCsBuwbnhCHg8l/fUr6gyttU9/z7z7130J7MS8bFfLk3pgzN2Spn/8Ujtoux2xl6ercVdNUhf4xfwRHhigbtaO+xvgu+yrLLGsIwxp9AK71HRSQftvnAv4dpRsuzc5VK1pRhgDxmtv+7COaXVaGetcy0vsOOkmjWibCZH6x5f5y/SKGeCA9CRvqEEV5FNKf8y1xB/0HXqiuYp/PyLuGSwYSINzBZzpxTL/KGXYt3g2QUJuVAb8U4tBDyVCrodcUg4jlj//Lk8Xa/cPhMo1iFkd/1pa/ex2VGJoAAA=",
    "Airbot": "data:image/webp;base64,UklGRmoCAABXRUJQVlA4IF4CAACQDgCdASpAAEAAPlUmjkUjoiEUBgA4BUS2AF6KCb9T5HzVKZ/XPwdh6P7T7gO0B4ie4A/Y/qLegB/UP7n1gHoAeWb7IP7KftV7TB2gDu5VAv2GW9AYa9sD02u8RC52c0ytm/KLL7gxKh8TotHR1AeBtF13SnxxViwakXoz4AD+7LOJ5Qw0V/E+5z3v/uBmBkr/+0s/6ln/UsscrxZLgP9btAt9eP8vJCp2OpOKqmcowFbuoPJwldyl9aqlT09x2C4M5Y78T3eaaHdfZiS6MpqMsNgKPHZL1hR1adJtfnWUsSW62Lb+KePIdIXLn+HXIhgJqA1NbK24ddvv/eu+zUjF75sjbq98j6F70f0/dnVye7WgB4bcUh9FKTVV4EP4wwJy7iNpFTmYzATxDbKQ6RnSraeStufAoAEN3PUG/FXET5HbaHrBiRrbEuIgBv8vgTouAoab3TES80oR0Fp/9KTEPMbv5xr/M5V2X99WYntL9wSEW4Eg5ADSov2QiP7IdX99IbJFzOiVihwBMX95/42527YUTLvClNjFUzqE9nR/pjBRniKWzNuJQR5IQpsTluN6GVj1rm3RTLFL+ZjDW4KzPwe4dgSuc1c3grxmuFG+68J72LBRb3uXmQVJqg0yr8NIiBHoNp8U4Mx3RGaemhqmzICE7G/6IPZw/jT1thyl4vThJ5owg8iEDNSsBKbopy2ZqbBBz59Ng6xPUoNw90hEq1VxnMfztk1i98YGYXJNe1t1BygTdc1JJHSMs/Uhc8PYb9hccl3Y+ADmkvtE6KxJVsjkC0HUH0KXoIvMuAA=",
    "Theoma": "data:image/webp;base64,UklGRiYDAABXRUJQVlA4IBoDAADQEACdASpAAEAAPlUkjkSjoiEVDM7kOAVEtQBgirEcb/h+KDk4kcnAfkneAeYD9kv2A96T0AecZ/ZusA9ADyzvY48lXVzZ9DIP7rwgtGfEBpR8Zvn3Z1Poj2Bv1VRXJENFB8OQznqVC3iNQ30FUeBZcJdU5k4bv+vzdBPqNWrSmH5D6s+/SrYm2FH7PkZYAAD+9Sdf9wcf3Bx/cHH1PP5SvjduyqFYs7LRIhEzGIu5kpfTT/fMF3HkZOeH6Gst3yjTIz1Ok138xBFoLQ9bituqGGIlECSFyuE8vXzdFnDl9kaBK/pkdvf/xc7r8ybab9zjtsWwiqb695t0WbXa8Ti+afMRhyD9sSexewoPwfz367wAPwAAyVxOVRSf0T/CDGz9glXiuYiwFTDMn7dYt7KBq/acV3YhHxR22JOfN6ox8dQPp+tHKMkHeY1SEhK/LQ7urXWHKf0Enm9OmIj6xt3b9wmFRhmoCNrdx6xD9Kenqb/1Zcw0ApHwphAB7ON40JUwl/EBfz0ROmNVXvWg0aKTACTKv8bVVGM/TNoW0Jbb5arVNDf/xs4iN121zA7mB4HWKu4i+9JiibaKFkeFznZDEdTko6+iAh8UMA/MFPrUlFycfYVJ8HrPfZ+Fq5+JQbDZQDRUhLydiTJICw7PlF6MatbnZ19O8lHhJIeLzilTiCYlnsaPch1SqhWOZh9Jm/WjytCrKEawjQRm/TE8pEd6ldoJ5/bMJetFZ+7VwabkqfO1N9P785SYdWy2XQYzEWv1S09SJA/zicgWdHx5QWpCryrfvg5Wgd6EKPfxjhC+YW6/X2/qf+/XJJRkY7olLABbOFMKKLfLj4WoCFglTqz/c1/oOV/5NHl35u+FkDgTYmLAsZ+Jz3sr9/783/k/JQtEMv15S+vafW2nxIr1Qpket0TO5U6xMW1oakedGAmdvhC79ebDd+TBnek4mhMU4iQ6QRNpSNDaWk0MCGC0NRtiI4BgvZDPXiqYM+QswSKYxHgBCCLfwF34uLfgBj+FL1EloCMCTq58aIouddnXtfmq0hymdhxmmAAAAA==",
    "Fellou": "data:image/webp;base64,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",
  };
  /* v52: 자동 승격·기타 서비스 아이콘은 원격 파비콘(https)일 수 있고, 실패(404·네트워크·빈 이미지) 시
     ICON_BADGE 의 컬러 이니셜 SVG data URI 로 1회만 전환한다(onerror=null → 무한 루프 없음). */
  var ICON_BADGE = {};
  var ICON_DOMAIN = {};
  function iconImg(k, size) {
    var im = document.createElement('img');
    im.className = 'sico';
    im.alt = '';
    im.setAttribute('aria-hidden', 'true');
    im.width = size; im.height = size;
    var src = ICONS[k] || '';
    var fb = ICON_BADGE[k] || promoBadge(k);
    var fell = false;
    function useFallback() {
      if (fell) return;
      fell = true;
      im.onerror = null; im.onload = null;
      im.dataset.fb = '1';
      im.src = fb;
    }
    var remote = /^https:\/\//i.test(src);
    /* v53: Google s2 파비콘이 실제 로고 없이 기본 16×16 지구본(자리표시자)을 반환하면(예: superbot.jp) 즉시 이니셜 SVG 로 대체 */
    var gfav = /^https:\/\/www\.google\.com\/s2\/favicons/i.test(src);
    var badImg = function () { return im.naturalWidth === 0 || (gfav && im.naturalWidth <= 16); };
    if (remote) {
      im.onerror = useFallback;
      im.onload = function () { if (badImg()) useFallback(); };
      im.src = src;
      /* 캐시된 빈 이미지·기본 16px 지구본: 이미 complete 인데 조건에 맞으면 즉시 fallback */
      if (im.complete && badImg()) useFallback();
    } else if (src) {
      im.src = src;
    } else {
      im.dataset.fb = '1';
      im.src = fb;
    }
    return im;
  }
  var T0 = Date.now();

  var D = {"ko":{"title":"AI 초대코드 보드 — 뮤즈·피클·키링·부이 | 도미니온","desc":"도미니온(도미니온AI·DOMINION)의 메타 뮤즈·피클·키링·부이·인스팅트·클릭 초대제 AI 에이전트 초대코드 공유 보드.","nav.codes":"초대코드","nav.prices":"중고 시세","nav.trends":"AI 트렌드","nav.tips":"팁/정보","brand.home":"DOMINION 홈","h1":"AI 초대코드 · 레퍼럴 보드","sub":"초대제(invite-only) AI 에이전트의 초대코드와 초대 링크를 로그인 없이 올리고, 바로 복사해서 쓰세요.","tabs.all":"전체","tabs.custom":"기타 / 직접 추가","tabs.other":"기타","more":"더 보기 ({n}개)","more.left":"남은 {n}개","loading":"불러오는 중…","empty.t":"아직 등록된 코드가 없습니다.","empty.t.filter":"이 서비스에는 아직 코드가 없습니다.","empty.s":"첫 번째 코드를 등록해 보세요. 로그인은 필요 없습니다.","empty.s2":"아래에서 서비스를 골라 바로 등록할 수 있습니다.","empty.srch":"검색 결과가 없습니다.","empty.srch.s":"다른 검색어로 찾아보세요.","reg.t":"코드 등록하기","reg.service":"서비스","reg.custom":"직접 입력","reg.codename":"AI 서비스 이름","reg.codename.ph":"예: Claude, Gemini, Poe","reg.code":"초대코드 또는 초대링크","reg.code.ph":"붙여넣기 · 예: HZIVTM","reg.benefit":"혜택 설명","reg.benefit.ph":"예: 양쪽 10억 토큰 / 7일 무료 / $10 크레딧","reg.rem":"남은 횟수","reg.nick":"닉네임","reg.nick.ph":"예: 토큰나눔","reg.submit":"등록하기","foot.note":"등록된 코드는 누구나 볼 수 있습니다. 유효하지 않은 코드는 ‘사용함·만료 신고’로 내려갑니다.","foot.terms":"이용약관","foot.privacy":"개인정보처리방침","foot.company":"상호","foot.bizno":"사업자등록번호","foot.contact":"문의","card.copy":"복사","card.copied":"복사됨 ✓","card.open":"링크 열기 ↗","card.used":"사용함","card.report":"만료 신고","card.left":"잔여 {n}회","card.unknown":"잔여 미상","card.usedn":"사용 {n}","card.gone":"소진","card.anon":"익명","card.dead":"만료 처리됨","card.repx":"만료 신고 {n}회","rvp.codes":"{n}개","verified":"✓ 검증됨","toast.copied":"복사했습니다","toast.used":"사용 표시를 남겼습니다","toast.reported":"만료 신고가 접수되었습니다 · 24시간 후 자동 삭제됩니다","toast.posted":"등록했습니다","err.code":"코드를 입력하세요.","err.svc":"서비스를 입력하세요.","err.load":"목록을 불러오지 못했습니다. 잠시 후 다시 시도해 주세요.","err.retry":"다시 시도","err.generic":"실패했습니다. 잠시 후 다시 시도하세요.","err.dupe":"이미 등록된 코드입니다.","err.rate":"잠시 후 다시 시도하세요.","err.format":"형식이 맞지 않습니다","err.ogInvalid":"유효한 초대 페이지 미리보기(OG)를 확인할 수 없는 링크입니다","ago.now":"방금 전","ago.min":"{n}분 전","ago.hour":"{n}시간 전","ago.day":"{n}일 전","rvp.t":"AI 비서 순위","rvp.legend":"상위 {n}개 · 코드 많은 순","rvp.loading":"불러오는 중…","fmt.Meta Muse":"붙여넣기 · 예: HZIVTM","fmt.Pickle":"붙여넣기 · 예: pickle.com/i/...","fmt.Instinct":"붙여넣기 · 예: app.instinct.com/invite?t=...","fmt.Keyring":"붙여넣기 · 예: keyringapp.ai/invite?i=...","fmt.Click":"붙여넣기 · 예: app.clickapp.io/invite/...","fmt.Hyv":"붙여넣기 · 예: app.hyv.me/waitlist?ref=...","fmt.Cue":"붙여넣기 · 예: AB12C","fmt.Claude":"붙여넣기 · 예: claude.ai/referral/...","fmt.Naver Bird":"붙여넣기 · 예: bird.naver.com/invite/BIRD-...","fmt.Momo AI":"붙여넣기 · 예: usemomo.ai/kr/i/...","fmt.Hark":"붙여넣기 · 예: hark.com/r/...","fmt.Crack":"붙여넣기 · 예: AB12CD34","fmt.vooy":"붙여넣기 · 예: VY-XXXX-XXXX","fmt.__other":"붙여넣기 · 예: ABC1234 / https://...","aria.lang":"언어","aria.filter":"서비스 필터","aria.sort":"정렬","nav.download":"다운로드","nav.home":"홈","meta.checked":"마지막 확인","meta.updated":"갱신","meta.total":"총","data.src":"데이터 출처","data.rawjson":"원본 JSON","p.title":"중고 시세 — Mac Studio · Mac mini · GPU · RAM · 미니PC | DOMINION","p.desc":"맥 스튜디오·맥 미니·맥북, 그래픽카드(RTX 3090·4090·5090), DDR4·DDR5 램, CPU, 미니PC 중고 시세를 한눈에. 판매중 매물과 시세표를 출처 링크·확인 시각과 함께 보여줍니다.","p.chip":"중고 시세 · 판매중 매물 기준","p.h1":"중고 시세","p.sub":"맥 스튜디오·맥 미니·맥북, 그래픽카드·램·CPU, 미니PC까지 한 화면에. 모델별 중앙값과 범위만 먼저 보여주고, 매물 링크는 원할 때만 펼쳐서 봅니다.","p.glanceAria":"주요 시세","p.catAria":"카테고리","p.miniPc":"미니PC","p.qph":"모델명·용량 검색 (예: 3090, 32GB, HX 370)","p.memAria":"메모리 용량","p.memAll":"메모리 전체","p.sortDefault":"기본 순서","p.sortLow":"가격 낮은 순","p.sortHigh":"가격 높은 순","p.sortMany":"매물 많은 순","p.count":"{a}개 모델 · 매물 {b}건","p.groupCount":"{n}개 모델","p.noStat":"시세 없음","p.noListings":"판매중 매물 없음","p.alt":"다른 시세","p.listToggle":"매물 {n}건","p.sampleN":"{n}건","p.none":"조건에 맞는 시세가 없습니다. 검색어나 필터를 바꿔 보세요.","p.glanceNone":"표본 없음","p.refreshNote":"갱신 주기: 매일 아침·밤 확인 후 반영. 매물은 판매자가 내리거나 판매완료로 바꾸면 사라지므로, 거래 전에는 원문 링크에서 상태를 다시 확인하세요.","p.err":"시세 데이터를 불러오지 못했습니다","p.errHint":"잠시 후 새로고침하거나 원본 JSON을 확인하세요.","t.title":"오늘의 AI 트렌드 — 신모델 · 오픈웨이트 · GitHub 급상승 | DOMINION","t.desc":"오늘의 AI 트렌드 레이더. 프론티어·오픈웨이트 신모델과 AI 툴, GitHub 급상승 프로젝트를 오늘의 픽과 분야별 보드로 한눈에. 12시간마다 새 소식을 누적 반영하며, 기존 항목은 지워지지 않고 전체 목록으로 이어집니다.","t.eyebrow":"누적 전체 · 확인 구간","t.h1":"오늘의 AI 트렌드","t.sub":"새로 나온 프론티어·오픈웨이트 모델, GitHub에서 급상승한 AI 툴만 굵직하게. 오늘의 픽에서 흐름을 잡고, 분야별 보드에서 원문으로 넘어갑니다.","t.kpiAria":"요약","t.kpiAll":"총 {n}건","t.kpiModels":"신모델 {n}건","t.kpiTools":"급상승 툴·레포 {n}건","t.kpiUpdated":"마지막 업데이트 {d} KST","t.kpiCron":"12시간 주기 자동 갱신","t.picksH":"오늘의 픽","t.picksHint":"가장 최근 3건","t.picksAria":"오늘의 픽","t.sec1":"프론티어 & 오픈웨이트 신모델","t.sec2":"GitHub 급상승 & AI 툴","t.panelModels":"신모델","t.panelNewest":"최신 공개순","t.panelTools":"급상승 레포 · 툴","t.panelToolsD":"최신순","t.n":"{n}건","t.emptyModels":"최근 확인된 신모델이 없습니다.","t.emptyTools":"최근 확인된 툴·레포가 없습니다.","t.original":"원문","t.catFrontier":"프론티어","t.catOpen":"오픈웨이트","t.catTool":"AI 툴","t.catGithub":"GitHub 급상승","t.refreshNote":"갱신 주기: 12시간마다 새 소식을 누적 반영합니다. 기존 항목은 지워지지 않고 전체 목록으로 이어집니다.","t.err":"AI 트렌드 데이터를 불러오지 못했습니다","tips.title":"팁/정보 — AI 실사용 가이드 모음 | DOMINION","tips.desc":"AI 도구를 직접 써 보고 확인한 것만 짧게 정리한 팁/정보 목록입니다. 메타 뮤즈 초대코드로 양쪽 10억 토큰 받는 법과 기존 페북·인스타에서 막힐 때 뚫는 법부터.","tips.h1":"팁/정보","tips.sub":"직접 써 보고 확인한 AI 도구 가이드만 모았습니다.","tips.list":"글 목록","tips.postTitle":"메타 뮤즈 기존 페북·인스타 막힘 우회법 & 초대코드","tips.postSum":"“Muse은(는) 일부 사용자에게만 제공됩니다”로 막힐 때 새 이메일로 뚫는 연령 확인 경로와, 가입 후 48시간 안에 <b>HZIVTM</b>을 넣어 양쪽 10억 토큰을 받는 방법을 정리했습니다.","tips.tagTokens":"10억 토큰","tips.tagTime":"48시간","tips.go":"가이드 보기 →","tips.note":"새 글은 직접 써 보고 확인한 뒤에 하나씩 올립니다.","muse.crumb":"← 팁/정보 목록","muse.partial":"이 가이드의 본문은 한국어·영어·일본어·중국어로 제공되며, 그 밖의 언어에서는 영어로 표시됩니다.","muse.navList":"팁/정보 목록","muse.navJoin":"muse.ai 가입 ↗","terms.title":"이용약관 — DOMINION","terms.desc":"도미니온이 운영하는 dominionai.kr 웹사이트와 오픈소스 데스크톱 애플리케이션 DOMINION의 이용 조건을 정한 약관입니다.","terms.h1":"이용약관","terms.meta":"시행일 2026년 11월 19일 · 버전 1.0","legal.notice":"정본은 한국어 원문입니다. 아래 조항 본문은 한국어로 표시되고, 이 화면에서는 제목과 안내 문구만 번역됩니다.","legal.toc":"목차","legal.biz":"사업자 정보","legal.related":"관련 문서","terms.foot":"부칙 — 이 약관은 2026년 11월 19일부터 시행합니다.","privacy.title":"개인정보처리방침 — DOMINION","privacy.desc":"도미니온이 dominionai.kr 웹사이트와 DOMINION 데스크톱 앱에서 처리하는 정보와 보유·파기 기준, 이용자의 권리를 정리한 개인정보처리방침입니다.","privacy.h1":"개인정보처리방침","privacy.meta":"시행일 2026년 11월 19일 · 버전 1.0","dl.title":"다운로드 — DOMINION · 내 모델로 실행하는 로컬 AI 에이전트 워크스페이스","dl.desc":"클라우드 API 키나 로컬 모델을 연결해, Rust 실행 엔진 위에서 도구를 쓰는 AI 에이전트와 멀티 에이전트 대화방을 운영하는 오픈소스 데스크톱 워크스페이스입니다. Windows·macOS 빌드를 내려받으세요.","dl.chip":"개발자 프리뷰 · MIT 오픈소스 · Windows / macOS","dl.tagline":"내 모델로, 내 PC에서, 내 워크플로를.","dl.lead":"클라우드 API 키나 로컬 모델을 직접 연결하고, Rust 실행 엔진 위에서 도구를 쓰는 AI 에이전트와 멀티 에이전트 대화방을 운영하는 오픈소스 데스크톱 워크스페이스입니다.","dl.btnWin":"Windows용 다운로드","dl.btnWinSub":".exe 설치 파일","dl.btnMac":"macOS용 다운로드","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"최신 릴리스","dl.allReleases":"모든 릴리스 ↗","dl.figcap":"여러 에이전트가 한 공간에서 대화하고 협업하는 그룹 대화방 화면 · 개발 중인 UI 캡처","dl.h2feat":"무엇을 할 수 있나요","dl.leadfeat":"DOMINION은 모델이 아니라, 내가 고른 모델로 일을 수행하는 에이전트 도구입니다.","dl.c1t":"모델 선택 · BYOK","dl.c1p":"내가 보유한 모델 API 키를 등록하고 제공자와 모델을 고릅니다. API 사용료는 해당 제공자 정책을 따릅니다.","dl.c2t":"로컬 모델","dl.c2p":"GGUF/llama.cpp, Ollama 같은 로컬 추론 경로를 연결합니다. macOS에서는 MLX 경로도 사용할 수 있습니다.","dl.c3t":"에이전트","dl.c3p":"에이전트마다 지시사항, 모델, 기억을 분리해 두고 각자 맡은 작업을 수행하게 합니다.","dl.c4t":"실제 도구 실행","dl.c4p":"파일·셸·HTTP·검색·MCP 도구를 호출하고, 승인과 취소, 실행 증거를 함께 관리합니다.","dl.c5t":"멀티 에이전트","dl.c5p":"공용 기록을 읽는 그룹 대화, 순번 발언, 멘션, 다단계 워크플로를 구성할 수 있습니다.","dl.c6t":"로컬 기억","dl.c6p":"대화·도구 결과·사용자 정정을 SQLite에 로컬로 기록하고 다음 작업에 다시 활용합니다.","dl.c7t":"외부 채널","dl.c7p":"Telegram·Discord용 Rust 연결 드라이버가 있습니다. 현재는 봇 토큰 등 수동 설정이 필요합니다.","dl.c8t":"오픈소스","dl.c8p":"MIT 라이선스로 공개된 Rust 엔진과 React UI 구조를 직접 읽고 확장할 수 있습니다.","dl.h2dl":"다운로드","dl.leaddl":"최신 릴리스의 설치 파일입니다. 아래 버튼은 항상 최신 릴리스의 자산으로 연결됩니다.","dl.recommended":"권장","dl.m1":"M1 이상","dl.reqWin":"Windows 64비트(x64) 빌드","dl.reqMac":"Apple Silicon(M1 이상) 빌드","dl.note1":"<strong>설치 전에.</strong> 현재 빌드는 코드 서명이 없어 macOS Gatekeeper나 Windows SmartScreen에서 한 번 더 확인을 요구할 수 있습니다. 릴리스 노트의 안내를 따라 주세요.","dl.note2":"<strong>소스로 실행하려면.</strong> Git, Rust stable/Cargo, Node.js 24.12+, OS별 빌드 도구가 필요합니다. <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">설치와 첫 사용 문서 ↗</a>","dl.h2status":"지금 단계","dl.status":"DOMINION은 기능 수보다 실제 작업 성공률과 안정적인 실행 경험을 개선해 가는 <strong>개발자 프리뷰</strong>입니다. OS·모델·채널 조합에 따라 동작 차이가 있고, 일부 검증은 모의 모델 기반입니다. 빌드와 테스트 결과는 <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a>에서 커밋별로 확인할 수 있습니다.","p.krw":"{n}원","privacy.foot":"부칙 — 이 방침은 2026년 11월 19일부터 시행합니다.","muse.title":"메타 뮤즈 초대코드 HZIVTM — 10억 토큰 받는 법 · “일부 사용자에게만 제공됩니다” 해결 | DOMINION","muse.desc":"메타 뮤즈 초대코드 HZIVTM으로 나와 코드 주인 양쪽이 10억 토큰을 받는 방법과, 기존 페북·인스타 계정으로 “일부 사용자에게만 제공됩니다”가 뜰 때 새 이메일로 뚫는 순서를 정리했습니다.","rec.of.bolt":"Bolt — 추천 링크로 결제하면 첫 3개월 20% 할인","rec.of.replit":"Replit — 추천 링크로 가입하고 결제하면 양쪽에 $20 크레딧","rec.of.higgsfield":"Higgsfield — 링크로 들어가면 3시간 동안 최대 50% 할인","rec.of.certifier":"Certifier — 추천 링크로 가입하면 첫해 추가 10% 할인","rec.of.crush":"Crush — 프로모 코드 DOMINION으로 10% 할인","rec.of.crosslist":"Crosslist — 추천 링크로 첫 달 15% 할인, 결제할 때 자동 적용 (미국·영국·캐나다·호주만 서비스)","rec.of.teable":"Teable — 프로모 코드 DOMINION으로 첫 결제 10% 할인","rec.of.godmode":"Godmode — 추천 링크로 방문하면 10% 할인 자동 적용","toast.repdup":"이미 이 코드를 신고했습니다","toast.repdel":"만료 신고가 접수되어 목록에서 삭제했습니다","err.rem":"남은 횟수를 1 이상 입력해 주세요","err.req":"필수 항목을 모두 입력해 주세요","err.rate24":"등록은 IP당 24시간에 1번만 가능합니다. 24시간이 지난 뒤 다시 올려 주세요.","rec.of.hellotax":"hellotax — 추천 링크로 가입하면 첫해 10% 할인","rec.of.headshot":"Headshot Generator AI — 체크아웃에서 프로모 코드 DOMINION으로 10% 할인 (추천 링크 가입 시 무료 크레딧 5개 추가)","rec.of.bluemoon":"Blue Moon AI — 추천 링크로 첫 구독 시 25 보너스 크레딧","rec.of.protectmymail":"ProtectMyMail — 추천 링크로 방문하면 4주 무료 (이후 월 $5)","rec.of.dynal":"Dynal.AI — 프로모 코드 DOMINION으로 첫 결제 20% 할인","rec.of.aiwriter":"aiWriter.ai — 추천 링크로 가입하면 첫 12개월 30% 할인","aiv.t":"AI 에이전트 방문 수","aiv.legend":"12/15~ 누적","aiv.loading":"불러오는 중…","aiv.total":"총 AI 방문","aiv.codes":"등록된 초대코드","b.title":"다른 보드 모음 — 다중 서비스 AI 초대코드 보드 22곳 | DOMINION","b.desc":"dominionai.kr처럼 여러 AI 에이전트의 초대코드를 함께 모아 둔 다른 보드 22곳(한국 14 · 해외 8)을 정리했습니다.","b.h1":"다른 보드 모음","b.sub":"여러 AI 에이전트의 초대코드를 함께 모아 둔 다른 보드들입니다. 한국 14곳 · 해외 8곳.","b.back":"← 메인 보드로","b.kr":"한국 보드","b.global":"해외 보드","b.count":"총 {n}곳","b.note":"외부 사이트는 각 운영자가 관리하며, 사정에 따라 주소가 바뀌거나 닫힐 수 있습니다. dominionai.kr과 운영은 무관합니다.","b.link":"다른 보드 모음","aiv.other":"그외","aiv.pv":"총 방문","aiv.today":"오늘 AI +{n}","aiv.tpv":"오늘 방문","b.card":"22곳 · 초대코드 보드 모음","aiv.pv7":"7일","aiv.ai7":"AI","reg.paste":"{svc} 코드로 인식했습니다.","aiv.growth7":"↗ +{n}%","aiv.more":"전체 보기","aiv.moreN":"전체 보기 (+{n})","aiv.less":"접기","aiv.otherTop":"그외 내역","rec.of.fishaudio":"Fish Audio — 추천 링크로 가입하면 첫 달 10,000 크레딧 지급","bf.Meta Muse":"양쪽 10억 토큰","bf.Pickle":"양쪽 일일 사용량 초기화 티켓 1장","bf.Naver Bird":"양쪽 사용량 초기화 쿠폰 1장","bf.Momo AI":"양쪽 사용량 초기화 쿠폰","bf.Keyring":"가입 시 양쪽 혜택","bf.Instinct":"비공개 베타 바로 시작","bf.Hark":"가입 시 양쪽 혜택","bf.Cue":"양쪽 사용 한도 1회 초기화","bf.Claude":"Claude Pro 7일 무료 체험","bf.Hyv":"양쪽 대기열 우선순위","bf.Click":"클로즈드 베타 초대","bf.Crack":"양쪽 크래커 2,000개","bf.Manus":"양쪽 500 크레딧","bf.vooy":"부이 초대 링크","aiv.human":"일반 방문","aiv.humanToday":"오늘 일반 +{n}","aiv.scripts":"스크립트","aiv.scriptToday":"오늘 스크립트 +{n}","aiv.crawlers":"크롤러","aiv.crawlerToday":"오늘 크롤러 +{n}","bf.__default":"초대 혜택","tabs.more":"더보기 (+{n})","tabs.less":"접기","rec.card":"스폰서 · 프로모션","rec.aiPromo":"AI 프로모션","rec.saasPromo":"SaaS 프로모션","rec.aiSpon":"AI 스폰서","rec.saasSpon":"SaaS 스폰서","fmt.Manus":"붙여넣기 · 예: manus.im/invitation/...","fmt.Kydanet":"붙여넣기 · 예: KYDA-XXXX-XXXX","fmt.Pine Computer":"붙여넣기 · 예: pinecomputer.io/...","fmt.Aside":"붙여넣기 · 예: aside.com/r/...","fmt.Pally":"붙여넣기 · 예: pally.com/r/...","fmt.Airbot":"붙여넣기 · 예: airbots.ai/...","fmt.Theoma":"붙여넣기 · 예: theoma.ai/i/ABCD-2345","fmt.Fellou":"붙여넣기 · 예: AB12CD","aiv.mix":"모바일 {m}% · PC {p}%","reg.details":"상세 입력","pb.aria":"프로모션 배너","pb.prev":"이전 프로모션","pb.next":"다음 프로모션","pb.s.higgsfield":"최대 50% 할인","pb.s.replit":"$20 보너스","pb.s.bolt":"첫 3개월 20% 할인","pb.s.crosslist":"15% 할인","pb.s.certifier":"10% 추가 할인","pb.s.crush":"10% 할인","pb.s.teable":"10% 할인","pb.s.godmode":"10% 자동 할인","pb.s.headshot":"10% + 크레딧 5개","pb.s.bluemoon":"25 크레딧 보너스","pb.s.dynal":"20% 할인","pb.s.aiwriter":"12개월 30% 할인","pb.s.fishaudio":"10K 크레딧","pb.s.hellotax":"10% 할인","pb.s.protectmymail":"4주 무료","list.note":"등록 코드는 7일 후 자동 삭제되며, 만료 신고가 1회 접수되면 다음날(24시간 후) 삭제됩니다. 재등록은 24시간 이후 가능합니다(재등록 시 기존 코드 삭제·교체).","err.re24":"같은 서비스는 24시간 이후에 재등록할 수 있습니다. 기존 코드는 새 코드로 교체됩니다.","pb.s.emailit":"5,000 크레딧","rec.of.emailit":"Emailit — 추천 링크로 가입하면 첫 워크스페이스에 +5,000 크레딧 (Pro·Business는 +10,000 크레딧)","reg.del":"삭제 비밀번호 (선택)","reg.del.ph":"예: 4자 이상","card.del":"삭제","card.delph":"삭제 비밀번호","card.delconfirm":"한 번 더 누르면 삭제","toast.delok":"삭제했습니다","toast.delerr":"삭제 비밀번호가 일치하지 않습니다","toast.delneed":"삭제 비밀번호를 입력해 주세요","toast.repwait":"이미 만료 신고된 코드입니다 · {n}시간 후 자동 삭제","card.repexp":"{n}시간 후 삭제","err.delpw":"삭제 비밀번호는 4자 이상이어야 합니다","aiv.none":"없음","reg.dup":"이미 등록된 코드예요","reg.dup24":"이미 보드에 있는 코드예요 (등록 시 새 코드로 교체)"},"en":{"title":"AI invite codes & referral board — Meta Muse, Pickle, Manus, Kydanet | DOMINION","desc":"Post and copy invite codes and invite links for invite-only AI agents — no login. Meta Muse (HZIVTM, 1B tokens each), Pickle, Manus, Instinct, Keyring, vooy, Click, Kydanet, Pine Computer and Hyv invite codes in one board.","nav.codes":"Invite codes","nav.prices":"Used prices","nav.trends":"AI trends","nav.tips":"Tips","brand.home":"DOMINION home","h1":"AI invite codes · referral board","sub":"Post and grab invite codes and invite links for invite-only AI agents worldwide. No login needed.","tabs.all":"All","tabs.custom":"Other / add your own","tabs.other":"Other","more":"Show {n} more","more.left":"{n} more","loading":"Loading…","empty.t":"No codes yet.","empty.t.filter":"No codes for this service yet.","empty.s":"Be the first to post one. No login needed.","empty.s2":"Pick a service below to post right away.","empty.srch":"No results for that search.","empty.srch.s":"Try a different word.","reg.t":"Post a code","reg.service":"Service","reg.custom":"Enter manually","reg.codename":"AI service name","reg.codename.ph":"e.g. Claude, Gemini, Poe","reg.code":"Invite code or invite link","reg.code.ph":"Paste · e.g. HZIVTM","reg.benefit":"What you get","reg.benefit.ph":"e.g. 1B tokens each / 7 days free / $10 credit","reg.rem":"Uses left","reg.nick":"Nickname","reg.nick.ph":"e.g. tokenfan","reg.submit":"Post","foot.note":"Posted codes are public. Codes that stop working get pushed down by “used” and “expired” marks.","foot.terms":"Terms","foot.privacy":"Privacy","foot.company":"Company","foot.bizno":"Business no.","foot.contact":"Contact","card.copy":"Copy","card.copied":"Copied ✓","card.open":"Open link ↗","card.used":"Used it","card.report":"Report expired","card.left":"{n} left","card.unknown":"Uses unknown","card.usedn":"{n} used","card.gone":"used up","card.anon":"anonymous","card.dead":"marked expired","card.repx":"Expired? ({n})","rvp.codes":"{n} codes","verified":"✓ Verified","toast.copied":"Copied","toast.used":"Marked as used","toast.reported":"Report received · removed automatically in 24 hours","toast.posted":"Posted","err.code":"Enter a code.","err.svc":"Enter a service.","err.load":"Could not load the list. Please try again in a moment.","err.retry":"Try again","err.generic":"Something went wrong. Try again in a moment.","err.dupe":"That code is already posted.","err.rate":"Please try again in a moment.","err.format":"That does not look like a valid code or link","err.ogInvalid":"That link has no valid invite page preview (OG)","ago.now":"just now","ago.min":"{n}m ago","ago.hour":"{n}h ago","ago.day":"{n}d ago","rvp.t":"AI Assistant Ranking","rvp.legend":"Top {n} · most codes first","rvp.loading":"Loading…","fmt.Meta Muse":"Paste · e.g. HZIVTM","fmt.Pickle":"Paste · e.g. pickle.com/i/...","fmt.Instinct":"Paste · e.g. app.instinct.com/invite?t=...","fmt.Keyring":"Paste · e.g. keyringapp.ai/invite?i=...","fmt.Click":"Paste · e.g. app.clickapp.io/invite/...","fmt.Hyv":"Paste · e.g. app.hyv.me/waitlist?ref=...","fmt.Cue":"Paste · e.g. AB12C","fmt.Claude":"Paste · e.g. claude.ai/referral/...","fmt.Naver Bird":"Paste · e.g. bird.naver.com/invite/BIRD-...","fmt.Momo AI":"Paste · e.g. usemomo.ai/kr/i/...","fmt.Hark":"Paste · e.g. hark.com/r/...","fmt.Crack":"Paste · e.g. AB12CD34","fmt.vooy":"Paste · e.g. VY-XXXX-XXXX","fmt.__other":"Paste · e.g. ABC1234 / https://...","aria.lang":"Language","aria.filter":"Service filter","aria.sort":"Sort","nav.download":"Download","nav.home":"Home","meta.checked":"Last checked","meta.updated":"Updated","meta.total":"Total","data.src":"Data sources","data.rawjson":"raw JSON","p.title":"Used prices — Mac Studio, Mac mini, GPU, RAM, mini PC | DOMINION","p.desc":"Used prices for Mac Studio, Mac mini, MacBook, graphics cards (RTX 3090/4090/5090), DDR4/DDR5 RAM, CPUs and mini PCs in one view, with live listings, market price tables, source links and the time checked.","p.chip":"Used prices · live listings only","p.h1":"Used prices","p.sub":"Mac Studio, Mac mini, MacBook, graphics cards, RAM, CPU and mini PCs in one screen. You see each model’s median and range first; listings open only when you want them.","p.glanceAria":"Key prices","p.catAria":"Category","p.miniPc":"Mini PC","p.qph":"Search model or capacity (e.g. 3090, 32GB, HX 370)","p.memAria":"Memory size","p.memAll":"All memory","p.sortDefault":"Default order","p.sortLow":"Price: low to high","p.sortHigh":"Price: high to low","p.sortMany":"Most listings","p.count":"{a} models · {b} listings","p.groupCount":"{n} models","p.noStat":"No price","p.noListings":"No live listings","p.alt":"Other prices","p.listToggle":"{n} listings","p.sampleN":"{n} listings","p.none":"No prices match those filters. Try another search or filter.","p.glanceNone":"No sample","p.refreshNote":"Refresh: checked every morning and evening. Listings disappear when the seller removes them or marks them sold, so check the original link again before you trade.","p.err":"Could not load the price data","p.errHint":"Try again in a moment or check the raw JSON.","t.title":"Today’s AI trends — new models, open weights, GitHub risers | DOMINION","t.desc":"A radar for today’s AI: frontier and open-weight models, AI tools and fast-rising GitHub projects, with today’s picks on top and topic boards below. New items are added every 12 hours and older ones stay in the full list.","t.eyebrow":"Full cumulative list · window","t.h1":"Today’s AI trends","t.sub":"Only the substantial stuff: newly released frontier and open-weight models, and AI tools climbing on GitHub. Catch the flow in today’s picks, then open the original from the topic boards.","t.kpiAria":"Summary","t.kpiAll":"{n} total","t.kpiModels":"{n} new models","t.kpiTools":"{n} rising tools & repos","t.kpiUpdated":"Last updated {d} KST","t.kpiCron":"Auto-refreshed every 12 hours","t.picksH":"Today’s picks","t.picksHint":"The 3 newest","t.picksAria":"Today’s picks","t.sec1":"Frontier & open-weight models","t.sec2":"GitHub risers & AI tools","t.panelModels":"New models","t.panelNewest":"Newest first","t.panelTools":"Rising repos · tools","t.panelToolsD":"Newest","t.n":"{n} items","t.emptyModels":"No new models found yet.","t.emptyTools":"No tools or repos found yet.","t.original":"Source","t.catFrontier":"Frontier","t.catOpen":"Open weight","t.catTool":"AI tool","t.catGithub":"GitHub riser","t.refreshNote":"Refresh: new items are added every 12 hours and nothing is removed — older entries stay in the full list.","t.err":"Could not load the AI trend data","tips.title":"Tips & guides — hands-on AI tool guides | DOMINION","tips.desc":"Short, hands-on tips for AI tools, written only after I used and checked them myself — starting with how to get 1B tokens on both sides with a Meta Muse invite code and how to get past the old Facebook / Instagram block.","tips.h1":"Tips & guides","tips.sub":"Only the AI tool guides I have actually used and checked.","tips.list":"Articles","tips.postTitle":"Meta Muse: getting past the old Facebook / Instagram block & invite code","tips.postSum":"How to get through the age check with a fresh email when “Muse is only available to some users” blocks you — and how to redeem <b>HZIVTM</b> within 48 hours of signing up so both sides get 1B tokens.","tips.tagTokens":"1B tokens","tips.tagTime":"48 hours","tips.go":"Read the guide →","tips.note":"New articles go up one at a time, after I have used and checked them myself.","muse.crumb":"← All tips","muse.partial":"The body of this guide is available in Korean, English, Japanese and Chinese; other languages show the English text.","muse.navList":"All tips","muse.navJoin":"Join muse.ai ↗","terms.title":"Terms of Service — DOMINION","terms.desc":"The terms that govern use of the dominionai.kr website and the open-source desktop app DOMINION, both run by DOMINION.","terms.h1":"Terms of Service","terms.meta":"Effective 19 November 2026 · version 1.0","legal.notice":"The Korean original is the authoritative text. The articles below are shown in Korean; on this page only the headings and notices are translated.","legal.toc":"Contents","legal.biz":"Business information","legal.related":"Related documents","terms.foot":"Addendum — these terms take effect on 19 November 2026.","privacy.title":"Privacy Policy — DOMINION","privacy.desc":"How DOMINION handles, keeps and deletes information on the dominionai.kr website and in the DOMINION desktop app, and what rights users have.","privacy.h1":"Privacy Policy","privacy.meta":"Effective 19 November 2026 · version 1.0","dl.title":"Download — DOMINION · a local AI agent workspace that runs on your own model","dl.desc":"An open-source desktop workspace where you connect a cloud API key or a local model and run tool-using AI agents and multi-agent rooms on a Rust execution engine. Download the Windows or macOS build.","dl.chip":"Developer preview · MIT open source · Windows / macOS","dl.tagline":"Your model, your PC, your workflow.","dl.lead":"An open-source desktop workspace where you connect your own cloud API key or local model, and run tool-using AI agents and multi-agent rooms on a Rust execution engine.","dl.btnWin":"Download for Windows","dl.btnWinSub":".exe installer","dl.btnMac":"Download for macOS","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"Latest release","dl.allReleases":"All releases ↗","dl.figcap":"A group room where several agents talk and work together · UI capture from development","dl.h2feat":"What it does","dl.leadfeat":"DOMINION is not a model; it is an agent tool that does the work with the model you pick.","dl.c1t":"Model choice · BYOK","dl.c1p":"Register a model API key you already own and choose the provider and model. API usage is billed under that provider’s policy.","dl.c2t":"Local models","dl.c2p":"Connect local inference paths such as GGUF/llama.cpp and Ollama. On macOS the MLX path is available too.","dl.c3t":"Agents","dl.c3p":"Each agent keeps its own instructions, model and memory, and carries out the task it is given.","dl.c4t":"Real tool execution","dl.c4p":"Calls file, shell, HTTP, search and MCP tools, and manages approvals, cancellations and execution evidence together.","dl.c5t":"Multi-agent","dl.c5p":"Set up group chats on a shared record, turn-taking, mentions and multi-step workflows.","dl.c6t":"Local memory","dl.c6p":"Records conversations, tool results and your corrections in a local SQLite file and reuses them in later work.","dl.c7t":"External channels","dl.c7p":"There are Rust connection drivers for Telegram and Discord. For now they need manual setup such as a bot token.","dl.c8t":"Open source","dl.c8p":"The Rust engine and React UI released under the MIT license can be read and extended directly.","dl.h2dl":"Download","dl.leaddl":"Installers from the latest release. The buttons below always point to the newest release assets.","dl.recommended":"Recommended","dl.m1":"M1 or later","dl.reqWin":"Windows 64-bit (x64) build","dl.reqMac":"Apple Silicon (M1 or later) build","dl.note1":"<strong>Before installing.</strong> Current builds are not code-signed, so macOS Gatekeeper or Windows SmartScreen may ask you to confirm once more. Follow the notes in the release.","dl.note2":"<strong>To run from source.</strong> You need Git, Rust stable/Cargo, Node.js 24.12+ and your OS build tools. <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">Install and first-run guide ↗</a>","dl.h2status":"Where it stands","dl.status":"DOMINION is a <strong>developer preview</strong> that improves real task success and stable execution before adding more features. Behaviour differs by OS, model and channel, and some verification uses mock models. Build and test results are visible per commit on <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a>.","p.krw":"{n} KRW","privacy.foot":"Addendum — this policy takes effect on 19 November 2026.","muse.title":"Meta Muse invite code HZIVTM — 1B tokens and fixing “only available to some users” | DOMINION","muse.desc":"How to redeem the Meta Muse invite code HZIVTM so both you and the code’s owner get 1B tokens — plus the step-by-step way past “only available to some users” with a fresh email.","rec.of.bolt":"Bolt — 20% off the first 3 months when you subscribe through our link","rec.of.replit":"Replit — you and I each get $20 in credits when you sign up with our link and become a paying customer","rec.of.higgsfield":"Higgsfield — up to 50% off for three hours from the moment you log in through our link","rec.of.certifier":"Certifier — an extra 10% off your first year when you sign up through our link","rec.of.crush":"Crush — 10% off with promo code DOMINION","rec.of.crosslist":"Crosslist — 15% off your first month through our link, applied automatically at checkout (US, UK, Canada and Australia only)","rec.of.teable":"Teable — 10% off your first payment with promo code DOMINION","rec.of.godmode":"Godmode — 10% off applied automatically when you visit through our link","toast.repdup":"You already reported this code","toast.repdel":"Report received — the code was removed from the list","err.rem":"Enter how many uses are left (at least 1)","err.req":"Please fill in all required fields","err.rate24":"Only one post per IP every 24 hours. Please try again after 24 hours.","rec.of.hellotax":"hellotax — 10% off your first year when you sign up through our link","rec.of.headshot":"Headshot Generator AI — 10% off at checkout with promo code DOMINION (plus 5 bonus free credits when you sign up through our link)","rec.of.bluemoon":"Blue Moon AI — 25 bonus credits with your first subscription through our link","rec.of.protectmymail":"ProtectMyMail — 4 weeks free through our link (then $5/month)","rec.of.dynal":"Dynal.AI — 20% off your first payment with promo code DOMINION","rec.of.aiwriter":"aiWriter.ai — 30% off your first 12 months when you sign up through our link","aiv.t":"AI Agent Visits","aiv.legend":"Since 12/15","aiv.loading":"Loading…","aiv.total":"Total AI visits","aiv.codes":"Invite codes posted","b.title":"More boards — 22 multi-service AI invite-code boards | DOMINION","b.desc":"A curated list of 22 other boards that collect invite codes for multiple AI agents (14 Korean · 8 global).","b.h1":"More invite-code boards","b.sub":"Other boards that collect invite codes for several AI agents — 14 Korean and 8 global.","b.back":"← Main board","b.kr":"Korean boards","b.global":"Global boards","b.count":"{n} boards","b.note":"External sites are run by their own operators and may change or close at any time. They are not affiliated with dominionai.kr.","b.link":"More boards","aiv.other":"Other","aiv.pv":"Total","aiv.today":"Today AI +{n}","aiv.tpv":"Today","b.card":"22 boards · invite-code hubs","aiv.pv7":"7-day","aiv.ai7":"AI","reg.paste":"Recognized as a {svc} code.","aiv.growth7":"↗ +{n}%","aiv.more":"Show all","aiv.moreN":"Show all (+{n})","aiv.less":"Show less","aiv.otherTop":"Other breakdown","rec.of.fishaudio":"Fish Audio — 10,000 credits for your first month when you sign up through our link","bf.Meta Muse":"1B tokens each","bf.Pickle":"1 daily usage reset ticket each","bf.Naver Bird":"1 usage reset coupon each","bf.Momo AI":"usage reset coupon each","bf.Keyring":"Both get a signup bonus","bf.Instinct":"Instant private beta access","bf.Hark":"Both get a signup bonus","bf.Cue":"One free usage reset each","bf.Claude":"7-day Claude Pro free trial","bf.Hyv":"Waitlist boost for both","bf.Click":"Closed beta invite","bf.Crack":"2,000 Crackers each","bf.Manus":"500 credits each","bf.vooy":"vooy invite link","aiv.human":"Human visits","aiv.humanToday":"Today human +{n}","aiv.scripts":"Scripts","aiv.scriptToday":"Today scripts +{n}","aiv.crawlers":"Crawlers","aiv.crawlerToday":"Today crawlers +{n}","bf.__default":"Invite bonus","tabs.more":"More (+{n})","tabs.less":"Show less","rec.card":"Sponsors · Promos","rec.aiPromo":"AI Promotions","rec.saasPromo":"SaaS Promotions","rec.aiSpon":"AI Sponsors","rec.saasSpon":"SaaS Sponsors","fmt.Manus":"Paste · e.g. manus.im/invitation/...","fmt.Kydanet":"Paste · e.g. KYDA-XXXX-XXXX","fmt.Pine Computer":"Paste · e.g. pinecomputer.io/...","fmt.Aside":"Paste · e.g. aside.com/r/...","fmt.Pally":"Paste · e.g. pally.com/r/...","fmt.Airbot":"Paste · e.g. airbots.ai/...","fmt.Theoma":"Paste · e.g. theoma.ai/i/ABCD-2345","fmt.Fellou":"Paste · e.g. AB12CD","aiv.mix":"Mobile {m}% · PC {p}%","reg.details":"Details","pb.aria":"Promotions banner","pb.prev":"Previous promotion","pb.next":"Next promotion","pb.s.higgsfield":"Up to 50% off","pb.s.replit":"$20 bonus","pb.s.bolt":"20% off 3 months","pb.s.crosslist":"15% off","pb.s.certifier":"Extra 10% off","pb.s.crush":"10% off","pb.s.teable":"10% off","pb.s.godmode":"10% off auto","pb.s.headshot":"10% + 5 credits","pb.s.bluemoon":"25 bonus credits","pb.s.dynal":"20% off","pb.s.aiwriter":"30% off","pb.s.fishaudio":"10K credits","pb.s.hellotax":"10% off","pb.s.protectmymail":"4 weeks free","list.note":"Posted codes are removed automatically after 7 days, or the next day (24 hours) after one expiry report. Re-posting is available after 24 hours (the old code is deleted and replaced).","err.re24":"You can re-post the same service after 24 hours. The old code will be replaced with the new one.","pb.s.emailit":"5,000 credits","rec.of.emailit":"Emailit — sign up through our link and get +5,000 credits on your first workspace (+10,000 credits on Pro or Business)","reg.del":"Delete password (optional)","reg.del.ph":"e.g. 4+ characters","card.del":"Delete","card.delph":"Delete password","card.delconfirm":"Press again to delete","toast.delok":"Deleted","toast.delerr":"Delete password does not match","toast.delneed":"Enter the delete password","toast.repwait":"This code is already reported · auto-deleted in {n}h","card.repexp":"Deletes in {n}h","err.delpw":"Delete password must be at least 4 characters","aiv.none":"None","reg.dup":"Already listed on the board","reg.dup24":"This code is already on the board (posting it again will replace it with the new code)"},"ja":{"title":"AI 招待コード・リファラルボード — Meta Muse・Pickle・Manus・Kydanet | DOMINION","desc":"招待制（invite-only）の AI エージェントの招待コードと招待リンクを、ログインなしで投稿してコピーできるボード。Meta Muse（HZIVTM・双方 10 億トークン）・Pickle・Manus・Instinct・Keyring・vooy・Click・Kydanet・Pine Computer・Hyv の招待コードをまとめて確認できます。","nav.codes":"招待コード","nav.prices":"中古相場","nav.trends":"AI トレンド","nav.tips":"コツ・情報","brand.home":"DOMINION ホーム","h1":"AI 招待コード・リファラルボード","sub":"招待制（invite-only）の AI エージェントの招待コードと招待リンクを、ログインなしで投稿してすぐ使えます。","tabs.all":"すべて","tabs.custom":"その他 / 直接追加","tabs.other":"その他","more":"もっと見る ({n} 件)","more.left":"残り {n} 件","loading":"読み込み中…","empty.t":"まだコードがありません。","empty.t.filter":"このサービスのコードはまだありません。","empty.s":"最初のコードを投稿してみてください。ログインは不要です。","empty.s2":"下のサービスを選べばそのまま投稿できます。","empty.srch":"検索結果がありません。","empty.srch.s":"別の言葉で探してみてください。","reg.t":"コードを投稿","reg.service":"サービス","reg.custom":"直接入力","reg.codename":"AI サービス名","reg.codename.ph":"例：Claude, Gemini, Poe","reg.code":"招待コードまたは招待リンク","reg.code.ph":"貼り付け · 例: HZIVTM","reg.benefit":"特典の説明","reg.benefit.ph":"例：双方 10 億トークン / 7 日間無料 / $10 クレジット","reg.rem":"残り回数","reg.nick":"ニックネーム","reg.nick.ph":"例：トークン配り","reg.submit":"投稿する","foot.note":"投稿したコードは誰でも見られます。使えなくなったコードは「使用した・期限切れ報告」で下がります。","foot.terms":"利用規約","foot.privacy":"プライバシー","foot.company":"商号","foot.bizno":"事業者登録番号","foot.contact":"お問い合わせ","card.copy":"コピー","card.copied":"コピーしました ✓","card.open":"リンクを開く ↗","card.used":"使用した","card.report":"期限切れ報告","card.left":"残り {n} 回","card.unknown":"残り不明","card.usedn":"使用 {n}","card.gone":"使い切り","card.anon":"匿名","card.dead":"期限切れ扱い","card.repx":"期限切れ報告 {n}件","rvp.codes":"{n}件","verified":"✓ 認証済み","toast.copied":"コピーしました","toast.used":"使用済みにしました","toast.reported":"期限切れ報告を受け付けました · 24時間後に自動削除されます","toast.posted":"投稿しました","err.code":"コードを入力してください。","err.svc":"サービスを入力してください。","err.load":"一覧を読み込めませんでした。しばらくしてからもう一度お試しください。","err.retry":"再試行","err.generic":"失敗しました。しばらくしてからもう一度お試しください。","err.dupe":"すでに登録されているコードです。","err.rate":"しばらくしてからお試しください。","err.format":"入力形式が正しくありません","err.ogInvalid":"有効な招待ページのプレビュー（OG）を確認できないリンクです","ago.now":"たった今","ago.min":"{n}分前","ago.hour":"{n}時間前","ago.day":"{n}日前","rvp.t":"AIアシスタント順位","rvp.legend":"上位 {n} 件 · コードが多い順","rvp.loading":"読み込み中…","fmt.Meta Muse":"貼り付け · 例: HZIVTM","fmt.Pickle":"貼り付け · 例: pickle.com/i/...","fmt.Instinct":"貼り付け · 例: app.instinct.com/invite?t=...","fmt.Keyring":"貼り付け · 例: keyringapp.ai/invite?i=...","fmt.Click":"貼り付け · 例: app.clickapp.io/invite/...","fmt.Hyv":"貼り付け · 例: app.hyv.me/waitlist?ref=...","fmt.Cue":"貼り付け · 例: AB12C","fmt.Claude":"貼り付け · 例: claude.ai/referral/...","fmt.Naver Bird":"貼り付け · 例: bird.naver.com/invite/BIRD-...","fmt.Momo AI":"貼り付け · 例: usemomo.ai/kr/i/...","fmt.Hark":"貼り付け · 例: hark.com/r/...","fmt.Crack":"貼り付け · 例: AB12CD34","fmt.vooy":"貼り付け · 例: VY-XXXX-XXXX","fmt.__other":"貼り付け · 例: ABC1234 / https://...","aria.lang":"言語","aria.filter":"サービス絞り込み","aria.sort":"並べ替え","nav.download":"ダウンロード","nav.home":"ホーム","meta.checked":"最終確認","meta.updated":"更新","meta.total":"合計","data.src":"データの出典","data.rawjson":"元の JSON","p.title":"中古相場 — Mac Studio・Mac mini・GPU・RAM・ミニPC | DOMINION","p.desc":"Mac Studio・Mac mini・MacBook、GPU（RTX 3090/4090/5090）、DDR4・DDR5 メモリ、CPU、ミニPC の中古相場を一画面に。出品中の物件と相場表を出典リンク・確認時刻つきで表示します。","p.chip":"中古相場・出品中のみ","p.h1":"中古相場","p.sub":"Mac Studio・Mac mini・MacBook、GPU・メモリ・CPU、ミニPC までを一画面に。モデルごとの中央値と範囲だけを先に見せ、出品リンクは必要なときだけ開きます。","p.glanceAria":"主な相場","p.catAria":"カテゴリ","p.miniPc":"ミニPC","p.qph":"型番・容量で検索（例：3090、32GB、HX 370）","p.memAria":"メモリ容量","p.memAll":"メモリすべて","p.sortDefault":"既定順","p.sortLow":"価格が安い順","p.sortHigh":"価格が高い順","p.sortMany":"出品が多い順","p.count":"{a} モデル・出品 {b} 件","p.groupCount":"{n} モデル","p.noStat":"相場なし","p.noListings":"出品中の物件なし","p.alt":"ほかの相場","p.listToggle":"出品 {n} 件","p.sampleN":"{n} 件","p.none":"条件に合う相場がありません。検索語やフィルターを変えてみてください。","p.glanceNone":"サンプルなし","p.refreshNote":"更新頻度：毎朝・毎晩に確認して反映します。出品は売り手が取り下げるか売却済みにすると消えるため、取引前に元のリンクで状態を確認してください。","p.err":"相場データを読み込めませんでした","p.errHint":"しばらくして再読み込みするか、元の JSON を確認してください。","t.title":"今日の AI トレンド — 新モデル・オープンウェイト・GitHub 急上昇 | DOMINION","t.desc":"今日の AI トレンドレーダー。フロンティア・オープンウェイトの新モデルと AI ツール、GitHub 急上昇プロジェクトを、今日のピックと分野別ボードで一覧。12時間ごとに新しい話題を積み上げ、既存の項目は消えずに全体リストへ続きます。","t.eyebrow":"累積すべて・確認区間","t.h1":"今日の AI トレンド","t.sub":"新しく出たフロンティア・オープンウェイトモデルと、GitHub で急上昇した AI ツールだけを厳選。今日のピックで流れをつかみ、分野別ボードから原文へ進めます。","t.kpiAria":"概要","t.kpiAll":"合計 {n} 件","t.kpiModels":"新モデル {n} 件","t.kpiTools":"急上昇ツール・リポジトリ {n} 件","t.kpiUpdated":"最終更新 {d} KST","t.kpiCron":"12時間ごとに自動更新","t.picksH":"今日のピック","t.picksHint":"最新の 3 件","t.picksAria":"今日のピック","t.sec1":"フロンティア＆オープンウェイト新モデル","t.sec2":"GitHub 急上昇＆AI ツール","t.panelModels":"新モデル","t.panelNewest":"公開が新しい順","t.panelTools":"急上昇リポジトリ・ツール","t.panelToolsD":"新しい順","t.n":"{n} 件","t.emptyModels":"最近確認された新モデルはありません。","t.emptyTools":"最近確認されたツール・リポジトリはありません。","t.original":"原文","t.catFrontier":"フロンティア","t.catOpen":"オープンウェイト","t.catTool":"AI ツール","t.catGithub":"GitHub 急上昇","t.refreshNote":"更新頻度：12時間ごとに新しい話題を積み上げます。既存の項目は消えず、全体リストに残ります。","t.err":"AI トレンドのデータを読み込めませんでした","tips.title":"ヒント／情報 — AI 実使用ガイド集 | DOMINION","tips.desc":"実際に使って確認したことだけを短くまとめた AI ツールのヒント集です。Meta Muse の招待コードで双方 10 億トークンを受け取る方法と、既存の Facebook・Instagram で止まったときの回避法から。","tips.h1":"ヒント／情報","tips.sub":"実際に使って確認した AI ツールのガイドだけをまとめています。","tips.list":"記事一覧","tips.postTitle":"Meta Muse：既存の Facebook・Instagram でブロックされた場合の回避法と招待コード","tips.postSum":"「Muse は一部のユーザーのみ利用できます」で止まったときに新しいメールで年齢確認を通す手順と、登録後 48 時間以内に <b>HZIVTM</b> を入力して双方 10 億トークンを受け取る方法。","tips.tagTokens":"10 億トークン","tips.tagTime":"48 時間","tips.go":"ガイドを読む →","tips.note":"新しい記事は、実際に使って確認できたものから 1 本ずつ追加します。","muse.crumb":"← ヒント一覧","muse.partial":"このガイドの本文は韓国語・英語・日本語・中国語で提供され、その他の言語では英語で表示されます。","muse.navList":"ヒント一覧","muse.navJoin":"muse.ai に登録 ↗","terms.title":"利用規約 — DOMINION","terms.desc":"dominionai.kr ウェブサイトとオープンソースのデスクトップアプリ DOMINION の利用条件を定めた規約です。","terms.h1":"利用規約","terms.meta":"施行日 2026 年 11 月 19 日・バージョン 1.0","legal.notice":"正本は韓国語の原文です。以下の条文本文は韓国語で表示され、この画面では見出しと案内文のみ翻訳されます。","legal.toc":"目次","legal.biz":"事業者情報","legal.related":"関連文書","terms.foot":"附則 — 本規約は 2026 年 11 月 19 日から施行します。","privacy.title":"プライバシーポリシー — DOMINION","privacy.desc":"dominionai.kr ウェブサイトと DOMINION デスクトップアプリで処理する情報、保有・破棄の基準、利用者の権利をまとめたプライバシーポリシーです。","privacy.h1":"プライバシーポリシー","privacy.meta":"施行日 2026 年 11 月 19 日・バージョン 1.0","dl.title":"ダウンロード — DOMINION・自分のモデルで動かすローカル AI エージェント作業環境","dl.desc":"クラウドの API キーやローカルモデルを接続し、Rust 実行エンジンの上でツールを使う AI エージェントとマルチエージェント会話室を運用するオープンソースのデスクトップ作業環境です。Windows・macOS ビルドをダウンロードできます。","dl.chip":"開発者プレビュー・MIT オープンソース・Windows / macOS","dl.tagline":"自分のモデルで、自分の PC で、自分のワークフローを。","dl.lead":"クラウドの API キーやローカルモデルを自分で接続し、Rust 実行エンジンの上でツールを使う AI エージェントとマルチエージェント会話室を運用するオープンソースのデスクトップ作業環境です。","dl.btnWin":"Windows 版をダウンロード","dl.btnWinSub":".exe インストーラー","dl.btnMac":"macOS 版をダウンロード","dl.btnMacSub":".dmg・Apple Silicon","dl.latest":"最新リリース","dl.allReleases":"すべてのリリース ↗","dl.figcap":"複数のエージェントが同じ場所で会話・協働するグループ会話室の画面・開発中の UI キャプチャ","dl.h2feat":"できること","dl.leadfeat":"DOMINION はモデルそのものではなく、自分が選んだモデルで仕事を進めるエージェントツールです。","dl.c1t":"モデル選択・BYOK","dl.c1p":"自分が持っているモデルの API キーを登録し、提供元とモデルを選びます。API 利用料は各提供元のポリシーに従います。","dl.c2t":"ローカルモデル","dl.c2p":"GGUF/llama.cpp、Ollama などのローカル推論経路を接続します。macOS では MLX 経路も使えます。","dl.c3t":"エージェント","dl.c3p":"エージェントごとに指示・モデル・記憶を分けておき、それぞれの担当作業を行わせます。","dl.c4t":"実際のツール実行","dl.c4p":"ファイル・シェル・HTTP・検索・MCP ツールを呼び出し、承認と取り消し、実行の証跡をまとめて管理します。","dl.c5t":"マルチエージェント","dl.c5p":"共通の記録を読むグループ会話、順番発言、メンション、多段階ワークフローを組めます。","dl.c6t":"ローカル記憶","dl.c6p":"会話・ツール結果・ユーザーの訂正をローカルの SQLite に記録し、次の作業に活かします。","dl.c7t":"外部チャネル","dl.c7p":"Telegram・Discord 用の Rust 接続ドライバーがあります。現時点ではボットトークンなどの手動設定が必要です。","dl.c8t":"オープンソース","dl.c8p":"MIT ライセンスで公開された Rust エンジンと React UI の構造を、直接読んで拡張できます。","dl.h2dl":"ダウンロード","dl.leaddl":"最新リリースのインストーラーです。下のボタンは常に最新リリースのアセットにつながります。","dl.recommended":"推奨","dl.m1":"M1 以降","dl.reqWin":"Windows 64 ビット（x64）ビルド","dl.reqMac":"Apple Silicon（M1 以降）ビルド","dl.note1":"<strong>インストール前に。</strong>現在のビルドはコード署名がないため、macOS の Gatekeeper や Windows の SmartScreen で追加の確認を求められることがあります。リリースノートの案内に従ってください。","dl.note2":"<strong>ソースから実行するには。</strong>Git、Rust stable/Cargo、Node.js 24.12+、OS ごとのビルドツールが必要です。 <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">インストールと初回利用のドキュメント ↗</a>","dl.h2status":"現在の段階","dl.status":"DOMINION は機能数よりも実際の作業成功率と安定した実行体験を高めていく<strong>開発者プレビュー</strong>です。OS・モデル・チャネルの組み合わせで動作が異なり、一部の検証はモックモデルによるものです。ビルドとテストの結果は <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a> でコミットごとに確認できます。","p.krw":"{n}ウォン","privacy.foot":"附則 — 本ポリシーは 2026 年 11 月 19 日から施行します。","muse.title":"Meta Muse 招待コード HZIVTM — 10億トークンの受け取り方・「一部のユーザーのみ」の解決 | DOMINION","muse.desc":"Meta Muse 招待コード HZIVTM で双方が 10 億トークンを受け取る方法と、既存の Facebook・Instagram で「一部のユーザーのみ」と出たときに新しいメールで突破する手順。","rec.of.bolt":"Bolt — 紹介リンクから申し込むと最初の3か月20%オフ","rec.of.replit":"Replit — 紹介リンクから登録して有料プランにすると双方に $20 クレジット","rec.of.higgsfield":"Higgsfield — リンクからログインすると3時間だけ最大50%オフ","rec.of.certifier":"Certifier — 紹介リンクから登録すると初年度さらに10%オフ","rec.of.crush":"Crush — プロモコード DOMINION で10%オフ","rec.of.crosslist":"Crosslist — 紹介リンクから初月15%オフ、チェックアウトで自動適用（米・英・加・豪のみ提供）","rec.of.teable":"Teable — プロモコード DOMINION で初回のお支払いが10%オフ","rec.of.godmode":"Godmode — 紹介リンクから訪問すると10%オフが自動適用","toast.repdup":"このコードはすでに報告済みです","toast.repdel":"報告を受け付け、リストから削除しました","err.rem":"残り回数を1以上で入力してください","err.req":"必須項目をすべて入力してください","err.rate24":"投稿はIPごとに24時間に1回までです。24時間後に再度お試しください。","rec.of.hellotax":"hellotax — 紹介リンクから登録すると初年度10%オフ","rec.of.headshot":"Headshot Generator AI — チェックアウトでプロモコード DOMINION を使うと10%オフ（紹介リンクから登録で無料クレジット5個追加）","rec.of.bluemoon":"Blue Moon AI — 紹介リンクからの初回サブスクリプションで25ボーナスクレジット","rec.of.protectmymail":"ProtectMyMail — 紹介リンクから利用すると4週間無料（その後 月額 $5）","rec.of.dynal":"Dynal.AI — プロモコード DOMINION で初回のお支払いが20%オフ","rec.of.aiwriter":"aiWriter.ai — 紹介リンクから登録すると最初の12か月30%オフ","aiv.t":"AIエージェント訪問数","aiv.legend":"12/15〜累計","aiv.loading":"読み込み中…","aiv.total":"AI 訪問 合計","aiv.codes":"登録コード","b.title":"他のボードまとめ — 複数サービス AI 招待コードボード 22 か所 | DOMINION","b.desc":"dominionai.kr のように複数の AI エージェントの招待コードを集めた他のボード 22 か所（韓国 14・海外 8）をまとめました。","b.h1":"他のボードまとめ","b.sub":"複数の AI エージェントの招待コードを集めた他のボードです。韓国 14 か所・海外 8 か所。","b.back":"← メインボードへ","b.kr":"韓国のボード","b.global":"海外のボード","b.count":"全 {n} か所","b.note":"外部サイトは各運営者が管理しており、状況により住所が変わったり閉鎖されたりすることがあります。dominionai.kr とは運営上の関係はありません。","b.link":"他のボードまとめ","aiv.other":"その他","aiv.pv":"総訪問","aiv.today":"今日 AI +{n}","aiv.tpv":"今日","b.card":"22 か所 · 招待コードボード","aiv.pv7":"7日","aiv.ai7":"AI","reg.paste":"{svc} のコードとして認識しました。","aiv.growth7":"↗ +{n}%","aiv.more":"すべて表示","aiv.moreN":"すべて表示 (+{n})","aiv.less":"折りたたむ","aiv.otherTop":"その他の内訳","rec.of.fishaudio":"Fish Audio — 紹介リンクから登録すると初月に10,000クレジット付与","bf.Meta Muse":"双方10億トークン","bf.Pickle":"双方に1日利用量リセットチケット1枚","bf.Naver Bird":"双方に利用量リセットクーポン1枚","bf.Momo AI":"双方に利用量リセットクーポン","bf.Keyring":"登録で双方に特典","bf.Instinct":"非公開ベータにすぐ参加","bf.Hark":"登録で双方に特典","bf.Cue":"双方の利用上限を1回リセット","bf.Claude":"Claude Pro 7日間無料体験","bf.Hyv":"双方の順番待ちが優先に","bf.Click":"クローズドベータ招待","bf.Crack":"双方にクラッカー2,000個","bf.Manus":"双方に500クレジット","bf.vooy":"vooy 招待リンク","aiv.human":"一般訪問","aiv.humanToday":"今日 一般 +{n}","aiv.scripts":"スクリプト","aiv.scriptToday":"今日 スクリプト +{n}","aiv.crawlers":"クローラー","aiv.crawlerToday":"今日 クローラー +{n}","bf.__default":"招待特典","tabs.more":"もっと見る (+{n})","tabs.less":"折りたたむ","rec.card":"スポンサー・プロモ","rec.aiPromo":"AI プロモーション","rec.saasPromo":"SaaS プロモーション","rec.aiSpon":"AI スポンサー","rec.saasSpon":"SaaS スポンサー","fmt.Manus":"貼り付け · 例: manus.im/invitation/...","fmt.Kydanet":"貼り付け · 例: KYDA-XXXX-XXXX","fmt.Pine Computer":"貼り付け · 例: pinecomputer.io/...","fmt.Aside":"貼り付け · 例: aside.com/r/...","fmt.Pally":"貼り付け · 例: pally.com/r/...","fmt.Airbot":"貼り付け · 例: airbots.ai/...","fmt.Theoma":"貼り付け · 例: theoma.ai/i/ABCD-2345","fmt.Fellou":"貼り付け · 例: AB12CD","aiv.mix":"モバイル {m}% · PC {p}%","reg.details":"詳細入力","pb.aria":"プロモーションバナー","pb.prev":"前のプロモーション","pb.next":"次のプロモーション","pb.s.higgsfield":"最大50%オフ","pb.s.replit":"$20ボーナス","pb.s.bolt":"3か月20%オフ","pb.s.crosslist":"15%オフ","pb.s.certifier":"さらに10%オフ","pb.s.crush":"10%オフ","pb.s.teable":"10%オフ","pb.s.godmode":"10%オフ","pb.s.headshot":"10%オフ+5回","pb.s.bluemoon":"25クレジット","pb.s.dynal":"20%オフ","pb.s.aiwriter":"30%オフ","pb.s.fishaudio":"1万クレジット","pb.s.hellotax":"10%オフ","pb.s.protectmymail":"4週無料","list.note":"投稿コードは7日後に自動削除され、期限切れ報告が1回受付けられると翌日（24時間後）に削除されます。再投稿は24時間後から可能です（再投稿時は既存コードを削除・差替え）。","err.re24":"同じサービスへの再登録は24時間後から可能です。既存のコードは新しいコードに置き換わります。","pb.s.emailit":"5,000クレジット","rec.of.emailit":"Emailit — 紹介リンクから登録すると最初のワークスペースに +5,000 クレジット（Pro・Business は +10,000 クレジット）","reg.del":"削除パスワード（任意）","reg.del.ph":"例: 4文字以上","card.del":"削除","card.delph":"削除パスワード","card.delconfirm":"もう一度押すと削除","toast.delok":"削除しました","toast.delerr":"削除パスワードが一致しません","toast.delneed":"削除パスワードを入力してください","toast.repwait":"すでに期限切れ報告済みです · {n}時間後に自動削除","card.repexp":"{n}時間後に削除","err.delpw":"削除パスワードは4文字以上にしてください","aiv.none":"なし","reg.dup":"すでに登録されているコードです","reg.dup24":"すでにボードにあるコードです（登録すると新しいコードに差し替わります）"},"zh-TW":{"title":"AI 邀請碼・推薦碼看板 — Meta Muse・Pickle・Manus・Kydanet | DOMINION","desc":"邀請制（invite-only）AI 代理的邀請碼、邀請連結看板，免登入即可張貼與複製。可在同一頁查看 Meta Muse（HZIVTM，雙方 10 億代幣）、Pickle、Manus、Instinct、Keyring、vooy、Click、Kydanet、Pine Computer、Hyv 的邀請碼。","nav.codes":"邀請碼","nav.prices":"二手行情","nav.trends":"AI 趨勢","nav.tips":"技巧／資訊","brand.home":"DOMINION 首頁","h1":"AI 邀請碼・推薦碼看板","sub":"邀請制（invite-only）AI 代理的邀請碼與邀請連結，免登入即可張貼並直接複製使用。","tabs.all":"全部","tabs.custom":"其他 / 自行新增","tabs.other":"其他","more":"顯示更多 ({n} 個)","more.left":"剩 {n} 個","loading":"載入中…","empty.t":"目前還沒有邀請碼。","empty.t.filter":"這個服務還沒有邀請碼。","empty.s":"成為第一個張貼的人，免登入。","empty.s2":"從下方選擇服務即可馬上張貼。","empty.srch":"沒有搜尋結果。","empty.srch.s":"換個關鍵詞試試看。","reg.t":"張貼邀請碼","reg.service":"服務","reg.custom":"自行輸入","reg.codename":"AI 服務名稱","reg.codename.ph":"例如 Claude, Gemini, Poe","reg.code":"邀請碼或邀請連結","reg.code.ph":"貼上 · 例: HZIVTM","reg.benefit":"優惠說明","reg.benefit.ph":"例如雙方 10 億代幣 / 免費 7 天 / $10 額度","reg.rem":"剩餘次數","reg.nick":"暱稱","reg.nick.ph":"例如：代幣分享","reg.submit":"張貼","foot.note":"張貼的邀請碼任何人都看得到。失效的邀請碼會被「已使用・回報過期」往下推。","foot.terms":"使用條款","foot.privacy":"隱私權","foot.company":"公司名稱","foot.bizno":"營業登記號","foot.contact":"聯絡","card.copy":"複製","card.copied":"已複製 ✓","card.open":"開啟連結 ↗","card.used":"已使用","card.report":"回報過期","card.left":"剩 {n} 次","card.unknown":"剩餘不明","card.usedn":"使用 {n}","card.gone":"已用完","card.anon":"匿名","card.dead":"標記為過期","card.repx":"失效回報 {n} 次","rvp.codes":"{n} 個","verified":"✓ 已驗證","toast.copied":"已複製","toast.used":"已標記為使用","toast.reported":"已收到到期回報 · 24 小時後自動刪除","toast.posted":"已張貼","err.code":"請輸入邀請碼。","err.svc":"請輸入服務名稱。","err.load":"無法載入列表，請稍後再試一次。","err.retry":"重新載入","err.generic":"失敗了，請稍後再試一次。","err.dupe":"這個邀請碼已經有人張貼。","err.rate":"請稍後再試。","err.format":"格式不正確","err.ogInvalid":"無法確認有效的邀請頁面預覽（OG）連結","ago.now":"剛剛","ago.min":"{n} 分鐘前","ago.hour":"{n} 小時前","ago.day":"{n} 天前","rvp.t":"AI助手排行","rvp.legend":"前 {n} 名 · 邀請碼多者在前","rvp.loading":"載入中…","fmt.Meta Muse":"貼上 · 例: HZIVTM","fmt.Pickle":"貼上 · 例: pickle.com/i/...","fmt.Instinct":"貼上 · 例: app.instinct.com/invite?t=...","fmt.Keyring":"貼上 · 例: keyringapp.ai/invite?i=...","fmt.Click":"貼上 · 例: app.clickapp.io/invite/...","fmt.Hyv":"貼上 · 例: app.hyv.me/waitlist?ref=...","fmt.Cue":"貼上 · 例: AB12C","fmt.Claude":"貼上 · 例: claude.ai/referral/...","fmt.Naver Bird":"貼上 · 例: bird.naver.com/invite/BIRD-...","fmt.Momo AI":"貼上 · 例: usemomo.ai/kr/i/...","fmt.Hark":"貼上 · 例: hark.com/r/...","fmt.Crack":"貼上 · 例: AB12CD34","fmt.vooy":"貼上 · 例: VY-XXXX-XXXX","fmt.__other":"貼上 · 例: ABC1234 / https://...","aria.lang":"語言","aria.filter":"服務篩選","aria.sort":"排序","nav.download":"下載","nav.home":"首頁","meta.checked":"最後確認","meta.updated":"更新","meta.total":"總計","data.src":"資料來源","data.rawjson":"原始 JSON","p.title":"二手行情 — Mac Studio・Mac mini・GPU・RAM・迷你 PC｜DOMINION","p.desc":"Mac Studio、Mac mini、MacBook、顯示卡（RTX 3090/4090/5090）、DDR4／DDR5 記憶體、CPU、迷你 PC 的二手行情一頁看完，並附出售中物件、行情表、來源連結與確認時間。","p.chip":"二手行情・僅列出售中","p.h1":"二手行情","p.sub":"Mac Studio、Mac mini、MacBook、顯示卡、記憶體、CPU 到迷你 PC，全在一頁。先看每個型號的中位數與範圍，物件連結需要時再展開。","p.glanceAria":"主要行情","p.catAria":"分類","p.miniPc":"迷你 PC","p.qph":"搜尋型號或容量（例：3090、32GB、HX 370）","p.memAria":"記憶體容量","p.memAll":"全部記憶體","p.sortDefault":"預設排序","p.sortLow":"價格由低到高","p.sortHigh":"價格由高到低","p.sortMany":"物件最多","p.count":"{a} 個型號・{b} 筆物件","p.groupCount":"{n} 個型號","p.noStat":"無行情","p.noListings":"沒有出售中物件","p.alt":"其他行情","p.listToggle":"{n} 筆物件","p.sampleN":"{n} 筆","p.none":"沒有符合條件的行情，請換個關鍵字或篩選。","p.glanceNone":"無樣本","p.refreshNote":"更新頻率：每天早上、晚上確認後寫入。物件在賣家下架或標為售出後就會消失，交易前請回原始連結再確認狀態。","p.err":"無法載入行情資料","p.errHint":"請稍後重新整理或查看原始 JSON。","t.title":"今日 AI 趨勢 — 新模型・開放權重・GitHub 竄升｜DOMINION","t.desc":"今日 AI 趨勢雷達。前沿與開放權重新模型、AI 工具、GitHub 快速竄升專案，用今日精選與分類看板一眼掌握。每 12 小時累積新消息，既有項目不會消失，會留在完整清單中。","t.eyebrow":"累積全部・確認區間","t.h1":"今日 AI 趨勢","t.sub":"只挑重點：新推出的前沿與開放權重模型、在 GitHub 上快速竄升的 AI 工具。從今日精選掌握脈動，再從分類看板前往原始出處。","t.kpiAria":"摘要","t.kpiAll":"共 {n} 筆","t.kpiModels":"新模型 {n} 個","t.kpiTools":"竄升工具／儲存庫 {n} 個","t.kpiUpdated":"最後更新 {d} KST","t.kpiCron":"每 12 小時自動更新","t.picksH":"今日精選","t.picksHint":"最新 3 筆","t.picksAria":"今日精選","t.sec1":"前沿與開放權重新模型","t.sec2":"GitHub 竄升與 AI 工具","t.panelModels":"新模型","t.panelNewest":"最新發表優先","t.panelTools":"竄升儲存庫・工具","t.panelToolsD":"最新","t.n":"{n} 筆","t.emptyModels":"最近沒有確認到新模型。","t.emptyTools":"最近沒有確認到工具或儲存庫。","t.original":"原文","t.catFrontier":"前沿","t.catOpen":"開放權重","t.catTool":"AI 工具","t.catGithub":"GitHub 竄升","t.refreshNote":"更新頻率：每 12 小時累積新消息。既有項目不會消失，會留在完整清單中。","t.err":"無法載入 AI 趨勢資料","tips.title":"技巧／資訊 — AI 實用指南彙整｜DOMINION","tips.desc":"只把實際用過並確認過的 AI 工具心得簡短整理成技巧清單。從用 Meta Muse 邀請碼讓雙方各得 10 億代幣的方法，以及原有 Facebook／Instagram 被擋時的解法開始。","tips.h1":"技巧／資訊","tips.sub":"只收錄實際用過並確認過的 AI 工具指南。","tips.list":"文章列表","tips.postTitle":"Meta Muse：原有 Facebook／Instagram 被封鎖時的繞過法與邀請碼","tips.postSum":"出現「Muse 僅開放部分使用者」而原有帳號被擋時，用新電子郵件通過年齡驗證的步驟，以及註冊後 48 小時內輸入 <b>HZIVTM</b>、雙方各得 10 億代幣的方法。","tips.tagTokens":"10 億代幣","tips.tagTime":"48 小時","tips.go":"閱讀指南 →","tips.note":"新文章會在我實際用過並確認之後，一篇一篇補上。","muse.crumb":"← 技巧列表","muse.partial":"本指南正文提供韓文、英文、日文與中文，其他語言顯示英文內容。","muse.navList":"技巧列表","muse.navJoin":"加入 muse.ai ↗","terms.title":"使用條款 — DOMINION","terms.desc":"規範 dominionai.kr 網站與開源桌面應用程式 DOMINION 使用條款的頁面。","terms.h1":"使用條款","terms.meta":"生效日 2026 年 11 月 19 日・版本 1.0","legal.notice":"本文以韓文原文為準。以下條文以韓文顯示，本頁僅標題與說明文字提供翻譯。","legal.toc":"目錄","legal.biz":"營業資訊","legal.related":"相關文件","terms.foot":"附則 — 本條款自 2026 年 11 月 19 日起施行。","privacy.title":"隱私權政策 — DOMINION","privacy.desc":"整理 dominionai.kr 網站與 DOMINION 桌面應用程式所處理的資訊、保存與刪除基準，以及使用者權利的隱私權政策。","privacy.h1":"隱私權政策","privacy.meta":"生效日 2026 年 11 月 19 日・版本 1.0","dl.title":"下載 — DOMINION・用自己的模型執行的本機 AI 代理工作區","dl.desc":"連結雲端 API 金鑰或本機模型，在 Rust 執行引擎上運行會使用工具的 AI 代理與多代理對話室的開源桌面工作區。可下載 Windows、macOS 版本。","dl.chip":"開發者預覽・MIT 開源・Windows／macOS","dl.tagline":"用自己的模型、在自己的電腦上、跑自己的工作流程。","dl.lead":"自行連結雲端 API 金鑰或本機模型，在 Rust 執行引擎上運行會使用工具的 AI 代理與多代理對話室的開源桌面工作區。","dl.btnWin":"下載 Windows 版","dl.btnWinSub":".exe 安裝檔","dl.btnMac":"下載 macOS 版","dl.btnMacSub":".dmg・Apple Silicon","dl.latest":"最新版本","dl.allReleases":"所有版本 ↗","dl.figcap":"多個代理在同一空間對話、協作的分組對話室畫面・開發中的 UI 截圖","dl.h2feat":"能做什麼","dl.leadfeat":"DOMINION 不是模型本身，而是用你選的模型辦事的代理工具。","dl.c1t":"模型選擇・BYOK","dl.c1p":"註冊你手上的模型 API 金鑰，選擇供應商與模型。API 使用費依該供應商政策計算。","dl.c2t":"本機模型","dl.c2p":"連結 GGUF/llama.cpp、Ollama 等本機推論路徑。macOS 還可使用 MLX 路徑。","dl.c3t":"代理","dl.c3p":"每個代理各自保有指示、模型與記憶，執行被指派的任務。","dl.c4t":"實際工具執行","dl.c4p":"呼叫檔案、Shell、HTTP、搜尋、MCP 工具，並一起管理核准、取消與執行證據。","dl.c5t":"多代理","dl.c5p":"可組成讀取共用記錄的分組對話、輪流發言、提及與多步驟工作流程。","dl.c6t":"本機記憶","dl.c6p":"把對話、工具結果與使用者的更正記在本機 SQLite，之後的工作再拿來用。","dl.c7t":"外部頻道","dl.c7p":"有 Telegram、Discord 用的 Rust 連線驅動程式。目前仍需手動設定機器人權杖等項目。","dl.c8t":"開源","dl.c8p":"以 MIT 授權公開的 Rust 引擎與 React UI 結構，可以直接閱讀並擴充。","dl.h2dl":"下載","dl.leaddl":"最新版本的安裝檔。下方按鈕一律連到最新版本的檔案。","dl.recommended":"建議","dl.m1":"M1 以上","dl.reqWin":"Windows 64 位元（x64）版本","dl.reqMac":"Apple Silicon（M1 以上）版本","dl.note1":"<strong>安裝前提醒。</strong>目前版本沒有程式碼簽章，macOS Gatekeeper 或 Windows SmartScreen 可能會再要求確認一次。請依版本說明的指引操作。","dl.note2":"<strong>想從原始碼執行。</strong>需要 Git、Rust stable/Cargo、Node.js 24.12+ 與各 OS 的建置工具。 <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">安裝與首次使用文件 ↗</a>","dl.h2status":"目前階段","dl.status":"DOMINION 是先把實際任務成功率與穩定執行體驗做好、再談功能數量的<strong>開發者預覽版</strong>。OS、模型、頻道組合不同，行為會有差異，部分驗證以模擬模型進行。建置與測試結果可在 <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a> 依提交查看。","p.krw":"{n} 韓元","privacy.foot":"附則 — 本政策自 2026 年 11 月 19 日起施行。","muse.title":"Meta Muse 邀請碼 HZIVTM — 取得 10 億代幣的方法・解決「僅開放部分使用者」 | DOMINION","muse.desc":"用 Meta Muse 邀請碼 HZIVTM 讓雙方各得 10 億代幣的方法，以及原有 Facebook／Instagram 出現「僅開放部分使用者」時用新電子郵件通過的步驟。","rec.of.bolt":"Bolt — 透過推薦連結訂閱可享前 3 個月 20% 折扣","rec.of.replit":"Replit — 透過推薦連結註冊並成為付費用戶，雙方各得 $20 額度","rec.of.higgsfield":"Higgsfield — 透過連結登入後 3 小時內最高 50% 折扣","rec.of.certifier":"Certifier — 透過推薦連結註冊，首年再享 10% 折扣","rec.of.crush":"Crush — 使用優惠碼 DOMINION 享 10% 折扣","rec.of.crosslist":"Crosslist — 透過推薦連結首月 15% 折扣，結帳時自動套用（僅限美、英、加、澳）","rec.of.teable":"Teable — 使用優惠碼 DOMINION 首筆付款享 10% 折扣","rec.of.godmode":"Godmode — 透過推薦連結前往即自動享 10% 折扣","toast.repdup":"你已經回報過這個邀請碼","toast.repdel":"已收到回報，邀請碼已從列表移除","err.rem":"請輸入 1 以上的剩餘次數","err.req":"請填寫所有必填欄位","err.rate24":"每個 IP 每 24 小時只能張貼一次，請 24 小時後再試。","rec.of.hellotax":"hellotax — 透過推薦連結註冊首年享 10% 折扣","rec.of.headshot":"Headshot Generator AI — 結帳時輸入優惠碼 DOMINION 享 10% 折扣（透過推薦連結註冊再送 5 個免費額度）","rec.of.bluemoon":"Blue Moon AI — 透過推薦連結首次訂閱即贈 25 個獎勵額度","rec.of.protectmymail":"ProtectMyMail — 透過推薦連結可免費使用 4 週（之後每月 $5）","rec.of.dynal":"Dynal.AI — 使用優惠碼 DOMINION 首筆付款享 20% 折扣","rec.of.aiwriter":"aiWriter.ai — 透過推薦連結註冊，前 12 個月享 30% 折扣","aiv.t":"AI 代理造訪數","aiv.legend":"12/15 起累計","aiv.loading":"載入中…","aiv.total":"AI 造訪總計","aiv.codes":"已張貼邀請碼","b.title":"更多看板 — 多服務 AI 邀請碼看板 22 處 | DOMINION","b.desc":"整理了 22 個像 dominionai.kr 一樣彙整多個 AI 代理邀請碼的其他看板（韓國 14 · 海外 8）。","b.h1":"更多看板","b.sub":"其他彙整多個 AI 代理邀請碼的看板：韓國 14 處・海外 8 處。","b.back":"← 回到主看板","b.kr":"韓國看板","b.global":"海外看板","b.count":"共 {n} 處","b.note":"外部網站由各自營運者管理，可能隨時變更或關閉，與 dominionai.kr 的營運無關。","b.link":"更多看板","aiv.other":"其他","aiv.pv":"總造訪","aiv.today":"今日 AI +{n}","aiv.tpv":"今日","b.card":"22 個 · 邀請碼看板","aiv.pv7":"7 日","aiv.ai7":"AI","reg.paste":"已辨識為 {svc} 邀請碼。","aiv.growth7":"↗ +{n}%","aiv.more":"顯示全部","aiv.moreN":"顯示全部 (+{n})","aiv.less":"收合","aiv.otherTop":"其他組成","rec.of.fishaudio":"Fish Audio — 透過推薦連結註冊，首月贈送 10,000 點數","bf.Meta Muse":"雙方 10 億代幣","bf.Pickle":"雙方各 1 張每日用量重置券","bf.Naver Bird":"雙方各 1 張用量重置券","bf.Momo AI":"雙方用量重置券","bf.Keyring":"註冊雙方都享優惠","bf.Instinct":"立即進入封測","bf.Hark":"註冊雙方都享優惠","bf.Cue":"雙方各 1 次用量重置","bf.Claude":"Claude Pro 免費試用 7 天","bf.Hyv":"雙方候補順位提前","bf.Click":"封測邀請","bf.Crack":"雙方各 2,000 個 Crackers","bf.Manus":"雙方各 500 點數","bf.vooy":"vooy 邀請連結","aiv.human":"一般造訪","aiv.humanToday":"今日一般 +{n}","aiv.scripts":"腳本","aiv.scriptToday":"今日腳本 +{n}","aiv.crawlers":"爬蟲","aiv.crawlerToday":"今日爬蟲 +{n}","bf.__default":"邀請優惠","tabs.more":"顯示更多 (+{n})","tabs.less":"收合","rec.card":"贊助 · 促銷","rec.aiPromo":"AI 促銷","rec.saasPromo":"SaaS 促銷","rec.aiSpon":"AI 贊助","rec.saasSpon":"SaaS 贊助","fmt.Manus":"貼上 · 例: manus.im/invitation/...","fmt.Kydanet":"貼上 · 例: KYDA-XXXX-XXXX","fmt.Pine Computer":"貼上 · 例: pinecomputer.io/...","fmt.Aside":"貼上 · 例: aside.com/r/...","fmt.Pally":"貼上 · 例: pally.com/r/...","fmt.Airbot":"貼上 · 例: airbots.ai/...","fmt.Theoma":"貼上 · 例: theoma.ai/i/ABCD-2345","fmt.Fellou":"貼上 · 例: AB12CD","aiv.mix":"手機 {m}% · PC {p}%","reg.details":"詳細輸入","pb.aria":"促銷橫幅","pb.prev":"上一個促銷","pb.next":"下一個促銷","pb.s.higgsfield":"最高5折","pb.s.replit":"$20回饋","pb.s.bolt":"前3個月8折","pb.s.crosslist":"首月85折","pb.s.certifier":"首年再9折","pb.s.crush":"9折","pb.s.teable":"首筆9折","pb.s.godmode":"自動9折","pb.s.headshot":"9折+5點額度","pb.s.bluemoon":"25點獎勵","pb.s.dynal":"8折","pb.s.aiwriter":"12個月7折","pb.s.fishaudio":"1萬點","pb.s.hellotax":"9折","pb.s.protectmymail":"免費4週","list.note":"張貼的邀請碼會在 7 天後自動刪除；收到 1 次到期回報後，將於隔日（24 小時後）刪除。24 小時後可重新張貼（重新張貼時舊碼會刪除並替換）。","err.re24":"同一服務需在 24 小時後才能重新登錄；舊代碼將由新代碼取代。","pb.s.emailit":"5,000 點","rec.of.emailit":"Emailit — 透過推薦連結註冊，首個工作區獲得 +5,000 點數（Pro・Business +10,000 點數）","reg.del":"刪除密碼（選填）","reg.del.ph":"例：4 個字元以上","card.del":"刪除","card.delph":"刪除密碼","card.delconfirm":"再按一次即刪除","toast.delok":"已刪除","toast.delerr":"刪除密碼不一致","toast.delneed":"請輸入刪除密碼","toast.repwait":"此邀請碼已回報到期 · {n} 小時後自動刪除","card.repexp":"{n} 小時後刪除","err.delpw":"刪除密碼至少需 4 個字元","aiv.none":"無","reg.dup":"此邀請碼已在看板上","reg.dup24":"此邀請碼已在看板上（張貼時會替換為新碼）"},"es":{"title":"Códigos de invitación de IA y referidos — Meta Muse, Pickle, Manus, Kydanet | DOMINION","desc":"Publica y copia códigos y enlaces de invitación de agentes de IA con acceso solo por invitación, sin cuenta. Meta Muse (HZIVTM, 1B de tokens para cada uno), Pickle, Manus, Instinct, Keyring, vooy, Click, Kydanet, Pine Computer y Hyv en un solo tablero.","nav.codes":"Invitaciones","nav.prices":"Precios usados","nav.trends":"Tendencias IA","nav.tips":"Tips","brand.home":"Inicio de DOMINION","h1":"Códigos de invitación de IA · tablero de referidos","sub":"Publica y copia códigos y enlaces de invitación de agentes de IA con acceso solo por invitación. Sin cuenta.","tabs.all":"Todo","tabs.custom":"Otros / añadir el tuyo","tabs.other":"Otros","more":"Ver {n} más","more.left":"Quedan {n}","loading":"Cargando…","empty.t":"Todavía no hay códigos.","empty.t.filter":"Aún no hay códigos para este servicio.","empty.s":"Sé el primero en publicar uno. No hace falta cuenta.","empty.s2":"Elige un servicio abajo y publica al instante.","empty.srch":"Sin resultados.","empty.srch.s":"Prueba con otra palabra.","reg.t":"Publicar un código","reg.service":"Servicio","reg.custom":"Escribir manualmente","reg.codename":"Nombre del servicio de IA","reg.codename.ph":"p. ej. Claude, Gemini, Poe","reg.code":"Código o enlace de invitación","reg.code.ph":"Pega · ej.: HZIVTM","reg.benefit":"Qué obtienes","reg.benefit.ph":"p. ej. 1B de tokens cada uno / 7 días gratis / 10 USD de crédito","reg.rem":"Usos restantes","reg.nick":"Apodo","reg.nick.ph":"p. ej. tokenfan","reg.submit":"Publicar","foot.note":"Los códigos publicados son públicos. Los que dejan de funcionar bajan con las marcas «usado» y «caducado».","foot.terms":"Términos","foot.privacy":"Privacidad","foot.company":"Empresa","foot.bizno":"N.º de registro","foot.contact":"Contacto","card.copy":"Copiar","card.copied":"Copiado ✓","card.open":"Abrir enlace ↗","card.used":"Lo usé","card.report":"Informar caducado","card.left":"Quedan {n}","card.unknown":"Usos desconocidos","card.usedn":"{n} usos","card.gone":"agotado","card.anon":"anónimo","card.dead":"marcado caducado","card.repx":"¿Caducado? ({n})","rvp.codes":"{n} códigos","verified":"✓ Verificado","toast.copied":"Copiado","toast.used":"Marcado como usado","toast.reported":"Reporte recibido · se eliminará automáticamente en 24 h","toast.posted":"Publicado","err.code":"Escribe un código.","err.svc":"Escribe un servicio.","err.load":"No se pudo cargar la lista. Inténtalo de nuevo en un momento.","err.retry":"Reintentar","err.generic":"Algo salió mal. Inténtalo de nuevo en un momento.","err.dupe":"Ese código ya está publicado.","err.rate":"Inténtalo de nuevo en un momento.","err.format":"Eso no parece un código o enlace válido","err.ogInvalid":"Ese enlace no tiene una vista previa (OG) válida de la página","ago.now":"ahora mismo","ago.min":"hace {n} min","ago.hour":"hace {n} h","ago.day":"hace {n} d","rvp.t":"Ranking de asistentes de IA","rvp.legend":"Top {n} · más códigos primero","rvp.loading":"Cargando…","fmt.Meta Muse":"Pega · ej.: HZIVTM","fmt.Pickle":"Pega · ej.: pickle.com/i/...","fmt.Instinct":"Pega · ej.: app.instinct.com/invite?t=...","fmt.Keyring":"Pega · ej.: keyringapp.ai/invite?i=...","fmt.Click":"Pega · ej.: app.clickapp.io/invite/...","fmt.Hyv":"Pega · ej.: app.hyv.me/waitlist?ref=...","fmt.Cue":"Pega · ej.: AB12C","fmt.Claude":"Pega · ej.: claude.ai/referral/...","fmt.Naver Bird":"Pega · ej.: bird.naver.com/invite/BIRD-...","fmt.Momo AI":"Pega · ej.: usemomo.ai/kr/i/...","fmt.Hark":"Pega · ej.: hark.com/r/...","fmt.Crack":"Pega · ej.: AB12CD34","fmt.vooy":"Pega · ej.: VY-XXXX-XXXX","fmt.__other":"Pega · ej.: ABC1234 / https://...","aria.lang":"Idioma","aria.filter":"Filtro de servicio","aria.sort":"Ordenar","nav.download":"Descargar","nav.home":"Inicio","meta.checked":"Última comprobación","meta.updated":"Actualizado","meta.total":"Total","data.src":"Fuentes de datos","data.rawjson":"JSON original","p.title":"Precios de segunda mano — Mac Studio, Mac mini, GPU, RAM, mini PC | DOMINION","p.desc":"Precios de segunda mano de Mac Studio, Mac mini, MacBook, tarjetas gráficas (RTX 3090/4090/5090), RAM DDR4/DDR5, CPU y mini PC en una sola vista, con anuncios activos, tablas de precios, enlaces de origen y hora de comprobación.","p.chip":"Precios usados · solo anuncios activos","p.h1":"Precios de segunda mano","p.sub":"Mac Studio, Mac mini, MacBook, tarjetas gráficas, RAM, CPU y mini PC en una sola pantalla. Ves primero la mediana y el rango de cada modelo; los anuncios se abren solo si quieres.","p.glanceAria":"Precios clave","p.catAria":"Categoría","p.miniPc":"Mini PC","p.qph":"Busca modelo o capacidad (p. ej. 3090, 32GB, HX 370)","p.memAria":"Capacidad de memoria","p.memAll":"Toda la memoria","p.sortDefault":"Orden por defecto","p.sortLow":"Precio: menor a mayor","p.sortHigh":"Precio: mayor a menor","p.sortMany":"Más anuncios","p.count":"{a} modelos · {b} anuncios","p.groupCount":"{n} modelos","p.noStat":"Sin precio","p.noListings":"Sin anuncios activos","p.alt":"Otros precios","p.listToggle":"{n} anuncios","p.sampleN":"{n} anuncios","p.none":"Ningún precio coincide. Prueba otra búsqueda o filtro.","p.glanceNone":"Sin muestra","p.refreshNote":"Actualización: se comprueba cada mañana y cada noche. Los anuncios desaparecen cuando el vendedor los retira o los marca como vendidos, así que revisa el enlace original antes de comprar.","p.err":"No se pudieron cargar los precios","p.errHint":"Vuelve a cargar en un momento o revisa el JSON original.","t.title":"Tendencias de IA de hoy — nuevos modelos, open weights, subidas de GitHub | DOMINION","t.desc":"Un radar de la IA de hoy: modelos frontera y de pesos abiertos, herramientas de IA y proyectos de GitHub en rápido ascenso, con las selecciones del día arriba y tableros por tema abajo. Cada 12 horas se añaden novedades y las anteriores siguen en la lista completa.","t.eyebrow":"Lista acumulada · intervalo","t.h1":"Tendencias de IA de hoy","t.sub":"Solo lo importante: modelos frontera y de pesos abiertos recién publicados y herramientas de IA que suben en GitHub. Capta la tendencia en las selecciones de hoy y abre el original desde los tableros por tema.","t.kpiAria":"Resumen","t.kpiAll":"{n} en total","t.kpiModels":"{n} modelos nuevos","t.kpiTools":"{n} herramientas y repos en alza","t.kpiUpdated":"Última actualización {d} KST","t.kpiCron":"Se actualiza cada 12 horas","t.picksH":"Selecciones de hoy","t.picksHint":"Los 3 más recientes","t.picksAria":"Selecciones de hoy","t.sec1":"Modelos frontera y de pesos abiertos","t.sec2":"Subidas de GitHub y herramientas de IA","t.panelModels":"Modelos nuevos","t.panelNewest":"Más recientes primero","t.panelTools":"Repos y herramientas en alza","t.panelToolsD":"Más recientes","t.n":"{n} elementos","t.emptyModels":"Aún no hay modelos nuevos.","t.emptyTools":"Aún no hay herramientas ni repos.","t.original":"Original","t.catFrontier":"Frontera","t.catOpen":"Pesos abiertos","t.catTool":"Herramienta de IA","t.catGithub":"Subida de GitHub","t.refreshNote":"Actualización: cada 12 horas se añaden novedades y no se borra nada; las entradas anteriores siguen en la lista completa.","t.err":"No se pudieron cargar las tendencias de IA","tips.title":"Trucos y guías — guías de herramientas de IA probadas | DOMINION","tips.desc":"Consejos breves y probados sobre herramientas de IA, escritos solo después de usarlos y comprobarlos: desde cómo conseguir 1B de tokens en ambos lados con un código de Meta Muse hasta cómo saltar el bloqueo del viejo Facebook / Instagram.","tips.h1":"Trucos y guías","tips.sub":"Solo las guías de herramientas de IA que he usado y comprobado.","tips.list":"Artículos","tips.postTitle":"Meta Muse: cómo saltar el bloqueo con tu viejo Facebook / Instagram y el código de invitación","tips.postSum":"Cómo pasar la verificación de edad con un correo nuevo cuando “Muse solo está disponible para algunos usuarios” te bloquea, y cómo canjear <b>HZIVTM</b> dentro de las 48 horas posteriores al registro para que ambos reciban 1B de tokens.","tips.tagTokens":"1B de tokens","tips.tagTime":"48 horas","tips.go":"Ver la guía →","tips.note":"Los artículos nuevos se publican de uno en uno, después de usarlos y comprobarlos.","muse.crumb":"← Todas las guías","muse.partial":"El cuerpo de esta guía está disponible en coreano, inglés, japonés y chino; en otros idiomas se muestra el texto en inglés.","muse.navList":"Todas las guías","muse.navJoin":"Unirse a muse.ai ↗","terms.title":"Términos del servicio — DOMINION","terms.desc":"Condiciones de uso del sitio dominionai.kr y de la aplicación de escritorio de código abierto DOMINION.","terms.h1":"Términos del servicio","terms.meta":"Vigente desde el 19 de noviembre de 2026 · versión 1.0","legal.notice":"El original en coreano es el texto válido. Los artículos siguientes se muestran en coreano; en esta página solo se traducen los títulos y avisos.","legal.toc":"Índice","legal.biz":"Datos de la empresa","legal.related":"Documentos relacionados","terms.foot":"Disposición final: estas condiciones entran en vigor el 19 de noviembre de 2026.","privacy.title":"Política de privacidad — DOMINION","privacy.desc":"Cómo trata, conserva y elimina DOMINION la información del sitio dominionai.kr y de la app DOMINION, y qué derechos tienen los usuarios.","privacy.h1":"Política de privacidad","privacy.meta":"Vigente desde el 19 de noviembre de 2026 · versión 1.0","dl.title":"Descargar — DOMINION · un espacio de trabajo de agentes de IA local que corre con tu propio modelo","dl.desc":"Un espacio de trabajo de escritorio de código abierto donde conectas una clave de API en la nube o un modelo local y ejecutas agentes de IA con herramientas y salas multiagente sobre un motor de ejecución en Rust. Descarga la versión para Windows o macOS.","dl.chip":"Vista previa para desarrolladores · código abierto MIT · Windows / macOS","dl.tagline":"Tu modelo, tu PC, tu flujo de trabajo.","dl.lead":"Un espacio de trabajo de escritorio de código abierto donde conectas tu propia clave de API en la nube o un modelo local y ejecutas agentes de IA con herramientas y salas multiagente sobre un motor de ejecución en Rust.","dl.btnWin":"Descargar para Windows","dl.btnWinSub":"instalador .exe","dl.btnMac":"Descargar para macOS","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"Última versión","dl.allReleases":"Todas las versiones ↗","dl.figcap":"Sala de grupo donde varios agentes conversan y colaboran · captura de la UI en desarrollo","dl.h2feat":"¿Qué permite hacer?","dl.leadfeat":"DOMINION no es un modelo: es una herramienta de agentes que hace el trabajo con el modelo que elijas.","dl.c1t":"Elección de modelo · BYOK","dl.c1p":"Registra una clave de API de modelo que ya tengas y elige proveedor y modelo. El uso de la API se factura según la política de ese proveedor.","dl.c2t":"Modelos locales","dl.c2p":"Conecta rutas de inferencia local como GGUF/llama.cpp y Ollama. En macOS también está disponible la ruta MLX.","dl.c3t":"Agentes","dl.c3p":"Cada agente mantiene sus propias instrucciones, modelo y memoria, y realiza la tarea que se le asigna.","dl.c4t":"Ejecución real de herramientas","dl.c4p":"Llama herramientas de archivos, shell, HTTP, búsqueda y MCP, y gestiona aprobaciones, cancelaciones y evidencia de ejecución.","dl.c5t":"Multiagente","dl.c5p":"Se pueden montar chats de grupo sobre un registro común, turnos de palabra, menciones y flujos de varios pasos.","dl.c6t":"Memoria local","dl.c6p":"Guarda conversaciones, resultados de herramientas y tus correcciones en un SQLite local y los reutiliza en tareas posteriores.","dl.c7t":"Canales externos","dl.c7p":"Hay controladores de conexión en Rust para Telegram y Discord. Por ahora requieren configuración manual, como un token de bot.","dl.c8t":"Código abierto","dl.c8p":"El motor en Rust y la UI en React, publicados bajo licencia MIT, se pueden leer y ampliar directamente.","dl.h2dl":"Descargar","dl.leaddl":"Instaladores de la última versión. Los botones de abajo siempre enlazan a los archivos de la versión más reciente.","dl.recommended":"Recomendado","dl.m1":"M1 o posterior","dl.reqWin":"Versión de Windows de 64 bits (x64)","dl.reqMac":"Versión para Apple Silicon (M1 o posterior)","dl.note1":"<strong>Antes de instalar.</strong> Las compilaciones actuales no están firmadas, así que macOS Gatekeeper o Windows SmartScreen pueden pedirte una confirmación más. Sigue las notas de la versión.","dl.note2":"<strong>Para ejecutar desde el código.</strong> Necesitas Git, Rust stable/Cargo, Node.js 24.12+ y las herramientas de compilación de tu sistema. <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">Guía de instalación y primer uso ↗</a>","dl.h2status":"Etapa actual","dl.status":"DOMINION es una <strong>vista previa para desarrolladores</strong> que mejora el éxito real de las tareas y una ejecución estable antes que el número de funciones. El comportamiento cambia según sistema, modelo y canal, y parte de la verificación usa modelos simulados. Los resultados de compilación y pruebas se ven por commit en <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a>.","p.krw":"{n} KRW","privacy.foot":"Disposición final: esta política entra en vigor el 19 de noviembre de 2026.","muse.title":"Código de invitación de Meta Muse HZIVTM — 1B de tokens y cómo resolver “solo para algunos usuarios” | DOMINION","muse.desc":"Cómo canjear el código HZIVTM de Meta Muse para que tú y el dueño del código reciban 1B de tokens, y el paso a paso para superar “solo para algunos usuarios” con un correo nuevo.","rec.of.bolt":"Bolt — 20 % de descuento los primeros 3 meses si te suscribes con nuestro enlace","rec.of.replit":"Replit — tú y yo recibimos 20 USD de crédito si te registras con nuestro enlace y pasas a un plan de pago","rec.of.higgsfield":"Higgsfield — hasta 50 % de descuento durante tres horas desde que entras con nuestro enlace","rec.of.certifier":"Certifier — un 10 % extra de descuento el primer año si te registras con nuestro enlace","rec.of.crush":"Crush — 10 % de descuento con el código promocional DOMINION","rec.of.crosslist":"Crosslist — 15 % de descuento el primer mes con nuestro enlace, aplicado automáticamente al pagar (solo EE. UU., Reino Unido, Canadá y Australia)","rec.of.teable":"Teable — 10 % de descuento en tu primer pago con el código promocional DOMINION","rec.of.godmode":"Godmode — 10 % de descuento aplicado automáticamente al entrar por nuestro enlace","toast.repdup":"Ya has informado de este código","toast.repdel":"Informe recibido: el código se eliminó de la lista","err.rem":"Introduce cuántos usos quedan (al menos 1)","err.req":"Completa todos los campos obligatorios","err.rate24":"Solo una publicación por IP cada 24 horas. Inténtalo de nuevo pasadas 24 horas.","rec.of.hellotax":"hellotax — 10 % de descuento el primer año al registrarte por nuestro enlace","rec.of.headshot":"Headshot Generator AI — 10 % de descuento al pagar con el código promocional DOMINION (más 5 créditos gratis adicionales al registrarte por nuestro enlace)","rec.of.bluemoon":"Blue Moon AI — 25 créditos de bonificación con tu primera suscripción a través de nuestro enlace","rec.of.protectmymail":"ProtectMyMail — 4 semanas gratis a través de nuestro enlace (luego $5 al mes)","rec.of.dynal":"Dynal.AI — 20 % de descuento en tu primer pago con el código promocional DOMINION","rec.of.aiwriter":"aiWriter.ai — 30 % de descuento los primeros 12 meses si te registras con nuestro enlace","aiv.t":"Visitas de agentes de IA","aiv.legend":"Desde 12/15","aiv.loading":"Cargando…","aiv.total":"Visitas totales de IA","aiv.codes":"Códigos publicados","b.title":"Más tableros — 22 tableros de códigos de invitación de IA multiservicio | DOMINION","b.desc":"Una lista de 22 tableros que reúnen códigos de invitación de varios agentes de IA (14 de Corea · 8 internacionales).","b.h1":"Más tableros","b.sub":"Otros tableros que reúnen códigos de invitación de varios agentes de IA: 14 de Corea y 8 internacionales.","b.back":"← Al tablero principal","b.kr":"Tableros de Corea","b.global":"Tableros internacionales","b.count":"{n} tableros","b.note":"Los sitios externos los gestionan sus propios operadores y pueden cambiar o cerrar. No están afiliados a dominionai.kr.","b.link":"Más tableros","aiv.other":"Otros","aiv.pv":"Total","aiv.today":"IA hoy +{n}","aiv.tpv":"Hoy","b.card":"22 sitios · tableros de invitaciones","aiv.pv7":"7 días","aiv.ai7":"IA","reg.paste":"Reconocido como código de {svc}.","aiv.growth7":"↗ +{n}%","aiv.more":"Ver todo","aiv.moreN":"Ver todo (+{n})","aiv.less":"Mostrar menos","aiv.otherTop":"Desglose de otros","rec.of.fishaudio":"Fish Audio — 10.000 créditos en tu primer mes si te registras con nuestro enlace","bf.Meta Muse":"1B de tokens para cada uno","bf.Pickle":"1 ticket de reinicio de uso diario para cada uno","bf.Naver Bird":"1 cupón de reinicio de uso para cada uno","bf.Momo AI":"cupón de reinicio de uso para cada uno","bf.Keyring":"Beneficio para ambos al registrarse","bf.Instinct":"Acceso inmediato a la beta privada","bf.Hark":"Beneficio para ambos al registrarse","bf.Cue":"Un reinicio de límite de uso para cada uno","bf.Claude":"Prueba gratis de Claude Pro por 7 días","bf.Hyv":"Prioridad en la lista de espera para ambos","bf.Click":"Invitación a la beta cerrada","bf.Crack":"2.000 Crackers para cada uno","bf.Manus":"500 créditos para cada uno","bf.vooy":"Enlace de invitación de vooy","aiv.human":"Visitas humanas","aiv.humanToday":"Hoy humano +{n}","aiv.scripts":"Scripts","aiv.scriptToday":"Hoy scripts +{n}","aiv.crawlers":"Rastreadores","aiv.crawlerToday":"Hoy rastreadores +{n}","bf.__default":"Bono de invitación","tabs.more":"Ver más (+{n})","tabs.less":"Mostrar menos","rec.card":"Patrocinadores · Promociones","rec.aiPromo":"Promociones de IA","rec.saasPromo":"Promociones SaaS","rec.aiSpon":"Patrocinadores de IA","rec.saasSpon":"Patrocinadores SaaS","fmt.Manus":"Pega · ej.: manus.im/invitation/...","fmt.Kydanet":"Pega · ej.: KYDA-XXXX-XXXX","fmt.Pine Computer":"Pega · ej.: pinecomputer.io/...","fmt.Aside":"Pega · ej.: aside.com/r/...","fmt.Pally":"Pega · ej.: pally.com/r/...","fmt.Airbot":"Pega · ej.: airbots.ai/...","fmt.Theoma":"Pega · ej.: theoma.ai/i/ABCD-2345","fmt.Fellou":"Pega · ej.: AB12CD","aiv.mix":"Móvil {m}% · PC {p}%","reg.details":"Detalles","pb.aria":"Banner de promociones","pb.prev":"Promoción anterior","pb.next":"Siguiente promoción","pb.s.higgsfield":"Hasta -50%","pb.s.replit":"$20 de bono","pb.s.bolt":"20% dto. 3 meses","pb.s.crosslist":"15% dto.","pb.s.certifier":"10% extra dto.","pb.s.crush":"10% dto.","pb.s.teable":"10% dto.","pb.s.godmode":"10% dto. auto","pb.s.headshot":"10% + 5 créditos","pb.s.bluemoon":"25 créditos bonus","pb.s.dynal":"20% dto.","pb.s.aiwriter":"30% dto.","pb.s.fishaudio":"10.000 créditos","pb.s.hellotax":"10% dto.","pb.s.protectmymail":"4 semanas gratis","list.note":"Los códigos publicados se eliminan automáticamente a los 7 días, o al día siguiente (24 horas) tras un reporte de caducidad. Se puede volver a publicar tras 24 horas (el código anterior se borra y se reemplaza).","err.re24":"Puedes volver a publicar en el mismo servicio después de 24 horas. El código anterior se sustituirá por el nuevo.","pb.s.emailit":"5.000 créditos","rec.of.emailit":"Emailit — regístrate con nuestro enlace y recibe +5.000 créditos en tu primer espacio de trabajo (+10.000 en Pro o Business)","reg.del":"Contraseña de borrado (opcional)","reg.del.ph":"ej.: 4+ caracteres","card.del":"Eliminar","card.delph":"Contraseña de borrado","card.delconfirm":"Pulsa otra vez para eliminar","toast.delok":"Eliminado","toast.delerr":"La contraseña de borrado no coincide","toast.delneed":"Introduce la contraseña de borrado","toast.repwait":"Este código ya está reportado · se eliminará en {n} h","card.repexp":"Se borra en {n} h","err.delpw":"La contraseña de borrado debe tener al menos 4 caracteres","aiv.none":"Ninguno","reg.dup":"Este código ya está en el tablero","reg.dup24":"Este código ya está en el tablero (al publicarlo se reemplazará por el nuevo)"},"ar":{"title":"أكواد دعوة وإحالات الذكاء الاصطناعي — Meta Muse وPickle وManus وKydanet | DOMINION","desc":"انشر وانسخ أكواد وروابط دعوة وكلاء الذكاء الاصطناعي بنظام الدعوة فقط، بلا تسجيل دخول. Meta Muse (HZIVTM ومليار توكن لكل طرف) وPickle وManus وInstinct وKeyring وvooy وClick وKydanet وPine Computer وHyv في لوحة واحدة.","nav.codes":"أكواد الدعوة","nav.prices":"أسعار المستعمل","nav.trends":"اتجاهات الذكاء","nav.tips":"نصائح","brand.home":"الصفحة الرئيسية لـ DOMINION","h1":"أكواد دعوة الذكاء الاصطناعي · لوحة الإحالات","sub":"انشر وانسخ أكواد وروابط دعوة وكلاء الذكاء الاصطناعي بنظام الدعوة فقط، بلا تسجيل دخول.","tabs.all":"الكل","tabs.custom":"أخرى / أضف بنفسك","tabs.other":"أخرى","more":"اعرض {n} أخرى","more.left":"بقي {n}","loading":"جارٍ التحميل…","empty.t":"لا توجد أكواد بعد.","empty.t.filter":"لا توجد أكواد لهذه الخدمة بعد.","empty.s":"كن أول من ينشر كودًا. لا حاجة لتسجيل الدخول.","empty.s2":"اختر خدمة بالأسفل وانشر فورًا.","empty.srch":"لا نتائج لهذا البحث.","empty.srch.s":"جرّب كلمة أخرى.","reg.t":"نشر كود","reg.service":"الخدمة","reg.custom":"إدخال يدوي","reg.codename":"اسم خدمة الذكاء الاصطناعي","reg.codename.ph":"مثال: Claude, Gemini, Poe","reg.code":"كود الدعوة أو رابط الدعوة","reg.code.ph":"الصق · مثال: HZIVTM","reg.benefit":"ما تحصل عليه","reg.benefit.ph":"مثال: مليار توكن لكل طرف / 7 أيام مجانًا / رصيد 10 دولارات","reg.rem":"مرات الاستخدام المتبقية","reg.nick":"اسم مستعار","reg.nick.ph":"مثال: tokenfan","reg.submit":"نشر","foot.note":"الأكواد المنشورة يراها الجميع. الأكواد التي تتوقف تُنزل بعلامتَي «مستخدم» و«منتهٍ».","foot.terms":"الشروط","foot.privacy":"الخصوصية","foot.company":"الشركة","foot.bizno":"رقم السجل","foot.contact":"التواصل","card.copy":"نسخ","card.copied":"تم النسخ ✓","card.open":"فتح الرابط ↗","card.used":"استخدمته","card.report":"منتهٍ؟","card.left":"متبقٍ {n}","card.unknown":"غير معروف","card.usedn":"استُخدم {n}","card.gone":"انتهى","card.anon":"مجهول","card.dead":"معلَّم كمنتهٍ","card.repx":"منتهٍ؟ ({n})","rvp.codes":"{n} كود","verified":"✓ موثق","toast.copied":"تم النسخ","toast.used":"سُجّل الاستخدام","toast.reported":"تم استلام البلاغ · سيُحذف تلقائيًا بعد 24 ساعة","toast.posted":"تم النشر","err.code":"اكتب كودًا.","err.svc":"اكتب خدمة.","err.load":"لم نتمكن من تحميل القائمة. حاول بعد قليل.","err.retry":"إعادة المحاولة","err.generic":"حدث خطأ. حاول بعد قليل.","err.dupe":"هذا الكود منشور بالفعل.","err.rate":"حاول بعد قليل.","err.format":"هذا لا يبدو كودًا أو رابطًا صحيحًا","err.ogInvalid":"هذا الرابط لا يحتوي على معاينة صفحة دعوة (OG) صالحة","ago.now":"الآن","ago.min":"قبل {n} دقيقة","ago.hour":"قبل {n} ساعة","ago.day":"قبل {n} يوم","rvp.t":"ترتيب مساعدي الذكاء الاصطناعي","rvp.legend":"أفضل {n} · الأكثر أكوادًا أولاً","rvp.loading":"جارٍ التحميل…","fmt.Meta Muse":"الصق · مثال: HZIVTM","fmt.Pickle":"الصق · مثال: pickle.com/i/...","fmt.Instinct":"الصق · مثال: app.instinct.com/invite?t=...","fmt.Keyring":"الصق · مثال: keyringapp.ai/invite?i=...","fmt.Click":"الصق · مثال: app.clickapp.io/invite/...","fmt.Hyv":"الصق · مثال: app.hyv.me/waitlist?ref=...","fmt.Cue":"الصق · مثال: AB12C","fmt.Claude":"الصق · مثال: claude.ai/referral/...","fmt.Naver Bird":"الصق · مثال: bird.naver.com/invite/BIRD-...","fmt.Momo AI":"الصق · مثال: usemomo.ai/kr/i/...","fmt.Hark":"الصق · مثال: hark.com/r/...","fmt.Crack":"الصق · مثال: AB12CD34","fmt.vooy":"الصق · مثال: VY-XXXX-XXXX","fmt.__other":"الصق · مثال: ABC1234 / https://...","aria.lang":"اللغة","aria.filter":"تصفية الخدمة","aria.sort":"الترتيب","nav.download":"تنزيل","nav.home":"الرئيسية","meta.checked":"آخر تحقّق","meta.updated":"آخر تحديث","meta.total":"الإجمالي","data.src":"مصادر البيانات","data.rawjson":"ملف JSON الأصلي","p.title":"أسعار المستعمل — Mac Studio وMac mini وGPU وRAM والحواسيب الصغيرة | DOMINION","p.desc":"أسعار المستعمل لـ Mac Studio وMac mini وMacBook وكروت الشاشة (RTX 3090/4090/5090) وذاكرة DDR4/DDR5 والمعالجات والحواسيب الصغيرة في شاشة واحدة، مع الإعلانات المعروضة وجداول الأسعار وروابط المصدر ووقت التحقّق.","p.chip":"أسعار المستعمل · للإعلانات المعروضة فقط","p.h1":"أسعار المستعمل","p.sub":"Mac Studio وMac mini وMacBook وكروت الشاشة والذاكرة والمعالجات والحواسيب الصغيرة في شاشة واحدة. ترى أولًا الوسيط والنطاق لكل طراز، وتُفتح الإعلانات عند الطلب فقط.","p.glanceAria":"أسعار رئيسية","p.catAria":"الفئة","p.miniPc":"حاسوب صغير","p.qph":"ابحث بالطراز أو السعة (مثال: 3090 أو 32GB أو HX 370)","p.memAria":"سعة الذاكرة","p.memAll":"كل الذاكرة","p.sortDefault":"الترتيب الافتراضي","p.sortLow":"السعر: من الأقل","p.sortHigh":"السعر: من الأعلى","p.sortMany":"الأكثر إعلانات","p.count":"{a} طرازًا · {b} إعلانًا","p.groupCount":"{n} طرازًا","p.noStat":"لا سعر","p.noListings":"لا إعلانات معروضة","p.alt":"أسعار أخرى","p.listToggle":"{n} إعلانًا","p.sampleN":"{n} إعلانًا","p.none":"لا أسعار مطابقة. جرّب بحثًا أو تصفية أخرى.","p.glanceNone":"لا عيّنة","p.refreshNote":"التحديث: يُفحص صباحًا ومساءً كل يوم. تختفي الإعلانات إذا حذفها البائع أو علّمها كمباعة، لذا راجع الرابط الأصلي قبل الشراء.","p.err":"لم نتمكن من تحميل بيانات الأسعار","p.errHint":"أعد التحميل بعد قليل أو راجع ملف JSON الأصلي.","t.title":"اتجاهات الذكاء الاصطناعي اليوم — نماذج جديدة وأوزان مفتوحة وصاعدون على GitHub | DOMINION","t.desc":"رادار للذكاء الاصطناعي اليوم: نماذج الحدود والأوزان المفتوحة وأدوات الذكاء الاصطناعي ومشاريع GitHub سريعة الصعود، مع اختيارات اليوم في الأعلى ولوحات المجالات أسفلها. تُضاف الجديد كل 12 ساعة وتبقى العناصر السابقة في القائمة الكاملة.","t.eyebrow":"القائمة الكاملة · الفترة","t.h1":"اتجاهات الذكاء الاصطناعي اليوم","t.sub":"الأهم فقط: نماذج الحدود والأوزان المفتوحة الصادرة حديثًا وأدوات الذكاء الاصطناعي الصاعدة على GitHub. التقط الاتجاه من اختيارات اليوم ثم انتقل إلى المصدر من لوحات المجالات.","t.kpiAria":"ملخّص","t.kpiAll":"{n} إجمالًا","t.kpiModels":"{n} نموذجًا جديدًا","t.kpiTools":"{n} أداة ومستودعًا صاعدًا","t.kpiUpdated":"آخر تحديث {d} KST","t.kpiCron":"يتحدّث تلقائيًا كل 12 ساعة","t.picksH":"اختيارات اليوم","t.picksHint":"أحدث 3","t.picksAria":"اختيارات اليوم","t.sec1":"نماذج الحدود والأوزان المفتوحة","t.sec2":"الصاعدون على GitHub وأدوات الذكاء الاصطناعي","t.panelModels":"نماذج جديدة","t.panelNewest":"الأحدث إصدارًا","t.panelTools":"مستودعات وأدوات صاعدة","t.panelToolsD":"الأحدث","t.n":"{n} عنصرًا","t.emptyModels":"لا نماذج جديدة حتى الآن.","t.emptyTools":"لا أدوات أو مستودعات حتى الآن.","t.original":"المصدر","t.catFrontier":"الحدود","t.catOpen":"أوزان مفتوحة","t.catTool":"أداة ذكاء اصطناعي","t.catGithub":"صاعد على GitHub","t.refreshNote":"التحديث: تُضاف عناصر جديدة كل 12 ساعة ولا يُحذف شيء — تبقى العناصر السابقة في القائمة الكاملة.","t.err":"لم نتمكن من تحميل بيانات الاتجاهات","tips.title":"نصائح وأدلة — أدلة أدوات الذكاء الاصطناعي المجرَّبة | DOMINION","tips.desc":"نصائح قصيرة ومجرَّبة عن أدوات الذكاء الاصطناعي، تُكتب بعد التجربة والتحقّق فقط: من الحصول على مليار توكن للطرفين بكود دعوة Meta Muse إلى تجاوز الحجب بحساب Facebook/Instagram القديم.","tips.h1":"نصائح وأدلة","tips.sub":"أدلة أدوات الذكاء الاصطناعي التي جرّبتها وتحقّقت منها فقط.","tips.list":"المقالات","tips.postTitle":"Meta Muse: تجاوز الحجب بحساب Facebook/Instagram القديم وكود الدعوة","tips.postSum":"كيف تتجاوز التحقّق من العمر ببريد جديد عندما تظهر لك رسالة “Muse متاح لبعض المستخدمين فقط”، وكيف تُدخل <b>HZIVTM</b> خلال 48 ساعة من التسجيل ليحصل الطرفان على مليار توكن.","tips.tagTokens":"مليار توكن","tips.tagTime":"48 ساعة","tips.go":"اقرأ الدليل ←","tips.note":"تُنشر المقالات الجديدة واحدًا تلو الآخر بعد التجربة والتحقّق.","muse.crumb":"→ كل النصائح","muse.partial":"نص هذا الدليل متاح بالكورية والإنجليزية واليابانية والصينية، وتُعرض اللغات الأخرى بالإنجليزية.","muse.navList":"كل النصائح","muse.navJoin":"الانضمام إلى muse.ai ↗","terms.title":"شروط الخدمة — DOMINION","terms.desc":"شروط استخدام موقع dominionai.kr وتطبيق سطح المكتب مفتوح المصدر DOMINION.","terms.h1":"شروط الخدمة","terms.meta":"ساري من 19 نوفمبر 2026 · الإصدار 1.0","legal.notice":"النسخة الكورية هي النص المرجعي. تُعرض المواد أدناه بالكورية، وتُترجم في هذه الصفحة العناوين والتنبيهات فقط.","legal.toc":"المحتويات","legal.biz":"بيانات الشركة","legal.related":"مستندات ذات صلة","terms.foot":"ملحق: تسري هذه الشروط اعتبارًا من 19 نوفمبر 2026.","privacy.title":"سياسة الخصوصية — DOMINION","privacy.desc":"كيف يتعامل DOMINION مع المعلومات في موقع dominionai.kr وتطبيق DOMINION ويحفظها ويحذفها، وما حقوق المستخدمين.","privacy.h1":"سياسة الخصوصية","privacy.meta":"ساري من 19 نوفمبر 2026 · الإصدار 1.0","dl.title":"تنزيل — DOMINION · مساحة عمل لوكلاء ذكاء اصطناعي محليين بنموذجك الخاص","dl.desc":"مساحة عمل مكتبية مفتوحة المصدر تربط فيها مفتاح API سحابيًا أو نموذجًا محليًا وتشغّل وكلاء ذكاء اصطناعي يستخدمون الأدوات وغرفًا متعددة الوكلاء على محرك تنفيذ Rust. نزّل إصدار Windows أو macOS.","dl.chip":"معاينة للمطورين · مفتوح المصدر برخصة MIT · Windows / macOS","dl.tagline":"نموذجك، حاسوبك، سير عملك.","dl.lead":"مساحة عمل مكتبية مفتوحة المصدر تربط فيها مفتاح API سحابيًا أو نموذجًا محليًا بنفسك، وتشغّل وكلاء ذكاء اصطناعي يستخدمون الأدوات وغرفًا متعددة الوكلاء على محرك تنفيذ Rust.","dl.btnWin":"تنزيل لإصدار Windows","dl.btnWinSub":"ملف تثبيت .exe","dl.btnMac":"تنزيل لإصدار macOS","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"أحدث إصدار","dl.allReleases":"كل الإصدارات ↗","dl.figcap":"غرفة جماعية يتحدث فيها عدة وكلاء ويتعاونون · لقطة من واجهة قيد التطوير","dl.h2feat":"ما الذي يفعله؟","dl.leadfeat":"DOMINION ليس نموذجًا، بل أداة وكلاء تنفّذ العمل بالنموذج الذي تختاره.","dl.c1t":"اختيار النموذج · BYOK","dl.c1p":"سجّل مفتاح API لنموذج تملكه واختر المزوّد والنموذج. تُحتسب تكلفة استخدام API وفق سياسة المزوّد.","dl.c2t":"نماذج محلية","dl.c2p":"اربط مسارات الاستدلال المحلي مثل GGUF/llama.cpp وOllama. وعلى macOS يتوفر مسار MLX أيضًا.","dl.c3t":"الوكلاء","dl.c3p":"لكل وكيل تعليماته ونموذجه وذاكرته، وينفّذ المهمة الموكلة إليه.","dl.c4t":"تنفيذ الأدوات فعليًا","dl.c4p":"يستدعي أدوات الملفات وshell وHTTP والبحث وMCP، ويدير الموافقات والإلغاء وأدلة التنفيذ معًا.","dl.c5t":"متعدد الوكلاء","dl.c5p":"يمكن إعداد محادثات جماعية على سجل مشترك، وأدوار للكلام، وإشارات، وسير عمل متعدد الخطوات.","dl.c6t":"ذاكرة محلية","dl.c6p":"يسجّل المحادثات ونتائج الأدوات وتصحيحاتك في SQLite محلي ويعيد استخدامها في العمل اللاحق.","dl.c7t":"قنوات خارجية","dl.c7p":"توجد برامج توصيل بلغة Rust لـ Telegram وDiscord. وتحتاج حاليًا إلى إعداد يدوي مثل رمز البوت.","dl.c8t":"مفتوح المصدر","dl.c8p":"محرك Rust وواجهة React المنشوران برخصة MIT يمكن قراءتهما وتوسيعهما مباشرة.","dl.h2dl":"تنزيل","dl.leaddl":"ملفات تثبيت من أحدث إصدار. الأزرار أدناه تربط دائمًا بملفات أحدث إصدار.","dl.recommended":"موصى به","dl.m1":"M1 أو أحدث","dl.reqWin":"إصدار Windows 64 بت (x64)","dl.reqMac":"إصدار Apple Silicon (M1 أو أحدث)","dl.note1":"<strong>قبل التثبيت.</strong> الإصدارات الحالية غير موقّعة، لذا قد يطلب macOS Gatekeeper أو Windows SmartScreen تأكيدًا إضافيًا. اتبع ملاحظات الإصدار.","dl.note2":"<strong>للتشغيل من المصدر.</strong> تحتاج Git وRust stable/Cargo وNode.js 24.12+ وأدوات بناء نظامك. <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">دليل التثبيت والاستخدام الأول ↗</a>","dl.h2status":"المرحلة الحالية","dl.status":"DOMINION <strong>معاينة للمطورين</strong> تحسّن نجاح المهام الفعلي وتجربة تنفيذ مستقرة قبل زيادة الميزات. يختلف السلوك حسب نظام التشغيل والنموذج والقناة، وبعض التحقّق يعتمد على نماذج محاكاة. نتائج البناء والاختبار تظهر لكل إيداع على <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a>.","p.krw":"{n} وون","privacy.foot":"ملحق: تسري هذه السياسة اعتبارًا من 19 نوفمبر 2026.","muse.title":"كود دعوة Meta Muse ‏HZIVTM — الحصول على مليار توكن وحلّ “متاح لبعض المستخدمين فقط” | DOMINION","muse.desc":"كيف تُدخل كود Meta Muse ‏HZIVTM ليحصل الطرفان على مليار توكن، وخطوات تجاوز رسالة “متاح لبعض المستخدمين فقط” ببريد جديد.","rec.of.bolt":"Bolt — خصم 20% على أول 3 أشهر عند الاشتراك عبر رابطنا","rec.of.replit":"Replit — تحصل أنت وأنا على رصيد 20 دولارًا عند التسجيل عبر رابطنا والاشتراك المدفوع","rec.of.higgsfield":"Higgsfield — خصم يصل إلى 50% لمدة ثلاث ساعات من الدخول عبر رابطنا","rec.of.certifier":"Certifier — خصم إضافي 10% للسنة الأولى عند التسجيل عبر رابطنا","rec.of.crush":"Crush — خصم 10% بكود الخصم DOMINION","rec.of.crosslist":"Crosslist — خصم 15% على الشهر الأول عبر رابطنا، يُطبَّق تلقائيًا عند الدفع (الولايات المتحدة والمملكة المتحدة وكندا وأستراليا فقط)","rec.of.teable":"Teable — خصم 10% على أول دفعة بكود الخصم DOMINION","rec.of.godmode":"Godmode — خصم 10% يُطبَّق تلقائيًا عند الزيارة عبر رابطنا","toast.repdup":"لقد أبلغت عن هذا الكود بالفعل","toast.repdel":"تم استلام البلاغ — أُزيل الكود من القائمة","err.rem":"أدخل عدد مرات الاستخدام المتبقية (1 على الأقل)","err.req":"يرجى ملء جميع الحقول المطلوبة","err.rate24":"منشور واحد فقط لكل IP كل 24 ساعة. حاول مرة أخرى بعد 24 ساعة.","rec.of.hellotax":"hellotax — خصم 10% عن السنة الأولى عند التسجيل عبر رابطنا","rec.of.headshot":"Headshot Generator AI — خصم 10% عند الدفع بالرمز الترويجي DOMINION (زائد 5 أرصدة مجانية إضافية عند التسجيل عبر رابطنا)","rec.of.bluemoon":"Blue Moon AI — 25 رصيدًا إضافيًا مع أول اشتراك عبر رابطنا","rec.of.protectmymail":"ProtectMyMail — 4 أسابيع مجانية عبر رابطنا (ثم 5 دولارات شهريًا)","rec.of.dynal":"Dynal.AI — خصم 20% على أول دفعة بكود الخصم DOMINION","rec.of.aiwriter":"aiWriter.ai — خصم 30% على أول 12 شهرًا عند التسجيل عبر رابطنا","aiv.t":"زيارات وكلاء الذكاء الاصطناعي","aiv.legend":"منذ 12/15","aiv.loading":"جارٍ التحميل…","aiv.total":"إجمالي زيارات الذكاء الاصطناعي","aiv.codes":"أكواد الدعوة المنشورة","b.title":"المزيد من اللوحات — 22 لوحة لأكواد دعوة الذكاء الاصطناعي متعددة الخدمات | DOMINION","b.desc":"قائمة منسقة بـ 22 لوحة أخرى تجمع أكواد دعوة عدة وكلاء ذكاء اصطناعي (14 كورية · 8 عالمية).","b.h1":"المزيد من اللوحات","b.sub":"لوحات أخرى تجمع أكواد دعوة عدة وكلاء ذكاء اصطناعي: 14 كورية و8 عالمية.","b.back":"← إلى اللوحة الرئيسية","b.kr":"لوحات كورية","b.global":"لوحات عالمية","b.count":"{n} لوحة","b.note":"المواقع الخارجية يديرها مشغلوها وقد تتغير أو تُغلق، وليست تابعة لـ dominionai.kr.","b.link":"المزيد من اللوحات","aiv.other":"أخرى","aiv.pv":"الإجمالي","aiv.today":"ذكاء اليوم +{n}","aiv.tpv":"اليوم","b.card":"22 موقعًا · لوحات أكواد الدعوة","aiv.pv7":"7 أيام","aiv.ai7":"ذكاء","reg.paste":"تم التعرف عليه ككود {svc}.","aiv.growth7":"↗ +{n}%","aiv.more":"عرض الكل","aiv.moreN":"عرض الكل (+{n})","aiv.less":"طي","aiv.otherTop":"تفصيل الأخرى","rec.of.fishaudio":"Fish Audio — 10,000 رصيد في شهرك الأول عند التسجيل عبر رابطنا","bf.Meta Muse":"مليار توكن لكل طرف","bf.Pickle":"تذكرة إعادة ضبط استخدام يومية لكل طرف","bf.Naver Bird":"قسيمة إعادة ضبط الاستخدام لكل طرف","bf.Momo AI":"قسيمة إعادة ضبط الاستخدام لكل طرف","bf.Keyring":"مكافأة تسجيل للطرفين","bf.Instinct":"دخول فوري إلى البيتا الخاصة","bf.Hark":"مكافأة تسجيل للطرفين","bf.Cue":"إعادة ضبط واحدة لحد الاستخدام لكل طرف","bf.Claude":"تجربة مجانية لـ Claude Pro لمدة 7 أيام","bf.Hyv":"أولوية في قائمة الانتظار للطرفين","bf.Click":"دعوة إلى البيتا المغلقة","bf.Crack":"2000 كراكَر لكل طرف","bf.Manus":"500 رصيد لكل طرف","bf.vooy":"رابط دعوة vooy","aiv.human":"زيارات بشرية","aiv.humanToday":"اليوم بشري +{n}","aiv.scripts":"سكربتات","aiv.scriptToday":"اليوم سكربتات +{n}","aiv.crawlers":"زواحف","aiv.crawlerToday":"اليوم زواحف +{n}","bf.__default":"مكافأة دعوة","tabs.more":"المزيد (+{n})","tabs.less":"عرض أقل","rec.card":"الرعاة · العروض","rec.aiPromo":"عروض AI","rec.saasPromo":"عروض SaaS","rec.aiSpon":"رعاة AI","rec.saasSpon":"رعاة SaaS","fmt.Manus":"الصق · مثال: manus.im/invitation/...","fmt.Kydanet":"الصق · مثال: KYDA-XXXX-XXXX","fmt.Pine Computer":"الصق · مثال: pinecomputer.io/...","fmt.Aside":"الصق · مثال: aside.com/r/...","fmt.Pally":"الصق · مثال: pally.com/r/...","fmt.Airbot":"الصق · مثال: airbots.ai/...","fmt.Theoma":"الصق · مثال: theoma.ai/i/ABCD-2345","fmt.Fellou":"الصق · مثال: AB12CD","aiv.mix":"جوال {m}% · كمبيوتر {p}%","reg.details":"تفاصيل","pb.aria":"شريط العروض","pb.prev":"العرض السابق","pb.next":"العرض التالي","pb.s.higgsfield":"حتى 50% خصم","pb.s.replit":"20$ مكافأة","pb.s.bolt":"خصم 20%","pb.s.crosslist":"خصم 15%","pb.s.certifier":"خصم 10% إضافي","pb.s.crush":"خصم 10%","pb.s.teable":"خصم 10%","pb.s.godmode":"خصم 10%","pb.s.headshot":"خصم 10% + 5 أرصدة","pb.s.bluemoon":"25 رصيداً إضافياً","pb.s.dynal":"خصم 20%","pb.s.aiwriter":"خصم 30%","pb.s.fishaudio":"10,000 رصيد","pb.s.hellotax":"خصم 10%","pb.s.protectmymail":"4 أسابيع مجاناً","list.note":"تُحذف الأكواد المنشورة تلقائيًا بعد 7 أيام، أو في اليوم التالي (بعد 24 ساعة) عند ورود بلاغ انتهاء واحد. يمكن إعادة النشر بعد 24 ساعة (يُحذف الكود القديم ويُستبدل).","err.re24":"يمكنك إعادة النشر لنفس الخدمة بعد 24 ساعة، وسيُستبدل الكود القديم بالجديد.","pb.s.emailit":"5,000 رصيد","rec.of.emailit":"Emailit — سجّل عبر رابطنا واحصل على +5,000 رصيد لمساحة عملك الأولى (+10,000 في Pro أو Business)","reg.del":"كلمة مرور الحذف (اختياري)","reg.del.ph":"مثال: 4 أحرف فأكثر","card.del":"حذف","card.delph":"كلمة مرور الحذف","card.delconfirm":"اضغط مرة أخرى للحذف","toast.delok":"تم الحذف","toast.delerr":"كلمة مرور الحذف غير مطابقة","toast.delneed":"أدخل كلمة مرور الحذف","toast.repwait":"هذا الكود مُبلَّغ عنه بالفعل · يُحذف تلقائيًا بعد {n} ساعة","card.repexp":"يُحذف بعد {n} ساعة","err.delpw":"يجب أن تتكون كلمة مرور الحذف من 4 أحرف على الأقل","aiv.none":"لا يوجد","reg.dup":"هذا الكود مُدرج بالفعل على اللوحة","reg.dup24":"هذا الكود موجود بالفعل على اللوحة (عند النشر سيُستبدل بالكود الجديد)"},"hi":{"title":"AI इनवाइट कोड और रेफ़रल बोर्ड — Meta Muse, Pickle, Manus, Kydanet | DOMINION","desc":"सिर्फ़ इनवाइट से मिलने वाले AI एजेंट के इनवाइट कोड और लिंक बिना लॉगिन पोस्ट और कॉपी करें। Meta Muse (HZIVTM, दोनों को 1 अरब टोकन), Pickle, Manus, Instinct, Keyring, vooy, Click, Kydanet, Pine Computer और Hyv एक ही बोर्ड पर।","nav.codes":"इनवाइट कोड","nav.prices":"पुराने दाम","nav.trends":"AI ट्रेंड","nav.tips":"टिप्स","brand.home":"DOMINION होम","h1":"AI इनवाइट कोड · रेफ़रल बोर्ड","sub":"सिर्फ़ इनवाइट से मिलने वाले AI एजेंट के कोड और लिंक बिना लॉगिन पोस्ट करें और तुरंत कॉपी करें।","tabs.all":"सभी","tabs.custom":"अन्य / खुद जोड़ें","tabs.other":"अन्य","more":"{n} और दिखाएँ","more.left":"{n} बाकी","loading":"लोड हो रहा है…","empty.t":"अभी कोई कोड नहीं है।","empty.t.filter":"इस सेवा के लिए अभी कोई कोड नहीं है।","empty.s":"पहला कोड आप पोस्ट करें। लॉगिन की ज़रूरत नहीं।","empty.s2":"नीचे सेवा चुनें और तुरंत पोस्ट करें।","empty.srch":"इस खोज का कोई नतीजा नहीं।","empty.srch.s":"कोई दूसरा शब्द आज़माएँ।","reg.t":"कोड पोस्ट करें","reg.service":"सेवा","reg.custom":"खुद लिखें","reg.codename":"AI सेवा का नाम","reg.codename.ph":"जैसे Claude, Gemini, Poe","reg.code":"इनवाइट कोड या इनवाइट लिंक","reg.code.ph":"पेस्ट · जैसे HZIVTM","reg.benefit":"क्या मिलेगा","reg.benefit.ph":"जैसे दोनों को 1 अरब टोकन / 7 दिन मुफ़्त / $10 क्रेडिट","reg.rem":"बचे इस्तेमाल","reg.nick":"उपनाम","reg.nick.ph":"जैसे tokenfan","reg.submit":"पोस्ट करें","foot.note":"पोस्ट किए कोड सब देख सकते हैं। काम न करने वाले कोड «इस्तेमाल» और «खत्म» के निशान से नीचे चले जाते हैं।","foot.terms":"शर्तें","foot.privacy":"गोपनीयता","foot.company":"कंपनी","foot.bizno":"रजिस्ट्रेशन नंबर","foot.contact":"संपर्क","card.copy":"कॉपी","card.copied":"कॉपी हो गया ✓","card.open":"लिंक खोलें ↗","card.used":"इस्तेमाल किया","card.report":"खत्म है?","card.left":"{n} बाकी","card.unknown":"पता नहीं","card.usedn":"{n} इस्तेमाल","card.gone":"खत्म","card.anon":"अनाम","card.dead":"खत्म चिह्नित","card.repx":"खत्म? ({n})","rvp.codes":"{n} कोड","verified":"✓ सत्यापित","toast.copied":"कॉपी हो गया","toast.used":"इस्तेमाल दर्ज हुआ","toast.reported":"रिपोर्ट मिल गई · 24 घंटे बाद अपने आप हटेगा","toast.posted":"पोस्ट हो गया","err.code":"कोड लिखें।","err.svc":"सेवा लिखें।","err.load":"सूची लोड नहीं हो सकी। थोड़ी देर बाद फिर कोशिश करें।","err.retry":"फिर कोशिश करें","err.generic":"कुछ गड़बड़ हुई। थोड़ी देर बाद फिर कोशिश करें।","err.dupe":"यह कोड पहले से पोस्ट है।","err.rate":"थोड़ी देर बाद फिर कोशिश करें।","err.format":"यह सही कोड या लिंक नहीं लगता","err.ogInvalid":"इस लिंक में मान्य आमंत्रण पेज का प्रीव्यू (OG) नहीं मिला","ago.now":"अभी","ago.min":"{n} मिनट पहले","ago.hour":"{n} घंटे पहले","ago.day":"{n} दिन पहले","rvp.t":"AI सहायक रैंकिंग","rvp.legend":"शीर्ष {n} · सबसे ज़्यादा कोड पहले","rvp.loading":"लोड हो रहा है…","fmt.Meta Muse":"पेस्ट · जैसे HZIVTM","fmt.Pickle":"पेस्ट · जैसे pickle.com/i/...","fmt.Instinct":"पेस्ट · जैसे app.instinct.com/invite?t=...","fmt.Keyring":"पेस्ट · जैसे keyringapp.ai/invite?i=...","fmt.Click":"पेस्ट · जैसे app.clickapp.io/invite/...","fmt.Hyv":"पेस्ट · जैसे app.hyv.me/waitlist?ref=...","fmt.Cue":"पेस्ट · जैसे AB12C","fmt.Claude":"पेस्ट · जैसे claude.ai/referral/...","fmt.Naver Bird":"पेस्ट · जैसे bird.naver.com/invite/BIRD-...","fmt.Momo AI":"पेस्ट · जैसे usemomo.ai/kr/i/...","fmt.Hark":"पेस्ट · जैसे hark.com/r/...","fmt.Crack":"पेस्ट · जैसे AB12CD34","fmt.vooy":"पेस्ट · जैसे VY-XXXX-XXXX","fmt.__other":"पेस्ट · जैसे ABC1234 / https://...","aria.lang":"भाषा","aria.filter":"सेवा फ़िल्टर","aria.sort":"क्रम","nav.download":"डाउनलोड","nav.home":"होम","meta.checked":"आख़िरी जाँच","meta.updated":"अपडेट","meta.total":"कुल","data.src":"डेटा स्रोत","data.rawjson":"मूल JSON","p.title":"पुराने दाम — Mac Studio, Mac mini, GPU, RAM, मिनी पीसी | DOMINION","p.desc":"Mac Studio, Mac mini, MacBook, ग्राफ़िक्स कार्ड (RTX 3090/4090/5090), DDR4/DDR5 रैम, CPU और मिनी पीसी के पुराने दाम एक ही स्क्रीन पर — बिकने वाले विज्ञापन, दाम की तालिकाएँ, स्रोत लिंक और जाँच का समय साथ में।","p.chip":"पुराने दाम · सिर्फ़ बिकने वाले","p.h1":"पुराने दाम","p.sub":"Mac Studio, Mac mini, MacBook, ग्राफ़िक्स कार्ड, रैम, CPU से मिनी पीसी तक एक ही स्क्रीन पर। पहले हर मॉडल का मध्य और दायरा दिखता है; लिस्टिंग लिंक तभी खुलते हैं जब चाहें।","p.glanceAria":"मुख्य दाम","p.catAria":"श्रेणी","p.miniPc":"मिनी पीसी","p.qph":"मॉडल या क्षमता खोजें (जैसे 3090, 32GB, HX 370)","p.memAria":"मेमोरी क्षमता","p.memAll":"सारी मेमोरी","p.sortDefault":"डिफ़ॉल्ट क्रम","p.sortLow":"दाम: कम से ज़्यादा","p.sortHigh":"दाम: ज़्यादा से कम","p.sortMany":"सबसे ज़्यादा लिस्टिंग","p.count":"{a} मॉडल · {b} लिस्टिंग","p.groupCount":"{n} मॉडल","p.noStat":"दाम नहीं","p.noListings":"कोई लिस्टिंग नहीं","p.alt":"दूसरे दाम","p.listToggle":"{n} लिस्टिंग","p.sampleN":"{n} लिस्टिंग","p.none":"इन फ़िल्टर से कोई दाम नहीं मिला। दूसरा खोज या फ़िल्टर आज़माएँ।","p.glanceNone":"कोई नमूना नहीं","p.refreshNote":"अपडेट: रोज़ सुबह-शाम जाँच के बाद। बेचने वाला हटा दे या बिक गया लिख दे तो लिस्टिंग गायब हो जाती है, इसलिए खरीदने से पहले मूल लिंक पर फिर देखें।","p.err":"दाम का डेटा लोड नहीं हो सका","p.errHint":"थोड़ी देर बाद रीलोड करें या मूल JSON देखें।","t.title":"आज के AI ट्रेंड — नए मॉडल, ओपन वेट, GitHub में चढ़ते प्रोजेक्ट | DOMINION","t.desc":"आज के AI का रडार: फ़्रंटियर और ओपन-वेट मॉडल, AI टूल और GitHub पर तेज़ी से चढ़ते प्रोजेक्ट, ऊपर आज के चुनिंदा और नीचे विषय-बोर्ड। हर 12 घंटे नई चीज़ें जुड़ती हैं और पुरानी पूरी सूची में बनी रहती हैं।","t.eyebrow":"पूरी सूची · अवधि","t.h1":"आज के AI ट्रेंड","t.sub":"सिर्फ़ बड़ी बातें: नए जारी फ़्रंटियर और ओपन-वेट मॉडल, और GitHub पर चढ़ते AI टूल। आज के चुनिंदा में बहाव देखें, फिर विषय-बोर्ड से मूल स्रोत पर जाएँ।","t.kpiAria":"सार","t.kpiAll":"कुल {n}","t.kpiModels":"{n} नए मॉडल","t.kpiTools":"{n} चढ़ते टूल और रेपो","t.kpiUpdated":"आख़िरी अपडेट {d} KST","t.kpiCron":"हर 12 घंटे अपडेट","t.picksH":"आज के चुनिंदा","t.picksHint":"सबसे नए 3","t.picksAria":"आज के चुनिंदा","t.sec1":"फ़्रंटियर और ओपन-वेट मॉडल","t.sec2":"GitHub में चढ़ते और AI टूल","t.panelModels":"नए मॉडल","t.panelNewest":"नए जारी पहले","t.panelTools":"चढ़ते रेपो · टूल","t.panelToolsD":"नए पहले","t.n":"{n} आइटम","t.emptyModels":"अभी कोई नया मॉडल नहीं मिला।","t.emptyTools":"अभी कोई टूल या रेपो नहीं मिला।","t.original":"मूल","t.catFrontier":"फ़्रंटियर","t.catOpen":"ओपन वेट","t.catTool":"AI टूल","t.catGithub":"GitHub में चढ़ता","t.refreshNote":"अपडेट: हर 12 घंटे नई चीज़ें जुड़ती हैं और कुछ हटता नहीं — पुरानी प्रविष्टियाँ पूरी सूची में रहती हैं।","t.err":"AI ट्रेंड का डेटा लोड नहीं हो सका","tips.title":"टिप्स और गाइड — AI टूल की आज़माई गाइड | DOMINION","tips.desc":"AI टूल के छोटे, आज़माए हुए टिप्स — सिर्फ़ खुद इस्तेमाल और जाँच के बाद लिखे गए: Meta Muse इनवाइट कोड से दोनों को 1 अरब टोकन पाने से लेकर पुराने Facebook／Instagram पर रोक हटाने तक।","tips.h1":"टिप्स और गाइड","tips.sub":"सिर्फ़ वही AI टूल गाइड जो मैंने खुद आज़माए और जाँचे।","tips.list":"लेख","tips.postTitle":"Meta Muse: पुराने Facebook／Instagram पर रोक लगने पर रास्ता और इनवाइट कोड","tips.postSum":"जब “Muse सिर्फ़ कुछ उपयोगकर्ताओं के लिए है” कहकर रोक दे, तब नए ईमेल से उम्र जाँच पार करने का तरीका, और साइन-अप के 48 घंटे के भीतर <b>HZIVTM</b> डालकर दोनों को 1 अरब टोकन पाने का तरीका।","tips.tagTokens":"1 अरब टोकन","tips.tagTime":"48 घंटे","tips.go":"गाइड पढ़ें →","tips.note":"नए लेख एक-एक करके आते हैं, खुद आज़माने और जाँचने के बाद।","muse.crumb":"← सभी टिप्स","muse.partial":"इस गाइड का मुख्य पाठ कोरियाई, अंग्रेज़ी, जापानी और चीनी में है; बाकी भाषाओं में अंग्रेज़ी दिखता है।","muse.navList":"सभी टिप्स","muse.navJoin":"muse.ai जॉइन करें ↗","terms.title":"सेवा की शर्तें — DOMINION","terms.desc":"dominionai.kr वेबसाइट और ओपन-सोर्स डेस्कटॉप ऐप DOMINION के इस्तेमाल की शर्तें।","terms.h1":"सेवा की शर्तें","terms.meta":"लागू 19 नवंबर 2026 · संस्करण 1.0","legal.notice":"मूल कोरियाई पाठ ही मान्य है। नीचे की धाराएँ कोरियाई में दिखती हैं; इस पेज पर सिर्फ़ शीर्षक और सूचनाएँ अनूदित हैं।","legal.toc":"विषय-सूची","legal.biz":"कंपनी जानकारी","legal.related":"जुड़े दस्तावेज़","terms.foot":"अनुसूची — ये शर्तें 19 नवंबर 2026 से लागू होंगी।","privacy.title":"गोपनीयता नीति — DOMINION","privacy.desc":"dominionai.kr वेबसाइट और DOMINION डेस्कटॉप ऐप में जानकारी कैसे संभाली, रखी और मिटाई जाती है और उपयोगकर्ताओं के क्या अधिकार हैं।","privacy.h1":"गोपनीयता नीति","privacy.meta":"लागू 19 नवंबर 2026 · संस्करण 1.0","dl.title":"डाउनलोड — DOMINION · अपने मॉडल पर चलने वाला लोकल AI एजेंट वर्कस्पेस","dl.desc":"एक ओपन-सोर्स डेस्कटॉप वर्कस्पेस जहाँ आप क्लाउड API कुंजी या लोकल मॉडल जोड़कर Rust इंजन पर टूल इस्तेमाल करने वाले AI एजेंट और मल्टी-एजेंट कमरे चलाते हैं। Windows या macOS बिल्ड डाउनलोड करें।","dl.chip":"डेवलपर प्रीव्यू · MIT ओपन सोर्स · Windows / macOS","dl.tagline":"अपना मॉडल, अपना पीसी, अपना वर्कफ़्लो।","dl.lead":"एक ओपन-सोर्स डेस्कटॉप वर्कस्पेस जहाँ आप अपनी क्लाउड API कुंजी या लोकल मॉडल खुद जोड़ते हैं और Rust इंजन पर टूल इस्तेमाल करने वाले AI एजेंट व मल्टी-एजेंट कमरे चलाते हैं।","dl.btnWin":"Windows के लिए डाउनलोड","dl.btnWinSub":".exe इंस्टॉलर","dl.btnMac":"macOS के लिए डाउनलोड","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"नवीनतम रिलीज़","dl.allReleases":"सभी रिलीज़ ↗","dl.figcap":"एक ग्रुप कमरा जहाँ कई एजेंट बात और साथ काम करते हैं · विकास के दौरान का UI कैप्चर","dl.h2feat":"यह क्या करता है","dl.leadfeat":"DOMINION खुद मॉडल नहीं, बल्कि एक एजेंट टूल है जो आपके चुने मॉडल से काम करता है।","dl.c1t":"मॉडल चुनें · BYOK","dl.c1p":"अपनी मॉडल API कुंजी दर्ज करें और प्रोवाइडर व मॉडल चुनें। API का खर्च उस प्रोवाइडर की नीति से लगेगा।","dl.c2t":"लोकल मॉडल","dl.c2p":"GGUF/llama.cpp और Ollama जैसे लोकल इन्फ़रेंस रास्ते जोड़ें। macOS पर MLX रास्ता भी उपलब्ध है।","dl.c3t":"एजेंट","dl.c3p":"हर एजेंट के अपने निर्देश, मॉडल और यादें अलग रहती हैं, और वह अपना काम करता है।","dl.c4t":"असली टूल चलाना","dl.c4p":"फ़ाइल, शेल, HTTP, खोज और MCP टूल चलाता है, और मंज़ूरी, रद्द करना व निष्पादन का सबूत साथ संभालता है।","dl.c5t":"मल्टी-एजेंट","dl.c5p":"साझा रिकॉर्ड पढ़ने वाली ग्रुप चैट, बारी-बारी बोलना, मेंशन और कई चरण वाले वर्कफ़्लो बना सकते हैं।","dl.c6t":"लोकल यादें","dl.c6p":"बातचीत, टूल के नतीजे और आपके सुधार लोकल SQLite में लिखता है और अगले काम में फिर इस्तेमाल करता है।","dl.c7t":"बाहरी चैनल","dl.c7p":"Telegram और Discord के लिए Rust कनेक्शन ड्राइवर हैं। अभी बॉट टोकन जैसी मैन्युअल सेटिंग चाहिए।","dl.c8t":"ओपन सोर्स","dl.c8p":"MIT लाइसेंस में जारी Rust इंजन और React UI को सीधे पढ़कर बढ़ाया जा सकता है।","dl.h2dl":"डाउनलोड","dl.leaddl":"नवीनतम रिलीज़ के इंस्टॉलर। नीचे के बटन हमेशा नवीनतम रिलीज़ की फ़ाइलों से जुड़ते हैं।","dl.recommended":"सुझाया","dl.m1":"M1 या नया","dl.reqWin":"Windows 64-बिट (x64) बिल्ड","dl.reqMac":"Apple Silicon (M1 या नया) बिल्ड","dl.note1":"<strong>इंस्टॉल से पहले।</strong> मौजूदा बिल्ड पर कोड साइन नहीं है, इसलिए macOS Gatekeeper या Windows SmartScreen एक बार और पुष्टि माँग सकते हैं। रिलीज़ नोट के निर्देश मानें।","dl.note2":"<strong>सोर्स से चलाने के लिए।</strong> Git, Rust stable/Cargo, Node.js 24.12+ और अपने OS के बिल्ड टूल चाहिए। <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">इंस्टॉल और पहली बार इस्तेमाल की गाइड ↗</a>","dl.h2status":"अभी की स्थिति","dl.status":"DOMINION एक <strong>डेवलपर प्रीव्यू</strong> है जो फ़ीचर बढ़ाने से पहले असली काम की सफलता और स्थिर निष्पादन सुधारता है। OS, मॉडल और चैनल के हिसाब से व्यवहार बदलता है, और कुछ जाँच नकली मॉडल पर होती है। बिल्ड और टेस्ट के नतीजे <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a> पर हर कमिट के साथ दिखते हैं।","p.krw":"{n} KRW","privacy.foot":"अनुसूची — यह नीति 19 नवंबर 2026 से लागू होगी।","muse.title":"Meta Muse इनवाइट कोड HZIVTM — 1 अरब टोकन पाने और “सिर्फ़ कुछ उपयोगकर्ताओं के लिए” हल करने का तरीका | DOMINION","muse.desc":"Meta Muse का इनवाइट कोड HZIVTM डालकर दोनों को 1 अरब टोकन पाने का तरीका, और पुराने Facebook／Instagram पर “सिर्फ़ कुछ उपयोगकर्ताओं के लिए” दिखने पर नए ईमेल से आगे बढ़ने के चरण।","rec.of.bolt":"Bolt — हमारे लिंक से सब्सक्राइब करने पर पहले 3 महीने 20% छूट","rec.of.replit":"Replit — हमारे लिंक से साइन अप कर पेड ग्राहक बनने पर दोनों को $20 क्रेडिट","rec.of.higgsfield":"Higgsfield — हमारे लिंक से लॉग इन करने के बाद तीन घंटे तक 50% तक छूट","rec.of.certifier":"Certifier — हमारे लिंक से साइन अप करने पर पहले साल अतिरिक्त 10% छूट","rec.of.crush":"Crush — प्रोमो कोड DOMINION से 10% छूट","rec.of.crosslist":"Crosslist — हमारे लिंक से पहले महीने 15% छूट, चेकआउट पर अपने आप लागू (केवल अमेरिका, ब्रिटेन, कनाडा, ऑस्ट्रेलिया)","rec.of.teable":"Teable — प्रोमो कोड DOMINION से पहली भुगतान पर 10% छूट","rec.of.godmode":"Godmode — हमारे लिंक से आने पर 10% छूट अपने आप लागू","toast.repdup":"आप पहले ही इस कोड को रिपोर्ट कर चुके हैं","toast.repdel":"रिपोर्ट मिली — कोड को सूची से हटा दिया गया","err.rem":"कम से कम 1 बचा इस्तेमाल दर्ज करें","err.req":"कृपया सभी आवश्यक फ़ील्ड भरें","err.rate24":"प्रति IP 24 घंटे में केवल एक पोस्ट संभव है। 24 घंटे बाद फिर कोशिश करें।","rec.of.hellotax":"hellotax — हमारे लिंक से साइन अप करने पर पहले वर्ष 10% छूट","rec.of.headshot":"Headshot Generator AI — चेकआउट पर प्रोमो कोड DOMINION से 10% छूट (हमारे लिंक से साइन अप पर 5 अतिरिक्त मुफ़्त क्रेडिट)","rec.of.bluemoon":"Blue Moon AI — हमारे लिंक से पहली सदस्यता पर 25 बोनस क्रेडिट","rec.of.protectmymail":"ProtectMyMail — हमारे लिंक से 4 सप्ताह मुफ़्त (इसके बाद $5/माह)","rec.of.dynal":"Dynal.AI — प्रोमो कोड DOMINION से पहली भुगतान पर 20% छूट","rec.of.aiwriter":"aiWriter.ai — हमारे लिंक से साइन अप करने पर पहले 12 महीने 30% छूट","aiv.t":"AI एजेंट विज़िट","aiv.legend":"12/15 से","aiv.loading":"लोड हो रहा है…","aiv.total":"कुल AI विज़िट","aiv.codes":"पोस्ट किए गए इनवाइट कोड","b.title":"और बोर्ड — 22 मल्टी-सर्विस AI इनवाइट कोड बोर्ड | DOMINION","b.desc":"22 अन्य बोर्ड की सूची जो कई AI एजेंट के इनवाइट कोड इकट्ठा करते हैं (14 कोरियाई · 8 वैश्विक)।","b.h1":"और बोर्ड","b.sub":"अन्य बोर्ड जो कई AI एजेंट के इनवाइट कोड इकट्ठा करते हैं — 14 कोरियाई और 8 वैश्विक।","b.back":"← मुख्य बोर्ड पर जाएँ","b.kr":"कोरियाई बोर्ड","b.global":"वैश्विक बोर्ड","b.count":"{n} बोर्ड","b.note":"बाहरी साइटें अपने संचालकों द्वारा चलाई जाती हैं और बदल या बंद हो सकती हैं। इनका dominionai.kr से कोई संबंध नहीं है।","b.link":"और बोर्ड","aiv.other":"अन्य","aiv.pv":"कुल","aiv.today":"आज AI +{n}","aiv.tpv":"आज","b.card":"22 साइटें · इनवाइट कोड बोर्ड","aiv.pv7":"7 दिन","aiv.ai7":"AI","reg.paste":"{svc} कोड के रूप में पहचाना गया।","aiv.growth7":"↗ +{n}%","aiv.more":"सभी देखें","aiv.moreN":"सभी देखें (+{n})","aiv.less":"समेटें","aiv.otherTop":"अन्य का विवरण","rec.of.fishaudio":"Fish Audio — हमारे लिंक से साइन अप करने पर पहले महीने 10,000 क्रेडिट","bf.Meta Muse":"दोनों को 1 अरब टोकन","bf.Pickle":"दोनों को 1 डेली उपयोग रीसेट टिकट","bf.Naver Bird":"दोनों को 1 उपयोग रीसेट कूपन","bf.Momo AI":"दोनों को उपयोग रीसेट कूपन","bf.Keyring":"साइनअप पर दोनों को लाभ","bf.Instinct":"प्राइवेट बीटा में तुरंत एंट्री","bf.Hark":"साइनअप पर दोनों को लाभ","bf.Cue":"दोनों की उपयोग सीमा 1 बार रीसेट","bf.Claude":"Claude Pro का 7 दिन मुफ़्त ट्रायल","bf.Hyv":"दोनों की वेटलिस्ट प्राथमिकता बढ़े","bf.Click":"क्लोज़्ड बीटा आमंत्रण","bf.Crack":"दोनों को 2,000 क्रैकर्स","bf.Manus":"दोनों को 500 क्रेडिट","bf.vooy":"vooy आमंत्रण लिंक","aiv.human":"मानवीय विज़िट","aiv.humanToday":"आज मानव +{n}","aiv.scripts":"स्क्रिप्ट","aiv.scriptToday":"आज स्क्रिप्ट +{n}","aiv.crawlers":"क्रॉलर","aiv.crawlerToday":"आज क्रॉलर +{n}","bf.__default":"इनवाइट बोनस","tabs.more":"और देखें (+{n})","tabs.less":"कम दिखाएँ","rec.card":"प्रायोजक · प्रोमो","rec.aiPromo":"AI प्रोमोशन","rec.saasPromo":"SaaS प्रोमोशन","rec.aiSpon":"AI प्रायोजक","rec.saasSpon":"SaaS प्रायोजक","fmt.Manus":"पेस्ट · जैसे manus.im/invitation/...","fmt.Kydanet":"पेस्ट · जैसे KYDA-XXXX-XXXX","fmt.Pine Computer":"पेस्ट · जैसे pinecomputer.io/...","fmt.Aside":"पेस्ट · जैसे aside.com/r/...","fmt.Pally":"पेस्ट · जैसे pally.com/r/...","fmt.Airbot":"पेस्ट · जैसे airbots.ai/...","fmt.Theoma":"पेस्ट · जैसे theoma.ai/i/ABCD-2345","fmt.Fellou":"पेस्ट · जैसे AB12CD","aiv.mix":"मोबाइल {m}% · पीसी {p}%","reg.details":"विवरण","pb.aria":"प्रोमोशन बैनर","pb.prev":"पिछला प्रमोशन","pb.next":"अगला प्रमोशन","pb.s.higgsfield":"50% तक छूट","pb.s.replit":"$20 बोनस","pb.s.bolt":"20% छूट","pb.s.crosslist":"15% छूट","pb.s.certifier":"10% अतिरिक्त छूट","pb.s.crush":"10% छूट","pb.s.teable":"10% छूट","pb.s.godmode":"10% ऑटो छूट","pb.s.headshot":"10% + 5 क्रेडिट","pb.s.bluemoon":"25 बोनस क्रेडिट","pb.s.dynal":"20% छूट","pb.s.aiwriter":"30% छूट","pb.s.fishaudio":"10,000 क्रेडिट","pb.s.hellotax":"10% छूट","pb.s.protectmymail":"4 सप्ताह मुफ़्त","list.note":"पोस्ट किए गए कोड 7 दिन बाद अपने आप हट जाते हैं, या एक समय-सीमा रिपोर्ट मिलने पर अगले दिन (24 घंटे बाद) हट जाते हैं। 24 घंटे बाद फिर से पोस्ट कर सकते हैं (पुराना कोड हटाकर बदल दिया जाता है)।","err.re24":"उसी सेवा में दोबारा पोस्ट 24 घंटे बाद ही कर सकते हैं; पुराना कोड नए कोड से बदल दिया जाएगा।","pb.s.emailit":"5,000 क्रेडिट","rec.of.emailit":"Emailit — हमारे लिंक से साइनअप करें और पहले वर्कस्पेस पर +5,000 क्रेडिट पाएँ (Pro·Business पर +10,000 क्रेडिट)","reg.del":"हटाने का पासवर्ड (वैकल्पिक)","reg.del.ph":"जैसे: 4+ अक्षर","card.del":"हटाएँ","card.delph":"हटाने का पासवर्ड","card.delconfirm":"दोबारा दबाने पर हट जाएगा","toast.delok":"हटा दिया गया","toast.delerr":"हटाने का पासवर्ड मेल नहीं खाता","toast.delneed":"हटाने का पासवर्ड डालें","toast.repwait":"यह कोड पहले ही रिपोर्ट हो चुका है · {n} घंटे बाद अपने आप हटेगा","card.repexp":"{n} घंटे में हटेगा","err.delpw":"हटाने का पासवर्ड कम से कम 4 अक्षरों का होना चाहिए","aiv.none":"कोई नहीं","reg.dup":"यह कोड पहले से बोर्ड पर मौजूद है","reg.dup24":"यह कोड पहले से बोर्ड पर है (पोस्ट करने पर नए कोड से बदल दिया जाएगा)"},"pt":{"title":"Códigos de convite e indicações de IA — Meta Muse, Pickle, Manus, Kydanet | DOMINION","desc":"Publique e copie códigos e links de convite de agentes de IA com acesso só por convite, sem login. Meta Muse (HZIVTM, 1B de tokens para cada um), Pickle, Manus, Instinct, Keyring, vooy, Click, Kydanet, Pine Computer e Hyv em um só quadro.","nav.codes":"Convites","nav.prices":"Preços usados","nav.trends":"Tendências IA","nav.tips":"Dicas","brand.home":"Início do DOMINION","h1":"Códigos de convite de IA · quadro de indicações","sub":"Publique e copie códigos e links de convite de agentes de IA com acesso só por convite. Sem login.","tabs.all":"Todos","tabs.custom":"Outros / adicionar","tabs.other":"Outros","more":"Ver mais {n}","more.left":"Restam {n}","loading":"Carregando…","empty.t":"Ainda não há códigos.","empty.t.filter":"Ainda não há códigos deste serviço.","empty.s":"Seja o primeiro a publicar. Não precisa de login.","empty.s2":"Escolha um serviço abaixo e publique na hora.","empty.srch":"Nenhum resultado.","empty.srch.s":"Tente outra palavra.","reg.t":"Publicar um código","reg.service":"Serviço","reg.custom":"Digitar manualmente","reg.codename":"Nome do serviço de IA","reg.codename.ph":"ex.: Claude, Gemini, Poe","reg.code":"Código ou link de convite","reg.code.ph":"Colar · ex.: HZIVTM","reg.benefit":"O que você ganha","reg.benefit.ph":"ex.: 1B de tokens para cada / 7 dias grátis / US$ 10 de crédito","reg.rem":"Usos restantes","reg.nick":"Apelido","reg.nick.ph":"ex.: tokenfan","reg.submit":"Publicar","foot.note":"Os códigos publicados são públicos. Os que param de funcionar descem com as marcas «usado» e «expirado».","foot.terms":"Termos","foot.privacy":"Privacidade","foot.company":"Empresa","foot.bizno":"Nº de registro","foot.contact":"Contato","card.copy":"Copiar","card.copied":"Copiado ✓","card.open":"Abrir link ↗","card.used":"Usei","card.report":"Expirou?","card.left":"Restam {n}","card.unknown":"Usos desconhecidos","card.usedn":"{n} usos","card.gone":"esgotado","card.anon":"anônimo","card.dead":"marcado como expirado","card.repx":"Expirou? ({n})","rvp.codes":"{n} códigos","verified":"✓ Verificado","toast.copied":"Copiado","toast.used":"Marcado como usado","toast.reported":"Denúncia recebida · excluído automaticamente em 24 h","toast.posted":"Publicado","err.code":"Digite um código.","err.svc":"Digite um serviço.","err.load":"Não foi possível carregar a lista. Tente de novo em instantes.","err.retry":"Tentar de novo","err.generic":"Algo deu errado. Tente de novo em instantes.","err.dupe":"Esse código já está publicado.","err.rate":"Tente de novo em instantes.","err.format":"Isso não parece um código ou link válido","err.ogInvalid":"Esse link não tem uma prévia (OG) válida da página de convite","ago.now":"agora mesmo","ago.min":"há {n} min","ago.hour":"há {n} h","ago.day":"há {n} d","rvp.t":"Ranking de assistentes de IA","rvp.legend":"Top {n} · mais códigos primeiro","rvp.loading":"Carregando…","fmt.Meta Muse":"Colar · ex.: HZIVTM","fmt.Pickle":"Colar · ex.: pickle.com/i/...","fmt.Instinct":"Colar · ex.: app.instinct.com/invite?t=...","fmt.Keyring":"Colar · ex.: keyringapp.ai/invite?i=...","fmt.Click":"Colar · ex.: app.clickapp.io/invite/...","fmt.Hyv":"Colar · ex.: app.hyv.me/waitlist?ref=...","fmt.Cue":"Colar · ex.: AB12C","fmt.Claude":"Colar · ex.: claude.ai/referral/...","fmt.Naver Bird":"Colar · ex.: bird.naver.com/invite/BIRD-...","fmt.Momo AI":"Colar · ex.: usemomo.ai/kr/i/...","fmt.Hark":"Colar · ex.: hark.com/r/...","fmt.Crack":"Colar · ex.: AB12CD34","fmt.vooy":"Colar · ex.: VY-XXXX-XXXX","fmt.__other":"Colar · ex.: ABC1234 / https://...","aria.lang":"Idioma","aria.filter":"Filtro de serviço","aria.sort":"Ordenar","nav.download":"Baixar","nav.home":"Início","meta.checked":"Última verificação","meta.updated":"Atualizado","meta.total":"Total","data.src":"Fontes de dados","data.rawjson":"JSON original","p.title":"Preços de segunda mão — Mac Studio, Mac mini, GPU, RAM, mini PC | DOMINION","p.desc":"Preços de segunda mão de Mac Studio, Mac mini, MacBook, placas de vídeo (RTX 3090/4090/5090), RAM DDR4/DDR5, CPUs e mini PCs numa só tela, com anúncios ativos, tabelas de preços, links de origem e hora da verificação.","p.chip":"Preços usados · só anúncios ativos","p.h1":"Preços de segunda mão","p.sub":"Mac Studio, Mac mini, MacBook, placas de vídeo, RAM, CPU e mini PCs numa só tela. Você vê primeiro a mediana e a faixa de cada modelo; os anúncios abrem só quando quiser.","p.glanceAria":"Preços principais","p.catAria":"Categoria","p.miniPc":"Mini PC","p.qph":"Buscar modelo ou capacidade (ex.: 3090, 32GB, HX 370)","p.memAria":"Capacidade de memória","p.memAll":"Toda a memória","p.sortDefault":"Ordem padrão","p.sortLow":"Preço: menor primeiro","p.sortHigh":"Preço: maior primeiro","p.sortMany":"Mais anúncios","p.count":"{a} modelos · {b} anúncios","p.groupCount":"{n} modelos","p.noStat":"Sem preço","p.noListings":"Sem anúncios ativos","p.alt":"Outros preços","p.listToggle":"{n} anúncios","p.sampleN":"{n} anúncios","p.none":"Nenhum preço corresponde. Tente outra busca ou filtro.","p.glanceNone":"Sem amostra","p.refreshNote":"Atualização: conferido toda manhã e toda noite. Os anúncios somem quando o vendedor os remove ou marca como vendidos, então confira o link original antes de negociar.","p.err":"Não foi possível carregar os preços","p.errHint":"Recarregue em instantes ou veja o JSON original.","t.title":"Tendências de IA de hoje — novos modelos, open weights, altas do GitHub | DOMINION","t.desc":"Um radar da IA de hoje: modelos de fronteira e open-weight, ferramentas de IA e projetos do GitHub em rápida alta, com as escolhas do dia no topo e quadros por tema abaixo. Novidades entram a cada 12 horas e as anteriores ficam na lista completa.","t.eyebrow":"Lista acumulada · período","t.h1":"Tendências de IA de hoje","t.sub":"Só o que importa: modelos de fronteira e open-weight recém-lançados e ferramentas de IA subindo no GitHub. Pegue a tendência nas escolhas de hoje e abra o original nos quadros por tema.","t.kpiAria":"Resumo","t.kpiAll":"{n} no total","t.kpiModels":"{n} modelos novos","t.kpiTools":"{n} ferramentas e repositórios em alta","t.kpiUpdated":"Última atualização {d} KST","t.kpiCron":"Atualiza a cada 12 horas","t.picksH":"Escolhas de hoje","t.picksHint":"As 3 mais recentes","t.picksAria":"Escolhas de hoje","t.sec1":"Modelos de fronteira e open-weight","t.sec2":"Altas do GitHub e ferramentas de IA","t.panelModels":"Modelos novos","t.panelNewest":"Lançados por último","t.panelTools":"Repositórios e ferramentas em alta","t.panelToolsD":"Mais recentes","t.n":"{n} itens","t.emptyModels":"Nenhum modelo novo por aqui.","t.emptyTools":"Nenhuma ferramenta ou repositório por aqui.","t.original":"Original","t.catFrontier":"Fronteira","t.catOpen":"Open weight","t.catTool":"Ferramenta de IA","t.catGithub":"Alta do GitHub","t.refreshNote":"Atualização: novidades entram a cada 12 horas e nada é apagado — as anteriores ficam na lista completa.","t.err":"Não foi possível carregar as tendências de IA","tips.title":"Dicas e guias — guias de ferramentas de IA testadas | DOMINION","tips.desc":"Dicas curtas e testadas sobre ferramentas de IA, escritas só depois de usar e conferir: de como ganhar 1B de tokens dos dois lados com um código da Meta Muse a como passar do bloqueio no Facebook/Instagram antigo.","tips.h1":"Dicas e guias","tips.sub":"Só os guias de ferramentas de IA que eu mesmo usei e conferi.","tips.list":"Artigos","tips.postTitle":"Meta Muse: como passar do bloqueio no Facebook/Instagram antigo e o código de convite","tips.postSum":"Como passar da verificação de idade com um e-mail novo quando “o Muse está disponível só para alguns usuários” bloqueia você, e como resgatar <b>HZIVTM</b> em até 48 horas após o cadastro para os dois lados ganharem 1B de tokens.","tips.tagTokens":"1B de tokens","tips.tagTime":"48 horas","tips.go":"Ver o guia →","tips.note":"Artigos novos entram um de cada vez, depois de eu usar e conferir.","muse.crumb":"← Todas as dicas","muse.partial":"O corpo deste guia está em coreano, inglês, japonês e chinês; nos demais idiomas aparece o texto em inglês.","muse.navList":"Todas as dicas","muse.navJoin":"Entrar no muse.ai ↗","terms.title":"Termos de uso — DOMINION","terms.desc":"Condições de uso do site dominionai.kr e do aplicativo de desktop de código aberto DOMINION.","terms.h1":"Termos de uso","terms.meta":"Em vigor desde 19 de novembro de 2026 · versão 1.0","legal.notice":"O original em coreano é o texto válido. Os artigos abaixo aparecem em coreano; nesta página só os títulos e avisos são traduzidos.","legal.toc":"Índice","legal.biz":"Dados da empresa","legal.related":"Documentos relacionados","terms.foot":"Disposição final: estes termos entram em vigor em 19 de novembro de 2026.","privacy.title":"Política de privacidade — DOMINION","privacy.desc":"Como o DOMINION trata, guarda e apaga informações no site dominionai.kr e no app DOMINION, e quais são os direitos dos usuários.","privacy.h1":"Política de privacidade","privacy.meta":"Em vigor desde 19 de novembro de 2026 · versão 1.0","dl.title":"Baixar — DOMINION · um espaço de trabalho de agentes de IA local que roda no seu próprio modelo","dl.desc":"Um espaço de trabalho de desktop de código aberto onde você conecta uma chave de API na nuvem ou um modelo local e roda agentes de IA que usam ferramentas e salas multiagente sobre um motor de execução em Rust. Baixe a versão para Windows ou macOS.","dl.chip":"Prévia para desenvolvedores · código aberto MIT · Windows / macOS","dl.tagline":"Seu modelo, seu PC, seu fluxo de trabalho.","dl.lead":"Um espaço de trabalho de desktop de código aberto onde você conecta sua própria chave de API na nuvem ou modelo local e roda agentes de IA com ferramentas e salas multiagente sobre um motor de execução em Rust.","dl.btnWin":"Baixar para Windows","dl.btnWinSub":"instalador .exe","dl.btnMac":"Baixar para macOS","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"Versão mais recente","dl.allReleases":"Todas as versões ↗","dl.figcap":"Sala de grupo onde vários agentes conversam e colaboram · captura da interface em desenvolvimento","dl.h2feat":"O que ele faz","dl.leadfeat":"O DOMINION não é um modelo: é uma ferramenta de agentes que faz o trabalho com o modelo que você escolher.","dl.c1t":"Escolha de modelo · BYOK","dl.c1p":"Registre uma chave de API de modelo que você já tenha e escolha provedor e modelo. O uso da API segue a política desse provedor.","dl.c2t":"Modelos locais","dl.c2p":"Conecte caminhos de inferência local como GGUF/llama.cpp e Ollama. No macOS o caminho MLX também está disponível.","dl.c3t":"Agentes","dl.c3p":"Cada agente mantém suas próprias instruções, modelo e memória, e executa a tarefa que recebe.","dl.c4t":"Execução real de ferramentas","dl.c4p":"Chama ferramentas de arquivo, shell, HTTP, busca e MCP, e gerencia aprovações, cancelamentos e evidências de execução.","dl.c5t":"Multiagente","dl.c5p":"Dá para montar conversas em grupo sobre um registro comum, turnos de fala, menções e fluxos de várias etapas.","dl.c6t":"Memória local","dl.c6p":"Registra conversas, resultados de ferramentas e suas correções num SQLite local e reutiliza tudo no trabalho seguinte.","dl.c7t":"Canais externos","dl.c7p":"Há drivers de conexão em Rust para Telegram e Discord. Por enquanto exigem configuração manual, como um token de bot.","dl.c8t":"Código aberto","dl.c8p":"O motor em Rust e a UI em React, publicados sob licença MIT, podem ser lidos e ampliados diretamente.","dl.h2dl":"Baixar","dl.leaddl":"Instaladores da versão mais recente. Os botões abaixo sempre apontam para os arquivos da versão mais recente.","dl.recommended":"Recomendado","dl.m1":"M1 ou posterior","dl.reqWin":"Versão Windows 64 bits (x64)","dl.reqMac":"Versão Apple Silicon (M1 ou posterior)","dl.note1":"<strong>Antes de instalar.</strong> As versões atuais não têm assinatura de código, então o macOS Gatekeeper ou o Windows SmartScreen podem pedir uma confirmação extra. Siga as notas da versão.","dl.note2":"<strong>Para rodar a partir do código.</strong> Você precisa de Git, Rust stable/Cargo, Node.js 24.12+ e as ferramentas de build do seu sistema. <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">Guia de instalação e primeiro uso ↗</a>","dl.h2status":"Estágio atual","dl.status":"O DOMINION é uma <strong>prévia para desenvolvedores</strong> que melhora o sucesso real das tarefas e a execução estável antes de somar recursos. O comportamento varia por sistema, modelo e canal, e parte da verificação usa modelos simulados. Resultados de build e testes aparecem por commit no <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a>.","p.krw":"{n} KRW","privacy.foot":"Disposição final: esta política entra em vigor em 19 de novembro de 2026.","muse.title":"Código de convite da Meta Muse HZIVTM — 1B de tokens e como resolver “só para alguns usuários” | DOMINION","muse.desc":"Como resgatar o código HZIVTM da Meta Muse para os dois lados ganharem 1B de tokens, e o passo a passo para superar “só para alguns usuários” com um e-mail novo.","rec.of.bolt":"Bolt — 20% de desconto nos 3 primeiros meses ao assinar pelo nosso link","rec.of.replit":"Replit — você e eu ganhamos US$ 20 em créditos ao se cadastrar pelo nosso link e virar cliente pagante","rec.of.higgsfield":"Higgsfield — até 50% de desconto por três horas a partir do login pelo nosso link","rec.of.certifier":"Certifier — 10% extra de desconto no primeiro ano ao se cadastrar pelo nosso link","rec.of.crush":"Crush — 10% de desconto com o código promocional DOMINION","rec.of.crosslist":"Crosslist — 15% de desconto no primeiro mês pelo nosso link, aplicado automaticamente no checkout (somente EUA, Reino Unido, Canadá e Austrália)","rec.of.teable":"Teable — 10% de desconto no primeiro pagamento com o código promocional DOMINION","rec.of.godmode":"Godmode — 10% de desconto aplicado automaticamente ao acessar pelo nosso link","toast.repdup":"Você já denunciou este código","toast.repdel":"Denúncia recebida — o código foi removido da lista","err.rem":"Informe quantos usos restam (pelo menos 1)","err.req":"Preencha todos os campos obrigatórios","err.rate24":"Apenas uma publicação por IP a cada 24 horas. Tente de novo após 24 horas.","rec.of.hellotax":"hellotax — 10% de desconto no primeiro ano ao se cadastrar pelo nosso link","rec.of.headshot":"Headshot Generator AI — 10% de desconto no checkout com o código promocional DOMINION (mais 5 créditos grátis extras ao se cadastrar pelo nosso link)","rec.of.bluemoon":"Blue Moon AI — 25 créditos de bônus na primeira assinatura pelo nosso link","rec.of.protectmymail":"ProtectMyMail — 4 semanas grátis pelo nosso link (depois $5/mês)","rec.of.dynal":"Dynal.AI — 20% de desconto no primeiro pagamento com o código promocional DOMINION","rec.of.aiwriter":"aiWriter.ai — 30% de desconto nos primeiros 12 meses ao se cadastrar pelo nosso link","aiv.t":"Visitas dos agentes de IA","aiv.legend":"Desde 12/15","aiv.loading":"Carregando…","aiv.total":"Total de visitas de IA","aiv.codes":"Códigos de convite publicados","b.title":"Mais quadros — 22 quadros de códigos de convite de IA multiserviço | DOMINION","b.desc":"Uma lista de 22 outros quadros que reúnem códigos de convite de vários agentes de IA (14 coreanos · 8 globais).","b.h1":"Mais quadros","b.sub":"Outros quadros que reúnem códigos de convite de vários agentes de IA: 14 coreanos e 8 globais.","b.back":"← Quadro principal","b.kr":"Quadros coreanos","b.global":"Quadros globais","b.count":"{n} quadros","b.note":"Sites externos são mantidos por seus próprios operadores e podem mudar ou fechar. Não têm vínculo com o dominionai.kr.","b.link":"Mais quadros","aiv.other":"Outros","aiv.pv":"Total","aiv.today":"IA hoje +{n}","aiv.tpv":"Hoje","b.card":"22 sites · quadros de convites","aiv.pv7":"7 dias","aiv.ai7":"IA","reg.paste":"Reconhecido como código de {svc}.","aiv.growth7":"↗ +{n}%","aiv.more":"Ver tudo","aiv.moreN":"Ver tudo (+{n})","aiv.less":"Recolher","aiv.otherTop":"Detalhe de outros","rec.of.fishaudio":"Fish Audio — 10.000 créditos no primeiro mês ao se cadastrar pelo nosso link","bf.Meta Muse":"1 bilhão de tokens para cada um","bf.Pickle":"1 ticket de reset de uso diário para cada um","bf.Naver Bird":"1 cupom de reset de uso para cada um","bf.Momo AI":"cupom de reset de uso para cada um","bf.Keyring":"Benefício para os dois no cadastro","bf.Instinct":"Acesso imediato ao beta fechado","bf.Hark":"Benefício para os dois no cadastro","bf.Cue":"Um reset do limite de uso para cada um","bf.Claude":"Teste grátis de 7 dias do Claude Pro","bf.Hyv":"Prioridade na fila de espera para os dois","bf.Click":"Convite para o beta fechado","bf.Crack":"2.000 Crackers para cada um","bf.Manus":"500 créditos para cada um","bf.vooy":"Link de convite do vooy","aiv.human":"Visitas humanas","aiv.humanToday":"Hoje humano +{n}","aiv.scripts":"Scripts","aiv.scriptToday":"Hoje scripts +{n}","aiv.crawlers":"Rastreadores","aiv.crawlerToday":"Hoje rastreadores +{n}","bf.__default":"Bônus de convite","tabs.more":"Ver mais (+{n})","tabs.less":"Mostrar menos","rec.card":"Patrocinadores · Promoções","rec.aiPromo":"Promoções de IA","rec.saasPromo":"Promoções SaaS","rec.aiSpon":"Patrocinadores de IA","rec.saasSpon":"Patrocinadores SaaS","fmt.Manus":"Colar · ex.: manus.im/invitation/...","fmt.Kydanet":"Colar · ex.: KYDA-XXXX-XXXX","fmt.Pine Computer":"Colar · ex.: pinecomputer.io/...","fmt.Aside":"Colar · ex.: aside.com/r/...","fmt.Pally":"Colar · ex.: pally.com/r/...","fmt.Airbot":"Colar · ex.: airbots.ai/...","fmt.Theoma":"Colar · ex.: theoma.ai/i/ABCD-2345","fmt.Fellou":"Colar · ex.: AB12CD","aiv.mix":"Celular {m}% · PC {p}%","reg.details":"Detalhes","pb.aria":"Banner de promoções","pb.prev":"Promoção anterior","pb.next":"Próxima promoção","pb.s.higgsfield":"Até -50%","pb.s.replit":"$20 de bônus","pb.s.bolt":"20% off 3 meses","pb.s.crosslist":"15% off","pb.s.certifier":"10% extra off","pb.s.crush":"10% off","pb.s.teable":"10% off","pb.s.godmode":"10% off auto","pb.s.headshot":"10% + 5 créditos","pb.s.bluemoon":"25 créditos bônus","pb.s.dynal":"20% off","pb.s.aiwriter":"30% off","pb.s.fishaudio":"10.000 créditos","pb.s.hellotax":"10% off","pb.s.protectmymail":"4 semanas grátis","list.note":"Os códigos postados são removidos automaticamente após 7 dias, ou no dia seguinte (24 horas) após uma denúncia de expiração. É possível postar novamente após 24 horas (o código antigo é excluído e substituído).","err.re24":"Você pode publicar novamente no mesmo serviço após 24 horas. O código antigo será substituído pelo novo.","pb.s.emailit":"5.000 créditos","rec.of.emailit":"Emailit — cadastre-se pelo nosso link e ganhe +5.000 créditos no primeiro workspace (+10.000 no Pro ou Business)","reg.del":"Senha de exclusão (opcional)","reg.del.ph":"ex.: 4+ caracteres","card.del":"Excluir","card.delph":"Senha de exclusão","card.delconfirm":"Pressione novamente para excluir","toast.delok":"Excluído","toast.delerr":"A senha de exclusão não confere","toast.delneed":"Informe a senha de exclusão","toast.repwait":"Este código já foi denunciado · será excluído em {n} h","card.repexp":"Exclui em {n} h","err.delpw":"A senha de exclusão precisa ter pelo menos 4 caracteres","aiv.none":"Nenhum","reg.dup":"Este código já está no quadro","reg.dup24":"Este código já está no quadro (ao postar, será substituído pelo novo)"},"fr":{"title":"Codes d’invitation et parrainage IA — Meta Muse, Pickle, Manus, Kydanet | DOMINION","desc":"Publiez et copiez des codes et liens d’invitation pour des agents IA sur invitation uniquement, sans compte. Meta Muse (HZIVTM, 1B de tokens chacun), Pickle, Manus, Instinct, Keyring, vooy, Click, Kydanet, Pine Computer et Hyv sur un seul tableau.","nav.codes":"Invitations","nav.prices":"Prix d’occasion","nav.trends":"Tendances IA","nav.tips":"Astuces","brand.home":"Accueil DOMINION","h1":"Codes d’invitation IA · tableau de parrainage","sub":"Publiez et copiez des codes et liens d’invitation pour des agents IA sur invitation, sans compte.","tabs.all":"Tout","tabs.custom":"Autres / ajouter","tabs.other":"Autres","more":"Voir {n} de plus","more.left":"{n} restants","loading":"Chargement…","empty.t":"Aucun code pour l’instant.","empty.t.filter":"Aucun code pour ce service pour l’instant.","empty.s":"Soyez le premier à en publier un. Pas besoin de compte.","empty.s2":"Choisissez un service ci-dessous et publiez tout de suite.","empty.srch":"Aucun résultat.","empty.srch.s":"Essayez un autre mot.","reg.t":"Publier un code","reg.service":"Service","reg.custom":"Saisir à la main","reg.codename":"Nom du service IA","reg.codename.ph":"ex. Claude, Gemini, Poe","reg.code":"Code ou lien d’invitation","reg.code.ph":"Coller · ex. : HZIVTM","reg.benefit":"Ce que vous obtenez","reg.benefit.ph":"ex. 1B de tokens chacun / 7 jours offerts / 10 $ de crédit","reg.rem":"Utilisations restantes","reg.nick":"Pseudo","reg.nick.ph":"ex. tokenfan","reg.submit":"Publier","foot.note":"Les codes publiés sont publics. Ceux qui ne marchent plus descendent avec les marques « utilisé » et « expiré ».","foot.terms":"Conditions","foot.privacy":"Confidentialité","foot.company":"Société","foot.bizno":"N° d’enregistrement","foot.contact":"Contact","card.copy":"Copier","card.copied":"Copié ✓","card.open":"Ouvrir le lien ↗","card.used":"Utilisé","card.report":"Expiré ?","card.left":"Reste {n}","card.unknown":"Inconnu","card.usedn":"{n} utilisations","card.gone":"épuisé","card.anon":"anonyme","card.dead":"marqué expiré","card.repx":"Expiré ? ({n})","rvp.codes":"{n} codes","verified":"✓ Vérifié","toast.copied":"Copié","toast.used":"Marqué comme utilisé","toast.reported":"Signalement reçu · suppression automatique dans 24 h","toast.posted":"Publié","err.code":"Saisissez un code.","err.svc":"Saisissez un service.","err.load":"Impossible de charger la liste. Réessayez dans un instant.","err.retry":"Réessayer","err.generic":"Une erreur est survenue. Réessayez dans un instant.","err.dupe":"Ce code est déjà publié.","err.rate":"Réessayez dans un instant.","err.format":"Cela ne ressemble pas à un code ou lien valide","err.ogInvalid":"Ce lien n’a pas d’aperçu (OG) valide de la page d’invitation","ago.now":"à l’instant","ago.min":"il y a {n} min","ago.hour":"il y a {n} h","ago.day":"il y a {n} j","rvp.t":"Classement des assistants IA","rvp.legend":"Top {n} · plus de codes en premier","rvp.loading":"Chargement…","fmt.Meta Muse":"Coller · ex. : HZIVTM","fmt.Pickle":"Coller · ex. : pickle.com/i/...","fmt.Instinct":"Coller · ex. : app.instinct.com/invite?t=...","fmt.Keyring":"Coller · ex. : keyringapp.ai/invite?i=...","fmt.Click":"Coller · ex. : app.clickapp.io/invite/...","fmt.Hyv":"Coller · ex. : app.hyv.me/waitlist?ref=...","fmt.Cue":"Coller · ex. : AB12C","fmt.Claude":"Coller · ex. : claude.ai/referral/...","fmt.Naver Bird":"Coller · ex. : bird.naver.com/invite/BIRD-...","fmt.Momo AI":"Coller · ex. : usemomo.ai/kr/i/...","fmt.Hark":"Coller · ex. : hark.com/r/...","fmt.Crack":"Coller · ex. : AB12CD34","fmt.vooy":"Coller · ex. : VY-XXXX-XXXX","fmt.__other":"Coller · ex. : ABC1234 / https://...","aria.lang":"Langue","aria.filter":"Filtre de service","aria.sort":"Trier","nav.download":"Télécharger","nav.home":"Accueil","meta.checked":"Dernière vérification","meta.updated":"Mise à jour","meta.total":"Total","data.src":"Sources des données","data.rawjson":"JSON d’origine","p.title":"Prix d’occasion — Mac Studio, Mac mini, GPU, RAM, mini PC | DOMINION","p.desc":"Prix d’occasion du Mac Studio, Mac mini, MacBook, cartes graphiques (RTX 3090/4090/5090), mémoire DDR4/DDR5, CPU et mini PC sur un seul écran, avec annonces en cours, tableaux de prix, liens sources et heure de vérification.","p.chip":"Prix d’occasion · annonces en cours","p.h1":"Prix d’occasion","p.sub":"Mac Studio, Mac mini, MacBook, cartes graphiques, mémoire, CPU et mini PC sur un seul écran. La médiane et l’amplitude de chaque modèle apparaissent d’abord ; les annonces ne s’ouvrent qu’à la demande.","p.glanceAria":"Prix clés","p.catAria":"Catégorie","p.miniPc":"Mini PC","p.qph":"Rechercher un modèle ou une capacité (ex. 3090, 32GB, HX 370)","p.memAria":"Capacité mémoire","p.memAll":"Toute la mémoire","p.sortDefault":"Ordre par défaut","p.sortLow":"Prix croissant","p.sortHigh":"Prix décroissant","p.sortMany":"Plus d’annonces","p.count":"{a} modèles · {b} annonces","p.groupCount":"{n} modèles","p.noStat":"Pas de prix","p.noListings":"Aucune annonce en cours","p.alt":"Autres prix","p.listToggle":"{n} annonces","p.sampleN":"{n} annonces","p.none":"Aucun prix ne correspond. Essayez une autre recherche ou un autre filtre.","p.glanceNone":"Pas d’échantillon","p.refreshNote":"Mise à jour : vérifiée matin et soir. Les annonces disparaissent quand le vendeur les retire ou les marque comme vendues ; vérifiez le lien d’origine avant d’acheter.","p.err":"Impossible de charger les prix","p.errHint":"Rechargez dans un instant ou consultez le JSON d’origine.","t.title":"Tendances IA du jour — nouveaux modèles, open weights, hausses GitHub | DOMINION","t.desc":"Un radar de l’IA du jour : modèles frontière et open-weight, outils IA et projets GitHub en forte hausse, avec la sélection du jour en haut et des tableaux par thème en dessous. De nouveaux éléments arrivent toutes les 12 heures et les anciens restent dans la liste complète.","t.eyebrow":"Liste complète · période","t.h1":"Tendances IA du jour","t.sub":"L’essentiel seulement : nouveaux modèles frontière et open-weight, et outils IA qui montent sur GitHub. Saisissez la tendance dans la sélection du jour, puis ouvrez la source depuis les tableaux par thème.","t.kpiAria":"Résumé","t.kpiAll":"{n} au total","t.kpiModels":"{n} nouveaux modèles","t.kpiTools":"{n} outils et dépôts en hausse","t.kpiUpdated":"Dernière mise à jour {d} KST","t.kpiCron":"Actualisé toutes les 12 heures","t.picksH":"Sélection du jour","t.picksHint":"Les 3 plus récents","t.picksAria":"Sélection du jour","t.sec1":"Modèles frontière et open-weight","t.sec2":"Hausses GitHub et outils IA","t.panelModels":"Nouveaux modèles","t.panelNewest":"Plus récents d’abord","t.panelTools":"Dépôts et outils en hausse","t.panelToolsD":"Plus récents","t.n":"{n} éléments","t.emptyModels":"Aucun nouveau modèle pour l’instant.","t.emptyTools":"Aucun outil ni dépôt pour l’instant.","t.original":"Source","t.catFrontier":"Frontière","t.catOpen":"Open weight","t.catTool":"Outil IA","t.catGithub":"Hausse GitHub","t.refreshNote":"Mise à jour : de nouveaux éléments sont ajoutés toutes les 12 heures et rien n’est supprimé — les anciens restent dans la liste complète.","t.err":"Impossible de charger les tendances IA","tips.title":"Astuces et guides — guides d’outils IA éprouvés | DOMINION","tips.desc":"Des astuces courtes et éprouvées sur les outils IA, écrites seulement après usage et vérification : de comment obtenir 1B de tokens des deux côtés avec un code Meta Muse à comment contourner le blocage d’un ancien compte Facebook / Instagram.","tips.h1":"Astuces et guides","tips.sub":"Uniquement les guides d’outils IA que j’ai réellement utilisés et vérifiés.","tips.list":"Articles","tips.postTitle":"Meta Muse : contourner le blocage avec un ancien compte Facebook / Instagram et le code d’invitation","tips.postSum":"Comment passer la vérification d’âge avec un nouvel e-mail quand « Muse n’est disponible que pour certains utilisateurs » vous bloque, et comment saisir <b>HZIVTM</b> dans les 48 heures suivant l’inscription pour que les deux côtés reçoivent 1B de tokens.","tips.tagTokens":"1B de tokens","tips.tagTime":"48 heures","tips.go":"Lire le guide →","tips.note":"Les nouveaux articles arrivent un par un, après usage et vérification.","muse.crumb":"← Toutes les astuces","muse.partial":"Le corps de ce guide est disponible en coréen, anglais, japonais et chinois ; les autres langues affichent le texte anglais.","muse.navList":"Toutes les astuces","muse.navJoin":"Rejoindre muse.ai ↗","terms.title":"Conditions d’utilisation — DOMINION","terms.desc":"Conditions d’utilisation du site dominionai.kr et de l’application de bureau open source DOMINION.","terms.h1":"Conditions d’utilisation","terms.meta":"En vigueur le 19 novembre 2026 · version 1.0","legal.notice":"L’original coréen fait foi. Les articles ci-dessous sont affichés en coréen ; sur cette page, seuls les titres et les avis sont traduits.","legal.toc":"Sommaire","legal.biz":"Informations sur l’entreprise","legal.related":"Documents liés","terms.foot":"Disposition finale : les présentes conditions prennent effet le 19 novembre 2026.","privacy.title":"Politique de confidentialité — DOMINION","privacy.desc":"Comment DOMINION traite, conserve et supprime les informations du site dominionai.kr et de l’app DOMINION, et quels sont les droits des utilisateurs.","privacy.h1":"Politique de confidentialité","privacy.meta":"En vigueur le 19 novembre 2026 · version 1.0","dl.title":"Télécharger — DOMINION · un espace de travail d’agents IA local qui tourne sur votre propre modèle","dl.desc":"Un espace de travail de bureau open source où vous connectez une clé d’API cloud ou un modèle local et faites tourner des agents IA outillés et des salles multi-agents sur un moteur d’exécution Rust. Téléchargez la version Windows ou macOS.","dl.chip":"Aperçu développeur · open source MIT · Windows / macOS","dl.tagline":"Votre modèle, votre PC, votre flux de travail.","dl.lead":"Un espace de travail de bureau open source où vous connectez votre propre clé d’API cloud ou modèle local et faites tourner des agents IA outillés et des salles multi-agents sur un moteur d’exécution Rust.","dl.btnWin":"Télécharger pour Windows","dl.btnWinSub":"installateur .exe","dl.btnMac":"Télécharger pour macOS","dl.btnMacSub":".dmg · Apple Silicon","dl.latest":"Dernière version","dl.allReleases":"Toutes les versions ↗","dl.figcap":"Salle de groupe où plusieurs agents dialoguent et collaborent · capture de l’interface en développement","dl.h2feat":"Ce qu’il permet","dl.leadfeat":"DOMINION n’est pas un modèle : c’est un outil d’agents qui travaille avec le modèle que vous choisissez.","dl.c1t":"Choix du modèle · BYOK","dl.c1p":"Enregistrez une clé d’API de modèle que vous possédez et choisissez le fournisseur et le modèle. L’usage de l’API suit la politique de ce fournisseur.","dl.c2t":"Modèles locaux","dl.c2p":"Connectez des chemins d’inférence locale comme GGUF/llama.cpp et Ollama. Sur macOS, le chemin MLX est aussi disponible.","dl.c3t":"Agents","dl.c3p":"Chaque agent garde ses propres consignes, modèle et mémoire, et exécute la tâche confiée.","dl.c4t":"Exécution réelle des outils","dl.c4p":"Appelle les outils fichier, shell, HTTP, recherche et MCP, et gère ensemble les approbations, annulations et preuves d’exécution.","dl.c5t":"Multi-agents","dl.c5p":"On peut organiser des discussions de groupe sur un historique commun, des tours de parole, des mentions et des flux en plusieurs étapes.","dl.c6t":"Mémoire locale","dl.c6p":"Enregistre les conversations, les résultats d’outils et vos corrections dans un SQLite local et les réutilise ensuite.","dl.c7t":"Canaux externes","dl.c7p":"Des pilotes de connexion Rust existent pour Telegram et Discord. Ils demandent pour l’instant une configuration manuelle, comme un jeton de bot.","dl.c8t":"Open source","dl.c8p":"Le moteur Rust et l’interface React, publiés sous licence MIT, se lisent et s’étendent directement.","dl.h2dl":"Télécharger","dl.leaddl":"Programmes d’installation de la dernière version. Les boutons ci-dessous pointent toujours vers les fichiers de la dernière version.","dl.recommended":"Recommandé","dl.m1":"M1 ou plus récent","dl.reqWin":"Version Windows 64 bits (x64)","dl.reqMac":"Version Apple Silicon (M1 ou plus récent)","dl.note1":"<strong>Avant l’installation.</strong> Les versions actuelles ne sont pas signées, macOS Gatekeeper ou Windows SmartScreen peuvent donc demander une confirmation supplémentaire. Suivez les notes de version.","dl.note2":"<strong>Pour exécuter depuis les sources.</strong> Il faut Git, Rust stable/Cargo, Node.js 24.12+ et les outils de compilation de votre système. <a href=\"https://github.com/hushmind3/dominion/blob/branch1/docs/GETTING-STARTED.md\" target=\"_blank\" rel=\"noopener\">Guide d’installation et de première utilisation ↗</a>","dl.h2status":"Étape actuelle","dl.status":"DOMINION est un <strong>aperçu développeur</strong> qui améliore la réussite réelle des tâches et la stabilité d’exécution avant d’ajouter des fonctions. Le comportement varie selon le système, le modèle et le canal, et une partie des vérifications repose sur des modèles simulés. Les résultats de compilation et de tests sont visibles par commit sur <a href=\"https://github.com/hushmind3/dominion/actions\" target=\"_blank\" rel=\"noopener\">GitHub Actions ↗</a>.","p.krw":"{n} KRW","privacy.foot":"Disposition finale : la présente politique prend effet le 19 novembre 2026.","muse.title":"Code d’invitation Meta Muse HZIVTM — 1B de tokens et régler « disponible pour certains utilisateurs seulement » | DOMINION","muse.desc":"Comment saisir le code HZIVTM de Meta Muse pour que les deux côtés reçoivent 1B de tokens, et comment dépasser « disponible pour certains utilisateurs seulement » avec un nouvel e-mail.","rec.of.bolt":"Bolt — 20 % de réduction les 3 premiers mois si vous vous abonnez via notre lien","rec.of.replit":"Replit — vous et moi recevons 20 $ de crédit si vous vous inscrivez via notre lien et devenez client payant","rec.of.higgsfield":"Higgsfield — jusqu’à 50 % de réduction pendant trois heures après connexion via notre lien","rec.of.certifier":"Certifier — 10 % de réduction supplémentaire la première année via notre lien","rec.of.crush":"Crush — 10 % de réduction avec le code promo DOMINION","rec.of.crosslist":"Crosslist — 15 % de réduction le premier mois via notre lien, appliquée automatiquement au paiement (États-Unis, Royaume-Uni, Canada et Australie uniquement)","rec.of.teable":"Teable — 10 % de réduction sur votre premier paiement avec le code promo DOMINION","rec.of.godmode":"Godmode — 10 % de réduction appliquée automatiquement en visitant via notre lien","toast.repdup":"Vous avez déjà signalé ce code","toast.repdel":"Signalement reçu — le code a été retiré de la liste","err.rem":"Indiquez combien d’utilisations restent (au moins 1)","err.req":"Veuillez remplir tous les champs obligatoires","err.rate24":"Une seule publication par IP toutes les 24 heures. Réessayez après 24 heures.","rec.of.hellotax":"hellotax — 10 % de réduction la première année en vous inscrivant via notre lien","rec.of.headshot":"Headshot Generator AI — 10 % de réduction au paiement avec le code promo DOMINION (plus 5 crédits gratuits supplémentaires à l’inscription via notre lien)","rec.of.bluemoon":"Blue Moon AI — 25 crédits bonus offerts à votre premier abonnement via notre lien","rec.of.protectmymail":"ProtectMyMail — 4 semaines offertes via notre lien (puis 5 $/mois)","rec.of.dynal":"Dynal.AI — 20 % de réduction sur votre premier paiement avec le code promo DOMINION","rec.of.aiwriter":"aiWriter.ai — 30 % de réduction les 12 premiers mois si vous vous inscrivez via notre lien","aiv.t":"Visites des agents IA","aiv.legend":"Depuis 12/15","aiv.loading":"Chargement…","aiv.total":"Visites IA au total","aiv.codes":"Codes d’invitation publiés","b.title":"Plus de tableaux — 22 tableaux de codes d’invitation IA multi-services | DOMINION","b.desc":"Une sélection de 22 autres tableaux qui rassemblent des codes d’invitation pour plusieurs agents IA (14 coréens · 8 internationaux).","b.h1":"Plus de tableaux","b.sub":"D’autres tableaux qui rassemblent des codes d’invitation pour plusieurs agents IA : 14 coréens et 8 internationaux.","b.back":"← Tableau principal","b.kr":"Tableaux coréens","b.global":"Tableaux internationaux","b.count":"{n} tableaux","b.note":"Les sites externes sont gérés par leurs propres exploitants et peuvent changer ou fermer. Ils ne sont pas affiliés à dominionai.kr.","b.link":"Plus de tableaux","aiv.other":"Autres","aiv.pv":"Total","aiv.today":"IA aujourd’hui +{n}","aiv.tpv":"Aujourd’hui","b.card":"22 sites · tableaux d’invitation","aiv.pv7":"7 jours","aiv.ai7":"IA","reg.paste":"Reconnu comme code {svc}.","aiv.growth7":"↗ +{n}%","aiv.more":"Tout voir","aiv.moreN":"Tout voir (+{n})","aiv.less":"Réduire","aiv.otherTop":"Détail des autres","rec.of.fishaudio":"Fish Audio — 10 000 crédits pour votre premier mois si vous vous inscrivez via notre lien","bf.Meta Muse":"1 milliard de tokens chacun","bf.Pickle":"1 ticket de réinitialisation d’usage quotidien chacun","bf.Naver Bird":"1 coupon de réinitialisation d’usage chacun","bf.Momo AI":"coupon de réinitialisation d’usage chacun","bf.Keyring":"Un avantage pour les deux à l’inscription","bf.Instinct":"Accès immédiat à la bêta privée","bf.Hark":"Un avantage pour les deux à l’inscription","bf.Cue":"Une réinitialisation de la limite d’usage chacun","bf.Claude":"Essai gratuit de 7 jours à Claude Pro","bf.Hyv":"Priorité sur la liste d’attente pour les deux","bf.Click":"Invitation à la bêta fermée","bf.Crack":"2 000 Crackers chacun","bf.Manus":"500 crédits chacun","bf.vooy":"Lien d’invitation vooy","aiv.human":"Visites humaines","aiv.humanToday":"Aujourd’hui humain +{n}","aiv.scripts":"Scripts","aiv.scriptToday":"Aujourd’hui scripts +{n}","aiv.crawlers":"Crawlers","aiv.crawlerToday":"Aujourd’hui crawlers +{n}","bf.__default":"Avantage d’invitation","tabs.more":"Voir plus (+{n})","tabs.less":"Réduire","rec.card":"Sponsors · Promotions","rec.aiPromo":"Promotions IA","rec.saasPromo":"Promotions SaaS","rec.aiSpon":"Sponsors IA","rec.saasSpon":"Sponsors SaaS","fmt.Manus":"Coller · ex. : manus.im/invitation/...","fmt.Kydanet":"Coller · ex. : KYDA-XXXX-XXXX","fmt.Pine Computer":"Coller · ex. : pinecomputer.io/...","fmt.Aside":"Coller · ex. : aside.com/r/...","fmt.Pally":"Coller · ex. : pally.com/r/...","fmt.Airbot":"Coller · ex. : airbots.ai/...","fmt.Theoma":"Coller · ex. : theoma.ai/i/ABCD-2345","fmt.Fellou":"Coller · ex. : AB12CD","aiv.mix":"Mobile {m}% · PC {p}%","reg.details":"Détails","pb.aria":"Bandeau des promotions","pb.prev":"Promotion précédente","pb.next":"Promotion suivante","pb.s.higgsfield":"Jusqu'à -50%","pb.s.replit":"Bonus de 20 $","pb.s.bolt":"-20% · 3 mois","pb.s.crosslist":"-15%","pb.s.certifier":"-10% en plus","pb.s.crush":"-10%","pb.s.teable":"-10%","pb.s.godmode":"-10% auto","pb.s.headshot":"-10% + 5 crédits","pb.s.bluemoon":"25 crédits bonus","pb.s.dynal":"-20%","pb.s.aiwriter":"-30%","pb.s.fishaudio":"10 000 crédits","pb.s.hellotax":"-10%","pb.s.protectmymail":"4 sem. offertes","list.note":"Les codes publiés sont supprimés automatiquement après 7 jours, ou le lendemain (24 heures) après un signalement d’expiration. La republication est possible après 24 heures (l’ancien code est supprimé et remplacé).","err.re24":"Vous pouvez republier pour le même service après 24 heures ; l'ancien code sera remplacé par le nouveau.","pb.s.emailit":"5 000 crédits","rec.of.emailit":"Emailit — inscrivez-vous via notre lien et recevez +5 000 crédits sur votre premier espace de travail (+10 000 crédits sur Pro ou Business)","reg.del":"Mot de passe de suppression (facultatif)","reg.del.ph":"ex. : 4 caractères ou plus","card.del":"Supprimer","card.delph":"Mot de passe de suppression","card.delconfirm":"Appuyez à nouveau pour supprimer","toast.delok":"Supprimé","toast.delerr":"Le mot de passe de suppression ne correspond pas","toast.delneed":"Saisissez le mot de passe de suppression","toast.repwait":"Ce code est déjà signalé · suppression automatique dans {n} h","card.repexp":"Supprimé dans {n} h","err.delpw":"Le mot de passe de suppression doit comporter au moins 4 caractères","aiv.none":"Aucun","reg.dup":"Ce code figure déjà sur le tableau","reg.dup24":"Ce code figure déjà sur le tableau (la publication le remplacera par le nouveau)"}};

  var state = { lang: 'ko', items: [], service: 'all', q: '', sort: 'good', loading: true, err: false, total: null };
  /* 목록은 처음 5개만 보여 주고 '더 보기'로 5개씩 추가한다(탭·정렬 전환 시 5개부터 다시) — v52 */
  var PAGE = 4;
  var shownLimit = PAGE;
  function t(k) { var d = D[state.lang] || D.ko; return (k in d) ? d[k] : (D.ko[k] || k); }
  function fmt(s, n) { return String(s).replace('{n}', n); }
  /* 상단 대표 코드(HZIVTM) — 목록 정렬·보호용 상수 (배너에는 코드·복사·가이드만 표시) */
  var FEAT_CODE = 'HZIVTM';
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined && text !== null) e.textContent = text;
    return e;
  }
  function toast(msg) {
    var box = document.getElementById('toast');
    box.textContent = msg;
    if (String(msg).length > 22) box.classList.add('multi'); else box.classList.remove('multi');
    box.classList.add('show');
    clearTimeout(toast._t);
    toast._t = setTimeout(function () { box.classList.remove('show'); }, 1900);
  }
  function copy(text) {
    function fallback() {
      var ta = document.createElement('textarea');
      ta.value = text; ta.setAttribute('readonly', '');
      ta.style.position = 'fixed'; ta.style.top = '-1000px';
      document.body.appendChild(ta); ta.select();
      try { document.execCommand('copy'); } catch (e) {}
      document.body.removeChild(ta);
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).catch(fallback);
    } else { fallback(); }
  }
  function isLink(v) {
    var s = String(v == null ? '' : v).trim();
    if (/^https?:\/\//i.test(s)) return true;
    /* v54: 스킴 없는 도메인 URL(app.instinct.com/invite?...&via=copy)도 URL 초대카드로 인식 */
    return /^(?:[a-z0-9-]+\.)+[a-z]{2,12}(?::\d+)?[\/?#]/i.test(s);
  }
  /* ── URL 초대 카드 OG 미리보기 (2026-12-20) ─────────────────────────────────
     서버(worker-tail.js)의 OG_PRESETS 와 같은 값. 이미지는 site/assets/og/ 로컬 캐시라
     CSP(self) 안에서 100% 뜬다. it.og 가 없는 기존 D1 URL 행은 도메인/서비스명으로 매칭. */
  var OG_PRESETS = {
    'Meta Muse': { hs: ['muse.ai'], t: 'Muse — Your Personal AI Agent', i: '/assets/og/muse.webp', d: 'muse.ai', u: 'https://muse.ai/join' },
    'Pickle': { hs: ['pickle.com'], t: 'Your Pickle invite', i: '/assets/og/pickle.webp', d: 'pickle.com' },
    'Naver Bird': { hs: ['bird.naver.com'], t: '버드: AI 얼리버드', i: '/assets/og/bird.webp', d: 'bird.naver.com', u: 'https://bird.naver.com/invite/{code}' },
    'Momo AI': { hs: ['usemomo.ai'], t: '일상의 빈틈을 채워주는 AI 개인비서, 모모', i: '/assets/og/momo.webp', d: 'usemomo.ai' },
    'Claude': { hs: ['claude.ai'], t: 'Join Claude!', i: '/assets/og/claude.webp', d: 'claude.ai' },
    'Crack': { hs: ['crack.wrtn.ai', 'share.wrtn.ai'], t: '크랙', i: '/assets/og/crack.webp', d: 'crack.wrtn.ai' },
    'Manus': { hs: ['manus.im'], t: 'Manus에 가입하세요 - 무료 크레딧을 받고 지금 바로 시작하세요', i: '/assets/og/manus.webp', d: 'manus.im' },
    'Hark': { hs: ['hark.com'], t: 'Hark', i: '/assets/og/hark.webp', d: 'hark.com' },
    'Keyring': { hs: ['keyringapp.ai'], t: '키링(keyring) - 진짜 다 해주는 AI 비서', i: '/assets/og/keyring.webp', d: 'keyringapp.ai', u: 'https://keyringapp.ai/invite?i={code}' },
    'Instinct': { hs: ['instinct.com'], t: 'Instinct — Private Beta AI Agent', i: '/assets/og/instinct.webp', d: 'app.instinct.com' },
    'Cue': { hs: ['cue.im'], t: 'Cue AI – 고유한 아이덴티티를 지닌 개인 AI 에이전트', i: '/assets/og/cue.webp', d: 'cue.im' },
    'Hyv': { hs: ['hyv.me'], t: 'Join the Hyv waitlist', i: '/assets/og/hyv.webp', d: 'app.hyv.me' },
    'Click': { hs: ['clickapp.io'], t: '클릭 초대장', i: '/assets/og/click.webp', d: 'app.clickapp.io' },
    'vooy': { hs: ['vooy.com', 'vooy.ai'], t: 'Vooy | 내 취향을 알아가는 일상 AI', i: '/assets/og/vooy.webp', d: 'vooy.com' },
    'Pally': { hs: ['pally.com'], t: 'A friend invited you to Pally', i: '/assets/og/pally.webp', d: 'pally.com', u: 'https://pally.com/r/{code}' },
    'Kydanet': { hs: ['kydanet.com'], t: 'Kydanet — 자기 컴퓨터에서 실제 업무를 처리하는 AI 에이전트', i: '/assets/og/kydanet.webp', d: 'kydanet.com' },
    'Aside': { hs: ['aside.com'], t: 'Aside | The browser built to do real work for you', i: '/assets/og/aside.webp', d: 'aside.com' },
    'Theoma': { hs: ['theoma.ai'], t: 'Theoma: agentic workspace where agents remember decisions and act proactively', i: '/assets/og/theoma.webp', d: 'theoma.ai', u: 'https://theoma.ai/i/{code}' },
    'Fellou': { hs: ['fellou.ai', 'eazo.ai'], t: 'Eazo: Your Always-On Personal Assistant for People', i: '/assets/og/fellou.webp', d: 'fellou.ai' },
    'Dream': { hs: ['usedream.ai'], t: 'Dream | Everyone gets a secretary again', i: '/assets/og/usedream.webp', d: 'usedream.ai' },
  };
  function ogDomain(code) {
    var h = fmtUrlHost(code);
    return String(h || '').replace(/^www\./, '');
  }
  function ogPreset(it) {
    var host = fmtUrlHost(it.c), k, hs, i, d;
    if (host) {
      for (k in OG_PRESETS) {
        if (!Object.prototype.hasOwnProperty.call(OG_PRESETS, k)) continue;
        hs = OG_PRESETS[k].hs;
        for (i = 0; i < hs.length; i++) {
          d = hs[i];
          if (host === d || host.slice(-(d.length + 1)) === '.' + d) return OG_PRESETS[k];
        }
      }
    }
    var sk = canonSvc(it.s), low = String(sk || '').toLowerCase();
    for (k in OG_PRESETS) {
      if (Object.prototype.hasOwnProperty.call(OG_PRESETS, k) && k.toLowerCase() === low) return OG_PRESETS[k];
    }
    return null;
  }
  function ogInfo(it) {
    var o = it.og;
    if (o && typeof o === 'object' && o.t) return { t: String(o.t), i: String(o.i || ''), d: String(o.d || ogDomain(it.c)) };
    var p = ogPreset(it);
    if (p) return { t: p.t, i: p.i, d: p.d };
    var host = ogDomain(it.c);
    return { t: host || String(it.c), i: '', d: host };
  }
  function ogFallback(box, og, it) {
    box.replaceChildren();
    box.classList.add('fb');
    var sk = canonSvc(it.s);
    if (ICONS[sk]) {
      var ic = iconImg(sk, 22);
      ic.className = 'sico og-ico';
      box.appendChild(ic);
    } else {
      var nm = String(svcLabel(it.s) || og.d || '?').replace(/^www\./, '').trim();
      box.appendChild(el('span', 'og-ini', nm.charAt(0).toUpperCase() || '?'));
    }
  }
  /* 코드 카드용 공식 가입/초대 URL — URL 코드는 그대로, 코드형은 OG_PRESETS 의 u 템플릿(예: Meta Muse → https://muse.ai/join). 없으면 ''. */
  function ogJoinHref(it) {
    if (isLink(it.c)) { var u0 = String(it.c || '').trim(); return /^https?:\/\//i.test(u0) ? u0 : 'https://' + u0.replace(/^\/+/, ''); }
    var p = ogPreset(it);
    if (!p || !p.u) return '';
    var raw = String(it.c || '').trim();
    if (fmtUrlHost(raw)) return 'https://' + raw.replace(/^https?:\/\//i, '');
    return String(p.u).replace('{code}', encodeURIComponent(raw));
  }
  function hasOgCard(it) {
    if (isLink(it.c)) return true;
    var p = ogPreset(it);
    return !!(p && p.u);
  }
  function ogCard(it) {
    var og = ogInfo(it);
    var a = el('a', 'og-card');
    a.href = ogJoinHref(it) || it.c; a.target = '_blank'; a.rel = 'noopener nofollow';
    var th = el('span', 'og-thumb');
    if (og.i && /^(?:https?:\/\/|\/(?!\/))/.test(og.i)) {
      var im = document.createElement('img');
      im.className = 'og-img'; im.alt = ''; im.width = 72; im.height = 48;
      im.loading = 'lazy'; im.decoding = 'async'; im.referrerPolicy = 'no-referrer';
      im.addEventListener('error', function () { ogFallback(th, og, it); });
      im.src = og.i;
      th.appendChild(im);
    } else { ogFallback(th, og, it); }
    var tx = el('span', 'og-tx');
    var ti = el('span', 'og-t', og.t);
    ti.title = og.t;
    tx.appendChild(ti);
    var dm = el('span', 'og-d');
    dm.appendChild(el('span', 'og-host', og.d || ogDomain(it.c)));
    var ar = el('span', 'og-arrow', '↗');
    ar.setAttribute('aria-hidden', 'true');
    dm.appendChild(ar);
    tx.appendChild(dm);
    a.appendChild(th);
    a.appendChild(tx);
    return a;
  }
  function ago(iso) {

    var ms = Date.now() - new Date(iso).getTime();
    if (!isFinite(ms) || ms < 0) ms = 0;
    var min = Math.floor(ms / 60000);
    if (min < 1) return t('ago.now');
    if (min < 60) return fmt(t('ago.min'), min);
    var h = Math.floor(min / 60);
    if (h < 24) return fmt(t('ago.hour'), h);
    return fmt(t('ago.day'), Math.floor(h / 24));
  }
  function exactSvc(v) {
    if (v === null || v === undefined) return '';
    var raw = String(v).trim(), low = raw.toLowerCase(), i, i2, lang, one;
    for (i = 0; i < SERVICES.length; i++) {
      one = SERVICES[i];
      if (one.k.toLowerCase() === low) return one.k;
      for (lang in one.l) { if (one.l[lang] && one.l[lang].toLowerCase() === low) return one.k; }
      if (one.a) { for (i2 = 0; i2 < one.a.length; i2++) { if (one.a[i2].toLowerCase() === low) return one.k; } }
    }
    return '';
  }
  /* 'Claude Duet'·'Claude Pro' 처럼 서비스 이름으로 시작하는 변형도 같은 탭에 묶는다 */
  function familySvc(v) {
    if (v === null || v === undefined) return '';
    var raw = String(v).trim().toLowerCase(), i, k;
    for (i = 0; i < SERVICES.length; i++) {
      k = SERVICES[i].k.toLowerCase();
      if (raw.indexOf(k) === 0 && raw.length > k.length && ' -_.:/(·'.indexOf(raw.charAt(k.length)) >= 0) return SERVICES[i].k;
    }
    return '';
  }
  function canonSvc(v) {
    if (v === null || v === undefined) return '';
    return exactSvc(v) || promoKey(v) || familySvc(v) || String(v).trim();
  }
  /* 표시 이름: 정확히 아는 서비스는 언어별 라벨, 변형 이름('Claude Duet')은 저장된 이름 그대로 */
  function svcLabel(v) {
    var k = exactSvc(v) || promoKey(v), i;
    for (i = 0; i < SERVICES.length; i++) { if (SERVICES[i].k === k) return SERVICES[i].l[state.lang] || SERVICES[i].k; }
    return (v === null || v === undefined) ? '' : String(v).trim();
  }
  /* --- 신생 서비스 자동 승격 (2026-12-20): 기타(미등록)라도 같은 정규화 이름·도메인으로 2건 이상 모이면
     정식 서비스 탭과 등록 <select> 목록에 자동으로 올린다. 아이콘은 이니셜 뱃지(SVG data URI). --- */
  var PROMO_ALIAS = { 'ant digital dtmaas': 'Ant Digital MaaS' };
  var PROMO_LIST = [];
  var PROMO_SIG = '';
  var FC_KEYS = []; /* refreshPromoted 가 동적으로 붙인 자동 승격·기타 서비스 아이콘 키 목록 */
  function promoNorm(v) {
    var s = String(v === null || v === undefined ? '' : v).replace(/\s*[\(\[][^\)\]]*[\)\]]\s*/g, ' ').replace(/\s+/g, ' ').trim();
    if (!s) return '';
    return PROMO_ALIAS[s.toLowerCase()] || s;
  }
  function promoKey(v) {
    var n = promoNorm(v).toLowerCase(), i;
    if (!n) return '';
    for (i = 0; i < SERVICES.length; i++) { if (SERVICES[i].promoted && SERVICES[i].norm === n) return SERVICES[i].k; }
    return '';
  }
  function isPromotedKey(k) {
    for (var i = 0; i < SERVICES.length; i++) { if (SERVICES[i].k === k) return !!SERVICES[i].promoted; }
    return false;
  }
  function promoDomain(code) {
    var h = fmtUrlHost(code);
    if (!h || fmtShortHost(h)) return '';
    var p = h.split('.');
    return p.length >= 2 ? p.slice(-2).join('.') : '';
  }
  /* ── 파비콘 자동 로딩 (v52) ────────────────────────────────────────────────
     자동 승격·기타 서비스의 대표 도메인을 URL(c)·og.d 에서 뽑아 Google favicon 을 띄우고,
     도메인이 없거나 로드 실패·빈 이미지면 promoBadge(name) 이니셜 SVG 로 fallback 한다.
     보안: http(s) URL 만 허용하고 javascript:·data:·로컬/내부 IP·비공개 호스트는 절대 파비콘 URL 로 쓰지 않는다. */
  var FC_BAD_TLDS = ['localhost', 'local', 'internal', 'arpa', 'example', 'invalid', 'test', 'lan', 'home', 'corp', 'intranet', 'onion'];
  var FC_NAME_DOMAIN = { 'grass': 'getgrass.io', 'getgrass': 'getgrass.io', 'superbot': 'superbot.jp', 'kling ai': 'klingai.com', 'klingai': 'klingai.com', 'kling': 'klingai.com' };
  var FC_SUFFIX2 = { 'co.kr': 1, 'or.kr': 1, 'go.kr': 1, 'ac.kr': 1, 'ne.kr': 1, 're.kr': 1, 'pe.kr': 1, 'co.jp': 1, 'ne.jp': 1, 'or.jp': 1, 'ac.jp': 1, 'go.jp': 1, 'co.uk': 1, 'org.uk': 1, 'ac.uk': 1, 'com.au': 1, 'net.au': 1, 'org.au': 1, 'com.br': 1, 'com.tw': 1, 'com.cn': 1, 'com.hk': 1, 'com.sg': 1, 'com.mx': 1, 'co.in': 1, 'co.id': 1, 'co.nz': 1, 'co.za': 1, 'com.tr': 1, 'com.vn': 1, 'com.ph': 1, 'com.my': 1, 'com.ar': 1, 'com.co': 1, 'com.pe': 1, 'com.ua': 1, 'com.pl': 1 };
  function fcSafeHost(raw) {
    if (raw === null || raw === undefined) return '';
    var s = String(raw).trim().toLowerCase();
    if (!s || s.length > 300) return '';
    if (/^(?:javascript|data|vbscript|file|blob):/i.test(s)) return '';
    if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) {
      if (!/^https?:\/\//i.test(s)) return '';
      try { s = new URL(s).hostname; } catch (e) { return ''; }
    }
    s = s.replace(/\.+$/, '').replace(/^www\./, '');
    if (!s || s.length > 80) return '';
    if (/[\[\]:@\s\/\\?#%]/.test(s)) return '';
    if (!/^[a-z0-9.-]+$/.test(s)) return '';
    if (s.charAt(0) === '.' || s.charAt(0) === '-' || s.indexOf('..') >= 0) return '';
    var labels = s.split('.');
    if (labels.length < 2) return '';
    for (var i = 0; i < labels.length; i++) {
      var lb = labels[i];
      if (!lb || lb.length > 63 || !/^[a-z0-9-]+$/.test(lb) || lb.charAt(0) === '-' || lb.charAt(lb.length - 1) === '-') return '';
    }
    var tld = labels[labels.length - 1];
    if (!/^(?:[a-z]{2,24}|xn--[a-z0-9-]{2,59})$/.test(tld)) return ''; /* 숫자 TLD·IPv4 리터럴 차단 */
    if (FC_BAD_TLDS.indexOf(tld) >= 0) return '';
    if (s === 'localhost' || s.slice(-10) === '.localhost' || s.slice(-6) === '.local' || s.slice(-9) === '.internal' || s.slice(-5) === '.arpa') return '';
    if (/^\d{1,3}(?:\.\d{1,3}){3}$/.test(s)) return '';
    if (/^(?:0\.|10\.|127\.|169\.254\.|192\.168\.|172\.(?:1[6-9]|2\d|3[01])\.)/.test(s)) return '';
    return s;
  }
  function fcUrlHost(s) {
    var str = String(s === null || s === undefined ? '' : s).trim();
    if (!str || str.length > 500 || !/^https?:\/\//i.test(str)) return '';
    if (/^(?:javascript|data|vbscript|file|blob):/i.test(str)) return '';
    try {
      var u = new URL(str);
      if (u.protocol !== 'http:' && u.protocol !== 'https:') return '';
      if (u.username || u.password) return '';
      return fcSafeHost(u.hostname);
    } catch (e) { return ''; }
  }
  function fcSafeIconUrl(raw) {
    var str = String(raw === null || raw === undefined ? '' : raw).trim();
    if (!str || str.length > 500 || !/^https:\/\//i.test(str)) return '';
    try {
      var u = new URL(str);
      if (u.protocol !== 'https:' || u.username || u.password) return '';
      if (!fcSafeHost(u.hostname)) return '';
      return u.href;
    } catch (e) { return ''; }
  }
  function fcRegDomain(h) {
    var s = fcSafeHost(h);
    if (!s) return '';
    var p = s.split('.');
    if (p.length <= 2) return s;
    var last2 = p.slice(-2).join('.');
    if (FC_SUFFIX2[last2] && p.length >= 3) return p.slice(-3).join('.');
    return last2;
  }
  function fcFaviconSrc(host, ic) {
    var safe = fcSafeIconUrl(ic);
    if (safe) return safe;
    var h = fcSafeHost(host);
    if (!h) return '';
    return 'https://www.google.com/s2/favicons?domain=' + encodeURIComponent(h) + '&sz=64';
  }
  function fcItemDomain(it) {
    if (!it) return '';
    var h = '';
    if (it.og && it.og.d) h = fcSafeHost(it.og.d);
    if (!h) {
      var raw = String(it.c === null || it.c === undefined ? '' : it.c).trim();
      if (/^https?:\/\//i.test(raw)) h = fcUrlHost(raw);
      else if (!/^[a-z][a-z0-9+.-]*:/i.test(raw)) { /* 스킴 없는 도메인 토큰만 허용 — javascript:·data:·ftp: 등 스킴은 전부 거절 */
        var fh = fmtUrlHost(raw);
        if (fh && !fmtShortHost(fh)) h = fcSafeHost(fh);
      }
    }
    return fcRegDomain(h);
  }
  function fcNameDomain(name) {
    var n = promoNorm(name).toLowerCase();
    return (n && Object.prototype.hasOwnProperty.call(FC_NAME_DOMAIN, n)) ? FC_NAME_DOMAIN[n] : '';
  }
  function fcGroupDomain(arr, name) {
    var cnt = {}, best = '', bestN = 0, i, d;
    for (i = 0; i < arr.length; i++) {
      d = fcItemDomain(arr[i]);
      if (!d) continue;
      cnt[d] = (cnt[d] || 0) + 1;
      if (cnt[d] > bestN) { bestN = cnt[d]; best = d; }
    }
    if (!best) best = fcNameDomain(name);
    var ic = '';
    if (best) {
      for (i = 0; i < arr.length; i++) {
        var it = arr[i];
        if (!it || !it.og || fcItemDomain(it) !== best) continue;
        ic = fcSafeIconUrl(it.og.ic);
        if (ic) break;
      }
    }
    return { d: best || '', ic: ic || '' };
  }
  function promoBadge(name) {
    var words = String(name).trim().split(/\s+/), ini = '', i;
    for (i = 0; i < words.length && ini.length < 2; i++) { var w = words[i].replace(/[^A-Za-z0-9가-힣]/g, ''); if (w) ini += w.charAt(0); }
    if (!ini) ini = String(name).replace(/[^A-Za-z0-9가-힣]/g, '').slice(0, 2);
    ini = (ini || '?').toUpperCase();
    var h = 0, j;
    for (j = 0; j < name.length; j++) h = (h * 31 + name.charCodeAt(j)) >>> 0;
    var pal = ['#5b6cff', '#0ea5e9', '#10b981', '#f59e0b', '#ef4444', '#a855f7', '#ec4899', '#14b8a6'];
    var bg = pal[h % pal.length];
    var iniEsc = ini.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
    var svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect width="48" height="48" rx="12" fill="' + bg + '"/><text x="24" y="31" text-anchor="middle" font-family="system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif" font-size="19" font-weight="800" fill="#ffffff">' + iniEsc + '</text></svg>';
    return 'data:image/svg+xml,' + encodeURIComponent(svg);
  }
  function syncServiceSelect() {
    var sel = document.getElementById('service');
    if (!sel) return;
    var cur = sel.value, custom = sel.querySelector('option[value="__custom"]');
    [].slice.call(sel.querySelectorAll('option')).forEach(function (o) { if (KNOWN.indexOf(o.value) >= 0) sel.removeChild(o); });
    KNOWN.forEach(function (k) {
      var o = document.createElement('option');
      o.value = k; o.textContent = svcLabel(k);
      if (custom) sel.insertBefore(o, custom); else sel.appendChild(o);
    });
    if (cur === '__custom' || KNOWN.indexOf(cur) >= 0) sel.value = cur;
  }
  function refreshPromoted() {
    var items = state.items || [], i;
    SERVICES.length = 0;
    BASE_SERVICES.forEach(function (s) { SERVICES.push(s); });
    /* 이전에 이 함수가 붙인 자동 승격·기타 아이콘은 매번 새로 계산한다(기본 서비스 ICONS 는 건드리지 않음) */
    FC_KEYS.forEach(function (k) { delete ICONS[k]; delete ICON_BADGE[k]; delete ICON_DOMAIN[k]; });
    FC_KEYS = [];
    var parent = [];
    for (i = 0; i < items.length; i++) parent.push(i);
    function find(x) { while (parent[x] !== x) { parent[x] = parent[parent[x]]; x = parent[x]; } return x; }
    function union(a, b) { a = find(a); b = find(b); if (a !== b) parent[b] = a; }
    var byName = {}, byDom = {}, custom = {};
    for (i = 0; i < items.length; i++) {
      var it = items[i];
      if (!it || exactSvc(it.s) || familySvc(it.s)) continue;
      custom[i] = 1;
      var nk = promoNorm(it.s).toLowerCase();
      if (nk) { if (Object.prototype.hasOwnProperty.call(byName, nk)) union(byName[nk], i); else byName[nk] = i; }
      var dm = fcItemDomain(it);
      if (dm) { if (Object.prototype.hasOwnProperty.call(byDom, dm)) union(byDom[dm], i); else byDom[dm] = i; }
    }
    var comp = {};
    for (i = 0; i < items.length; i++) {
      if (!custom[i]) continue;
      var r = find(i);
      (comp[r] = comp[r] || []).push(items[i]);
    }
    var next = [], used = {};
    for (var key in comp) {
      var arr = comp[key];
      if (arr.length < 1) continue; /* v53: 1건만 있어도 즉시 정식 서비스 탭·등록 select 로 자동 승격 */
      var cnt = {}, best = '', bestN = 0;
      arr.forEach(function (x) {
        var nm = promoNorm(x.s);
        if (!nm) return;
        cnt[nm] = (cnt[nm] || 0) + 1;
        if (cnt[nm] > bestN) { bestN = cnt[nm]; best = nm; }
      });
      /* v53: 분류 불가(이름이 비었거나 글자·숫자 2자 미만)만 기타로 남긴다 */
      if (!best || best.replace(/[^A-Za-z0-9가-힣]/g, '').length < 2 || used[best.toLowerCase()]) continue;
      used[best.toLowerCase()] = 1;
      var al = [];
      arr.forEach(function (x) { var raw = String(x.s === null || x.s === undefined ? '' : x.s).trim(); if (raw && al.indexOf(raw) < 0) al.push(raw); });
      var gd = fcGroupDomain(arr, best);
      next.push({ k: best, a: al, l: {}, promoted: true, norm: best.toLowerCase(), n: arr.length, dom: gd.d, ic: gd.ic });
    }
    next.sort(function (a, b) { return (b.n - a.n) || (a.k < b.k ? -1 : (a.k > b.k ? 1 : 0)); });
    next.forEach(function (x) {
      var lab = {};
      ['ko', 'en', 'ja', 'zh', 'zh-TW', 'es', 'ar', 'hi', 'pt', 'fr'].forEach(function (lg) { lab[lg] = x.k; });
      x.l = lab;
      SERVICES.push(x);
    });
    function isBaseKey(k) { for (var b = 0; b < BASE_SERVICES.length; b++) { if (BASE_SERVICES[b].k === k) return true; } return false; }
    function setCustomIcon(k, dom, ic) {
      if (!k || isBaseKey(k) || FC_KEYS.indexOf(k) >= 0) return;
      var fb = promoBadge(k);
      var src = dom ? fcFaviconSrc(dom, ic) : '';
      ICON_BADGE[k] = fb;
      ICON_DOMAIN[k] = src ? dom : '';
      ICONS[k] = src || fb;
      FC_KEYS.push(k);
    }
    next.forEach(function (x) { setCustomIcon(x.k, x.dom, x.ic); });
    /* 승격되지 않은 1건짜리 기타 서비스도 URL·og.d·이름 보조 매핑으로 파비콘(없으면 이니셜 뱃지)을 붙인다 */
    var extra = {};
    for (i = 0; i < items.length; i++) {
      if (!custom[i]) continue;
      var ck = canonSvc(items[i].s);
      if (!ck || used[ck.toLowerCase()]) continue;
      (extra[ck] = extra[ck] || []).push(items[i]);
    }
    for (var ek in extra) {
      var eg = fcGroupDomain(extra[ek], ek);
      setCustomIcon(ek, eg.d, eg.ic);
    }
    PROMO_LIST = next;
    KNOWN = SERVICES.map(function (s) { return s.k; });
    var sig = next.map(function (x) { return x.k + ':' + x.n; }).join('|');
    if (sig !== PROMO_SIG) { PROMO_SIG = sig; syncServiceSelect(); }
  }
  function svcHay(v) {
    var k = canonSvc(v), out = (v === null || v === undefined ? '' : String(v)) + ' ' + k, i, lang;
    for (i = 0; i < SERVICES.length; i++) {
      if (SERVICES[i].k === k) {
        for (lang in SERVICES[i].l) out += ' ' + SERVICES[i].l[lang];
        if (SERVICES[i].a) out += ' ' + SERVICES[i].a.join(' ');
      }
    }
    return out.toLowerCase();
  }
  function isCustom(svc) { return KNOWN.indexOf(canonSvc(svc)) < 0; }

  /* HTML 에 미리 그려 둔 아이콘 슬롯 채우기 */
  var slotIcons = document.querySelectorAll('img[data-ico]');
  for (var si = 0; si < slotIcons.length; si++) {
    var slotUrl = ICONS[slotIcons[si].getAttribute('data-ico')];
    if (slotUrl) slotIcons[si].src = slotUrl;
  }

  /* --- tabs --- */
  var TAB_BTNS = [];
  var TABS_EXPANDED = false; /* 서비스 아이콘 그리드: 기본 2줄 접힘 */
  /* 6열 데스크톱 = 전체+상위 9+기타+더보기(12칸) · 4열 모바일 = 전체+상위 5+기타+더보기(8칸) */
  var TABS_TOP_DESKTOP = 9, TABS_TOP_MOBILE = 5;
  function tabsTopN() {
    try { return (window.matchMedia && window.matchMedia('(max-width: 768px)').matches) ? TABS_TOP_MOBILE : TABS_TOP_DESKTOP; } catch (e) { return TABS_TOP_DESKTOP; }
  }
  function syncTabsPressed() {
    TAB_BTNS.forEach(function (b) {
      b.setAttribute('aria-pressed', state.service === b.dataset.service ? 'true' : 'false');
    });
  }
  var TABS_SIG = '';
  var TABS_HIDDEN_N = 0;
  function syncTabsInPlace(list) {
    /* v53: 탭 구조가 그대로면 <img> 파비콘 노드를 재사용하고 active·카운트·문구만 갱신한다(탭 클릭마다 외부 파비콘이 깜빡이지 않게) */
    list.forEach(function (pair, idx) {
      var b = TAB_BTNS[idx];
      if (!b || b.dataset.service !== pair[0]) return;
      var on = state.service === pair[0];
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
      b.classList.toggle('active', on);
      var nm = b.querySelector('.tab-nm');
      if (nm) nm.textContent = pair[0] === '__custom' ? t('tabs.other') : pair[1];
      var n = countFor(pair[0]);
      var c = b.querySelector('.c');
      if (n) {
        if (!c) { c = el('span', 'c', String(n)); b.appendChild(c); }
        else if (c.textContent !== String(n)) c.textContent = String(n);
      } else if (c) { c.remove(); }
    });
    var bx = document.getElementById('tabs');
    var tb = bx ? bx.querySelector('.tab-more') : null;
    if (tb) {
      tb.setAttribute('aria-expanded', TABS_EXPANDED ? 'true' : 'false');
      var ti = tb.querySelector('.tab-ico'); if (ti) ti.textContent = TABS_EXPANDED ? '\u2212' : '\uFF0B';
      var tn = tb.querySelector('.tab-nm'); if (tn) tn.textContent = TABS_EXPANDED ? t('tabs.less') : fmt(t('tabs.more'), TABS_HIDDEN_N);
    }
  }
  function buildTabs() {
    var box = document.getElementById('tabs');
    /* 서비스 탭은 등록된 코드가 많은 서비스 순(내림차순, 동률은 이름순). 전체는 맨 앞·기타는 맨 뒤 */
    var svcTabs = SERVICES.map(function (s, i) { return [s.k, s.l[state.lang] || s.k, i]; });
    svcTabs.sort(function (a, b) {
      var d = countFor(b[0]) - countFor(a[0]);
      if (d) return d;
      var ak = String(a[0]).toLowerCase(), bk = String(b[0]).toLowerCase();
      return ak < bk ? -1 : (ak > bk ? 1 : (a[2] - b[2]));
    });
    var topN = tabsTopN();
    var hiddenN = Math.max(0, svcTabs.length - topN);
    var open = TABS_EXPANDED || hiddenN === 0;
    var svcShown = svcTabs;
    if (!open) {
      /* v54: 승격된 신생 서비스(1건)를 앞줄에 강제로 끼워 넣지 않고, 전체 다음부터 무조건 코드 많은 순 → 같으면 이름(기존) 순으로 상위 N만 노출 */
      svcShown = svcTabs.slice(0, topN);
      /* 접힌 상태에서 고른 서비스가 상위 밖이면 그 서비스를 보이게 끼워 넣는다(선택 탭이 숨지 않게) */
      var selEntry = null;
      for (var si2 = 0; si2 < svcTabs.length; si2++) if (svcTabs[si2][0] === state.service) { selEntry = svcTabs[si2]; break; }
      if (selEntry && svcShown.indexOf(selEntry) < 0) {
        svcShown = svcShown.slice(0, Math.max(0, topN - 1)).concat([selEntry]);
        svcShown = svcTabs.filter(function (x) { return svcShown.indexOf(x) >= 0; });
      }
    }
    var list = [['all', t('tabs.all')]].concat(svcShown).concat([['__custom', t('tabs.custom')]]);
    TABS_HIDDEN_N = hiddenN;
    /* v53: 탭 구성(순서·라벨·아이콘·더보기 상태)이 그대로면 DOM 을 다시 만들지 않고 재사용한다 */
    var sig = list.map(function (p) { return p[0] + '\u0001' + p[1] + '\u0002' + (ICONS[p[0]] || ''); }).join('\u0003') +
      '|' + hiddenN + '|' + (TABS_EXPANDED ? 1 : 0);
    if (sig === TABS_SIG && TAB_BTNS.length === list.length && box.children.length) {
      syncTabsInPlace(list);
      return;
    }
    TABS_SIG = sig;
    box.replaceChildren();
    TAB_BTNS = [];
    list.forEach(function (pair) {
      var b = el('button', 'tab');
      b.type = 'button';
      b.setAttribute('aria-pressed', state.service === pair[0] ? 'true' : 'false');
      b.dataset.service = pair[0];
      if (ICONS[pair[0]]) b.appendChild(iconImg(pair[0], 26));
      else b.appendChild(el('span', 'tab-ico', pair[0] === 'all' ? '\u25A6' : '\uFF0B'));
      var label = el('span', 'tab-nm', pair[1]);
      if (pair[0] === '__custom') {
        label.textContent = t('tabs.other');
      }
      b.appendChild(label);
      var n = countFor(pair[0]);
      if (n) { var c = el('span', 'c', String(n)); b.appendChild(c); }
      b.addEventListener('click', function () {
        state.service = pair[0];
        shownLimit = PAGE;
        buildTabs();
        render();
      });
      TAB_BTNS.push(b);
      box.appendChild(b);
    });
    /* 더보기 (+N) / 접기 토글 타일 */
    if (hiddenN > 0) {
      var tb = el('button', 'tab tab-more');
      tb.type = 'button';
      tb.setAttribute('aria-expanded', TABS_EXPANDED ? 'true' : 'false');
      tb.appendChild(el('span', 'tab-ico', TABS_EXPANDED ? '\u2212' : '\uFF0B'));
      tb.appendChild(el('span', 'tab-nm', TABS_EXPANDED ? t('tabs.less') : fmt(t('tabs.more'), hiddenN)));
      tb.addEventListener('click', function () {
        TABS_EXPANDED = !TABS_EXPANDED;
        buildTabs();
      });
      box.appendChild(tb);
    }
  }
  function countFor(svc) {
    if (svc === 'all') return state.items.length;
    if (svc === '__custom') return state.items.filter(function (it) { return isCustom(it.s); }).length;
    return state.items.filter(function (it) { return canonSvc(it.s) === svc; }).length;
  }

  /* --- 왼쪽 AI 순위: 서비스 전부를 등록된 초대코드 수 내림차순으로 --- */
  var RV_MEDAL = ['\uD83E\uDD47', '\uD83E\uDD48', '\uD83E\uDD49']; /* 금·은·동 */
  var RV_TOP = 3; /* 왼쪽 AI 순위는 상위 3개(🥇🥈🥉)만 표시 */
  function svcKeyOf(it) { return isCustom(it.s) ? '__custom' : canonSvc(it.s); }
  function serviceRows() {
    var rows = [], byKey = {};
    SERVICES.forEach(function (s, i) {
      byKey[s.k] = { key: s.k, name: svcLabel(s.k), n: 0, ord: i };
      rows.push(byKey[s.k]);
    });
    state.items.forEach(function (it) {
      var k = svcKeyOf(it);
      var r = byKey[k];
      if (!r) {
        r = byKey[k] = { key: k, name: k === '__custom' ? t('tabs.other') : svcLabel(k), n: 0, ord: SERVICES.length };
        rows.push(r);
      }
      r.n++;
    });
    /* 등록된 코드가 많은 순(내림차순). 동률이면 서비스 기본 순서(상단 서비스 탭과 같은 기준) */
    rows.sort(function (a, b) {
      if (b.n !== a.n) return b.n - a.n;
      if (a.ord !== b.ord) return a.ord - b.ord;
      return a.name < b.name ? -1 : (a.name > b.name ? 1 : 0);
    });
    return rows;
  }
  function buildServiceList() {
    var list = document.getElementById('rvpRank');
    if (!list) return [];
    list.replaceChildren();
    if (state.loading) { list.appendChild(el('li', 'rvp-loading', t('rvp.loading'))); return []; }
    var rows = serviceRows().slice(0, RV_TOP); /* 코드 많은 순 상위 3개만 */
    if (!rows.length) return [];
    rows.forEach(function (r, i) {
      var active = state.service === r.key;
      var top = i < 3 && r.n > 0;
      var li = el('li', 'rvp-row' + (top ? ' top' : '') + (active ? ' active' : ''));
      li.dataset.svc = r.key;
      li.setAttribute('role', 'button');
      li.setAttribute('tabindex', '0');
      li.setAttribute('aria-pressed', active ? 'true' : 'false');
      li.setAttribute('aria-label', r.name + ' · ' + fmt(t('rvp.codes'), r.n));
      li.title = r.name;
      if (top) li.appendChild(el('span', 'rvp-no medal', RV_MEDAL[i]));
      else li.appendChild(el('span', 'rvp-no', String(i + 1)));
      var main = el('div', 'rvp-main');
      var line = el('div', 'rvp-line');
      if (r.key !== '__custom' && ICONS[r.key]) line.appendChild(iconImg(r.key, 24));
      line.appendChild(el('span', 'rvp-nm', r.name));
      line.appendChild(el('span', 'rvp-cnt', fmt(t('rvp.codes'), r.n)));
      main.appendChild(line);
      li.appendChild(main);
      li.addEventListener('click', function () { pickService(r.key); });
      li.addEventListener('keydown', function (ev) {
        if (ev.key === 'Enter' || ev.key === ' ' || ev.key === 'Spacebar') { ev.preventDefault(); pickService(r.key); }
      });
      list.appendChild(li);
    });
    var legend = document.getElementById('rvpLegend');
    if (legend) legend.textContent = fmt(t('rvp.legend'), rows.length);
    return rows;
  }
  /* 왼쪽 순위에서 서비스를 고르면 가운데 보드가 그 서비스로 걸러진다 */
  function pickService(key) {
    state.service = key;
    shownLimit = PAGE;
    syncTabsPressed();
    render();
  }

  /* --- 왼쪽 AI 에이전트 방문 현황 (/api/ai-stats): 방문 많은 순으로 자동 정렬 --- */
  var AISTATS = null;
  /* v55: 기본 접힘 — 상위 7행 + '그외' 만 보이고, '전체 보기 (+N) / 접기' 버튼으로 사용자가 펼치고 접는다 */
  var AIV_EXPANDED = false;
  var AIV_TOP_N = 7;
  /* 제공자별 브랜드 SVG 아이콘(24px 타일) — 작은 점 대신 또렷한 브랜드 마크 */
  var AIV_SVG = {
    "openai": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#000000\" stroke=\"#ffffff\" stroke-opacity=\".45\" stroke-width=\"1\"/><path transform=\"translate(1.92 1.92) scale(0.84)\" fill=\"#ffffff\" d=\"M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z\"/></svg>",
    "anthropic": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#d97757\"/><path transform=\"translate(4.08 4.08) scale(0.66)\" fill=\"#1a120d\" d=\"M17.3041 3.541h-3.6718l6.696 16.918H24Zm-10.6082 0L0 20.459h3.7442l1.3693-3.5527h7.0052l1.3693 3.5528h3.7442L10.5363 3.5409Zm-.3712 10.2232 2.2914-5.9456 2.2914 5.9456Z\"/></svg>",
    "google": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#ffffff\"/><g transform=\"translate(3.6 3.6) scale(0.7)\"><path fill=\"#4285F4\" d=\"M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z\"/><path fill=\"#34A853\" d=\"M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z\"/><path fill=\"#FBBC05\" d=\"M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z\"/><path fill=\"#EA4335\" d=\"M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z\"/></g></svg>",
    "apple": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#f2f2f7\"/><path transform=\"translate(4.56 4.56) scale(0.62)\" fill=\"#1d1d1f\" d=\"M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701\"/></svg>",
    "meta": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#0866ff\"/><path transform=\"translate(4.08 4.08) scale(0.66)\" fill=\"#ffffff\" d=\"M6.915 4.03c-1.968 0-3.683 1.28-4.871 3.113C.704 9.208 0 11.883 0 14.449c0 .706.07 1.369.21 1.973a6.624 6.624 0 0 0 .265.86 5.297 5.297 0 0 0 .371.761c.696 1.159 1.818 1.927 3.593 1.927 1.497 0 2.633-.671 3.965-2.444.76-1.012 1.144-1.626 2.663-4.32l.756-1.339.186-.325c.061.1.121.196.183.3l2.152 3.595c.724 1.21 1.665 2.556 2.47 3.314 1.046.987 1.992 1.22 3.06 1.22 1.075 0 1.876-.355 2.455-.843a3.743 3.743 0 0 0 .81-.973c.542-.939.861-2.127.861-3.745 0-2.72-.681-5.357-2.084-7.45-1.282-1.912-2.957-2.93-4.716-2.93-1.047 0-2.088.467-3.053 1.308-.652.57-1.257 1.29-1.82 2.05-.69-.875-1.335-1.547-1.958-2.056-1.182-.966-2.315-1.303-3.454-1.303zm10.16 2.053c1.147 0 2.188.758 2.992 1.999 1.132 1.748 1.647 4.195 1.647 6.4 0 1.548-.368 2.9-1.839 2.9-.58 0-1.027-.23-1.664-1.004-.496-.601-1.343-1.878-2.832-4.358l-.617-1.028a44.908 44.908 0 0 0-1.255-1.98c.07-.109.141-.224.211-.327 1.12-1.667 2.118-2.602 3.358-2.602zm-10.201.553c1.265 0 2.058.791 2.675 1.446.307.327.737.871 1.234 1.579l-1.02 1.566c-.757 1.163-1.882 3.017-2.837 4.338-1.191 1.649-1.81 1.817-2.486 1.817-.524 0-1.038-.237-1.383-.794-.263-.426-.464-1.13-.464-2.046 0-2.221.63-4.535 1.66-6.088.454-.687.964-1.226 1.533-1.533a2.264 2.264 0 0 1 1.088-.285z\"/></svg>",
    "perplexity": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#20808d\"/><path transform=\"translate(4.56 4.56) scale(0.62)\" fill=\"#ffffff\" d=\"M22.3977 7.0896h-2.3106V.0676l-7.5094 6.3542V.1577h-1.1554v6.1966L4.4904 0v7.0896H1.6023v10.3976h2.8882V24l6.932-6.3591v6.2005h1.1554v-6.0469l6.9318 6.1807v-6.4879h2.8882V7.0896zm-3.4657-4.531v4.531h-5.355l5.355-4.531zm-13.2862.0676 4.8691 4.4634H5.6458V2.6262zM2.7576 16.332V8.245h7.8476l-6.1149 6.1147v1.9723H2.7576zm2.8882 5.0404v-3.8852h.0001v-2.6488l5.7763-5.7764v7.0111l-5.7764 5.2993zm12.7086.0248-5.7766-5.1509V9.0618l5.7766 5.7766v6.5588zm2.8882-5.0652h-1.733v-1.9723L13.3948 8.245h7.8478v8.087z\"/></svg>",
    "xai": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#e5e7eb\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#111827\">x</text></svg>",
    "deepseek": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#4d6bfe\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">D</text></svg>",
    "bytedance": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#3259ff\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">B</text></svg>",
    "microsoft": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#0078d4\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">M</text></svg>",
    "amazon": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#ff9900\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#111111\">A</text></svg>",
    "mistral": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#fa520f\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">M</text></svg>",
    "cohere": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#39594d\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">C</text></svg>",
    "duckduckgo": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#de5833\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">D</text></svg>",
    "you": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#5a32ff\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">Y</text></svg>",
    "baidu": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#2932e1\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">B</text></svg>",
    "commoncrawl": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#0f8b8d\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">C</text></svg>",
    "alibaba": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#ff6a00\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">Q</text></svg>",
    "naver": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#03c75a\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">N</text></svg>",
    "kakao": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#fee500\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#3c1e1e\">K</text></svg>",
    "huawei": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#c7000b\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">H</text></svg>",
    "yandex": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#fc3f1d\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">Y</text></svg>",
    "sogou": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#ff8a00\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">S</text></svg>",
    "tavily": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#0ea5e9\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">T</text></svg>",
    "exa": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#334155\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">E</text></svg>",
    "firecrawl": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#f97316\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">F</text></svg>",
    "jina": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#ec4899\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">J</text></svg>",
    "huggingface": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#ffd21f\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#111111\">H</text></svg>",
    "zhipu": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#2563eb\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">Z</text></svg>",
    "moonshot": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#7c3aed\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">K</text></svg>",
    "minimax": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#e11d48\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">M</text></svg>",
    "line": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#06c755\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">L</text></svg>",
    "yahoo": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#6001d2\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">Y</text></svg>",
    "allenai": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#f05023\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">A</text></svg>",
    "diffbot": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#4f46e5\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">D</text></svg>",
    "archive": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#475569\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">I</text></svg>",
    "elevenlabs": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#000000\" stroke=\"#ffffff\" stroke-opacity=\".45\" stroke-width=\"1\"/><path transform=\"translate(4.08 4.08) scale(0.66)\" fill=\"#ffffff\" d=\"M4.6035 0v24h4.9317V0zm9.8613 0v24h4.9317V0z\"/></svg>",
    "keenable": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#0d9488\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">K</text></svg>",
    "reflection": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"11\" fill=\"#9333ea\"/><text x=\"12\" y=\"16.3\" text-anchor=\"middle\" font-family=\"system-ui,-apple-system,Segoe UI,Roboto,Arial,sans-serif\" font-size=\"11.5\" font-weight=\"800\" fill=\"#ffffff\">R</text></svg>",
    "other": "<svg viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\" aria-hidden=\"true\"><rect width=\"24\" height=\"24\" rx=\"6\" fill=\"#2b3247\"/><g fill=\"#c7cde3\"><circle cx=\"7\" cy=\"12\" r=\"1.7\"/><circle cx=\"12\" cy=\"12\" r=\"1.7\"/><circle cx=\"17\" cy=\"12\" r=\"1.7\"/></g></svg>"
  };
  function aivIcon(key) {
    var sp = el('span', 'aiv-ico');
    sp.setAttribute('aria-hidden', 'true');
    sp.innerHTML = AIV_SVG[key] || AIV_SVG.other;
    return sp;
  }
  function renderAiVisits() {
    var list = document.getElementById('aivList');
    if (!list) return;
    var totalEl = document.getElementById('aivTotal');
    var scriptEl = document.getElementById('aivScript');
    var scriptGrowEl = document.getElementById('aivScriptGrow');
    var crawlerEl = document.getElementById('aivCrawler');
    var crawlerGrowEl = document.getElementById('aivCrawlerGrow');
    var humanEl = document.getElementById('aivHuman');
    var humanGrowEl = document.getElementById('aivHumanGrow');
    var mixRow = document.getElementById('aivMixRow');
    var mixEl = document.getElementById('aivMix');
    var codesEl = document.getElementById('aivCodes');
    var pvEl = document.getElementById('aivPv');
    var todayPvEl = document.getElementById('aivTodayPv');
    var pv7El = document.getElementById('aivPv7');
    var ai7El = document.getElementById('aivAi7');
    var growEl = document.getElementById('aivGrow');
    var pctEl = document.getElementById('aivPct');
    var toggleEl = document.getElementById('aivToggle');
    /* 오늘 AI 배지: 자정(KST)마다 0부터 다시 세는 todayAi 를 실시간 표시 */
    var todayAi = (AISTATS && typeof AISTATS.todayAi === 'number' && isFinite(AISTATS.todayAi)) ? AISTATS.todayAi : 0;
    if (growEl) growEl.textContent = fmt(t('aiv.today'), todayAi.toLocaleString('en-US'));
    if (scriptGrowEl) scriptGrowEl.textContent = fmt(t('aiv.scriptToday'), '0');
    if (crawlerGrowEl) crawlerGrowEl.textContent = fmt(t('aiv.crawlerToday'), '0');
    if (humanGrowEl) humanGrowEl.textContent = fmt(t('aiv.humanToday'), '0');
    if (!AISTATS || !AISTATS.providers || !AISTATS.providers.length) {
      list.replaceChildren();
      list.appendChild(el('li', 'aiv-loading', t('aiv.loading')));
      if (toggleEl) { toggleEl.hidden = true; toggleEl.setAttribute('aria-expanded', 'false'); }
      if (totalEl) totalEl.textContent = '–';
      if (scriptEl) scriptEl.textContent = '–';
      if (crawlerEl) crawlerEl.textContent = '–';
      if (humanEl) humanEl.textContent = '–';
      if (mixRow) mixRow.hidden = true;
      if (mixEl) mixEl.textContent = '';
      if (codesEl) codesEl.textContent = '–';
      if (pvEl) pvEl.textContent = '–';
      if (todayPvEl) todayPvEl.textContent = '–';
      if (pv7El) pv7El.textContent = '–';
      if (ai7El) ai7El.textContent = '–';
      if (pctEl) { pctEl.textContent = '↗ +0%'; pctEl.classList.remove('down'); pctEl.classList.remove('flat'); }
      return;
    }
    /* 방문 수가 1 이상인 봇만 표시한다(0건인 신규 봇은 숨김 — 실제 방문이 잡히면 자동으로 나타난다).
       방문 수 내림차순(동률은 키 순), '그외'(other)는 항상 맨 마지막에 둔다.
       v55: 기본 접힘(AIV_EXPANDED=false) — 상위 7행 + '그외' 노출, 남은 봇(hiddenN)이 있을 때만 '전체 보기/접기' 버튼 */
    var rows = AISTATS.providers.filter(function (p) { return (Number(p.n) || 0) > 0; }).sort(function (a, b) {
      var ao = a.key === 'other', bo = b.key === 'other';
      if (ao !== bo) return ao ? 1 : -1;
      return (Number(b.n) || 0) - (Number(a.n) || 0) || (a.key < b.key ? -1 : (a.key > b.key ? 1 : 0));
    });
    var bots = rows.filter(function (p) { return p.key !== 'other'; });
    var other = null;
    for (var oi = 0; oi < rows.length; oi++) if (rows[oi].key === 'other') { other = rows[oi]; break; }
    /* 그외(otherTop): '그외' 안에 든 알 수 없는 UA 토큰 상위 — v56: 펼쳤을 때만 노출(접힘 숨김 · 펼침에서 비면 '없음', 들어오면 바로 목록) */
    var otherTop = (AISTATS.otherTop && AISTATS.otherTop.length) ? AISTATS.otherTop.filter(function (x) { return x && (Number(x.n) || 0) > 0; }) : [];
    var hiddenN = Math.max(0, bots.length - AIV_TOP_N);
    var hasMore = hiddenN > 0;
    var expanded = AIV_EXPANDED && hasMore;
    var shown = expanded ? bots : bots.slice(0, AIV_TOP_N);
    list.replaceChildren();
    function addRow(p, i) {
      var li = el('li', 'aiv-row');
      li.dataset.prov = p.key;
      li.appendChild(el('span', 'aiv-no', String(i)));
      li.appendChild(aivIcon(p.key));
      li.appendChild(el('span', 'aiv-nm', p.key === 'other' ? t('aiv.other') : (p.name || p.key)));
      /* 제공자별 오늘 방문(자정 KST 마다 0부터)은 작은 초록 배지 +today, 오른쪽 끝에 총 누적 n */
      li.appendChild(el('span', 'aiv-today', '+' + (Number(p.today) || 0).toLocaleString('en-US')));
      li.appendChild(el('span', 'aiv-cnt', (Number(p.n) || 0).toLocaleString('en-US')));
      list.appendChild(li);
    }
    var no = 0;
    shown.forEach(function (p) { no++; addRow(p, no); });
    if (other) { no++; addRow(other, no); }
    /* v56: '그외 내역'(aiv-otop)은 펼침(expanded === true)일 때만 노출 — 접힘 상태에서는 숨긴다. 펼쳤을 때 비어 있으면 '없음' */
    if (expanded) {
      var ot = el('li', 'aiv-otop');
      ot.appendChild(el('span', 'aiv-otop-l', t('aiv.otherTop')));
      if (otherTop.length) {
        otherTop.forEach(function (x) {
          var c = el('span', 'aiv-otop-i');
          c.appendChild(document.createTextNode(String(x.k || '') + ' '));
          c.appendChild(el('b', '', (Number(x.n) || 0).toLocaleString('en-US')));
          ot.appendChild(c);
        });
      } else {
        ot.appendChild(el('span', 'aiv-otop-none', t('aiv.none')));
      }
      list.appendChild(ot);
    }
    /* 접힘: 상위 7행 + 그외. 접어도 숨겨진 봇(hiddenN)이 있을 때만 '전체 보기 (+N)/접기' 버튼 노출 */
    if (toggleEl) {
      toggleEl.hidden = !hasMore;
      toggleEl.setAttribute('aria-expanded', expanded ? 'true' : 'false');
      toggleEl.textContent = expanded ? t('aiv.less') : (hiddenN > 0 ? fmt(t('aiv.moreN'), hiddenN) : t('aiv.more'));
      toggleEl.onclick = function () { AIV_EXPANDED = !AIV_EXPANDED; renderAiVisits(); };
    }
    var tot = 0;
    rows.forEach(function (p) { tot += Number(p.n) || 0; });
    if (totalEl) totalEl.textContent = tot.toLocaleString('en-US');
    if (pvEl) pvEl.textContent = (typeof AISTATS.pageViews === 'number' && isFinite(AISTATS.pageViews)) ? AISTATS.pageViews.toLocaleString('en-US') : '–';
    if (todayPvEl) todayPvEl.textContent = (typeof AISTATS.todayPv === 'number' && isFinite(AISTATS.todayPv)) ? AISTATS.todayPv.toLocaleString('en-US') : '–';
    /* 일반(비AI) 방문 = 총 방문 - AI 방문 (오늘·누적). 서버가 계산해 주면 그 값을, 없으면 화면에서 계산 */
    var pvN = (typeof AISTATS.pageViews === 'number' && isFinite(AISTATS.pageViews)) ? AISTATS.pageViews : null;
    var tpvN = (typeof AISTATS.todayPv === 'number' && isFinite(AISTATS.todayPv)) ? AISTATS.todayPv : null;
    /* 스크립트·크롤러(비AI 자동 호출) = 총 AI 방문·일반 방문과 별도 갈래 — 총 방문 = AI + 스크립트 + 크롤러 + 일반 */
    var scriptN = (typeof AISTATS.scriptTotal === 'number' && isFinite(AISTATS.scriptTotal)) ? AISTATS.scriptTotal : 0;
    var todayScriptN = (typeof AISTATS.todayScript === 'number' && isFinite(AISTATS.todayScript)) ? AISTATS.todayScript : 0;
    var crawlerN = (typeof AISTATS.crawlerTotal === 'number' && isFinite(AISTATS.crawlerTotal)) ? AISTATS.crawlerTotal : 0;
    var todayCrawlerN = (typeof AISTATS.todayCrawler === 'number' && isFinite(AISTATS.todayCrawler)) ? AISTATS.todayCrawler : 0;
    if (scriptEl) scriptEl.textContent = scriptN.toLocaleString('en-US');
    if (scriptGrowEl) scriptGrowEl.textContent = fmt(t('aiv.scriptToday'), todayScriptN.toLocaleString('en-US'));
    if (crawlerEl) crawlerEl.textContent = crawlerN.toLocaleString('en-US');
    if (crawlerGrowEl) crawlerGrowEl.textContent = fmt(t('aiv.crawlerToday'), todayCrawlerN.toLocaleString('en-US'));
    var humanN = (typeof AISTATS.humanTotal === 'number' && isFinite(AISTATS.humanTotal)) ? AISTATS.humanTotal : (pvN === null ? null : Math.max(0, pvN - tot - scriptN - crawlerN));
    var todayHumanN = (typeof AISTATS.todayHuman === 'number' && isFinite(AISTATS.todayHuman)) ? AISTATS.todayHuman : (tpvN === null ? null : Math.max(0, tpvN - todayAi - todayScriptN - todayCrawlerN));
    if (humanEl) humanEl.textContent = humanN === null ? '–' : humanN.toLocaleString('en-US');
    if (humanGrowEl) humanGrowEl.textContent = fmt(t('aiv.humanToday'), (todayHumanN === null ? 0 : todayHumanN).toLocaleString('en-US'));
    /* 일반 방문 모바일/PC 비중(v51): humanMobile·humanDesktop 이 쌓이기 시작하면 표시, 0/0 이면 숨김 */
    var mixMob = (typeof AISTATS.humanMobile === 'number' && isFinite(AISTATS.humanMobile)) ? AISTATS.humanMobile : 0;
    var mixPc = (typeof AISTATS.humanDesktop === 'number' && isFinite(AISTATS.humanDesktop)) ? AISTATS.humanDesktop : 0;
    var mixSum = mixMob + mixPc;
    if (mixRow && mixEl) {
      if (mixSum > 0) {
        var mixMobPct = Math.round(mixMob * 100 / mixSum);
        var mixPcPct = 100 - mixMobPct;
        mixEl.textContent = t('aiv.mix').replace('{m}', String(mixMobPct)).replace('{p}', String(mixPcPct));
        mixRow.hidden = false;
      } else {
        mixEl.textContent = '';
        mixRow.hidden = true;
      }
    }
    /* 최근 7일 합계(오늘 포함 rolling 7일 · KST 자정마다 자동 갱신) */
    if (pv7El) pv7El.textContent = (typeof AISTATS.pv7d === 'number' && isFinite(AISTATS.pv7d)) ? AISTATS.pv7d.toLocaleString('en-US') : '–';
    if (ai7El) ai7El.textContent = (typeof AISTATS.ai7d === 'number' && isFinite(AISTATS.ai7d)) ? AISTATS.ai7d.toLocaleString('en-US') : '–';
    /* 7일 AI 증가율 배지: (최근 7일 − 직전 7일) / 직전 7일 × 100 — ai7d 가 오를 때마다 함께 올라간다 */
    if (pctEl) {
      var gpct = (typeof AISTATS.ai7dGrowthPct === 'number' && isFinite(AISTATS.ai7dGrowthPct)) ? Math.round(AISTATS.ai7dGrowthPct) : null;
      if (gpct === null) {
        pctEl.textContent = '–';
        pctEl.classList.remove('down'); pctEl.classList.remove('flat');
      } else {
        pctEl.textContent = (gpct > 0 ? '↗ +' : (gpct < 0 ? '↘ -' : '→ ')) + Math.abs(gpct).toLocaleString('en-US') + '%';
        if (gpct < 0) pctEl.classList.add('down'); else pctEl.classList.remove('down');
        if (gpct === 0) pctEl.classList.add('flat'); else pctEl.classList.remove('flat');
      }
    }
    if (codesEl) {
      var cnt = (typeof state.total === 'number' && isFinite(state.total)) ? state.total : state.items.length;
      codesEl.textContent = cnt.toLocaleString('en-US');
    }
  }
  function loadAiStats() {
    fetch('/api/ai-stats', { headers: { 'accept': 'application/json' } })
      .then(function (r) { return r.json(); })
      .then(function (d) { if (d && d.ok && Array.isArray(d.providers) && d.providers.length) { AISTATS = d; renderAiVisits(); } })
      .catch(function () {});
  }

  /* ── v55: 삭제 토큰(localStorage)·삭제 API 헬퍼 ──────────────────────────
     등록 성공 응답의 delTok 을 코드 id 별로 localStorage(dominion_del_v1)에 저장해 두고,
     같은 브라우저에서는 비밀번호 없이 확인 후 바로 DELETE, 다른 브라우저에서는 삭제 비밀번호로 삭제한다. */
  var DEL_STORE = 'dominion_del_v1';
  function delTokMap() { try { var m = JSON.parse(localStorage.getItem(DEL_STORE) || '{}'); return (m && typeof m === 'object') ? m : {}; } catch (e) { return {}; } }
  function delTokGet(id) { var m = delTokMap(); return (typeof m[id] === 'string' && m[id]) ? m[id] : ''; }
  function delTokSet(id, tok) { try { var m = delTokMap(); m[id] = tok; localStorage.setItem(DEL_STORE, JSON.stringify(m)); } catch (e) {} }
  function delTokDel(id) { try { var m = delTokMap(); delete m[id]; localStorage.setItem(DEL_STORE, JSON.stringify(m)); } catch (e) {} }
  function repLeftMs(it) {
    var xt = Number(it && it.xt) || 0;
    var exp = (it && Number(it.expAt)) || (xt ? xt + 86400000 : 0);
    if (!exp) return null;
    return Math.max(0, exp - Date.now());
  }
  function repLeftH(ms) { return Math.max(1, Math.ceil((Number(ms) || 0) / 3600000)); }
  function delApi(it, payload) {
    return fetch(API + '/' + encodeURIComponent(it.id), {
      method: 'DELETE',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(payload || {})
    }).then(function (r) { return r.json().catch(function () { return null; }).then(function (d) { return { st: r.status, d: d || {} }; }); });
  }
  function removeItemLocal(it) {
    state.items = state.items.filter(function (x) { return x.id !== it.id; });
    delTokDel(it.id);
    try { refreshPromoted(); } catch (e) {}
    try { render(); } catch (e) {}
  }
  function delButton(it, art) {
    var b = el('button', 'act del', t('card.del'));
    b.type = 'button';
    var armed = false, armT = null, boxOpen = false;
    function disarm() { armed = false; if (armT) { clearTimeout(armT); armT = null; } b.textContent = t('card.del'); b.classList.remove('armed'); }
    function closeBox() { var x = art.querySelector('.del-box'); if (x && x.parentNode) x.parentNode.removeChild(x); boxOpen = false; }
    function doDelete(payload, btn) {
      if (btn) btn.disabled = true;
      delApi(it, payload).then(function (res) {
        if (btn) btn.disabled = false;
        if (res.d && res.d.ok) { closeBox(); removeItemLocal(it); toast(t('toast.delok')); return; }
        var e = res.d && res.d.error;
        if (e === 'delpw') { toast(t('toast.delerr')); return; }
        toast(e === 'rate' ? t('err.rate') : t('err.generic'));
      }).catch(function () { if (btn) btn.disabled = false; toast(t('err.generic')); });
    }
    function openBox() {
      closeBox();
      var box = el('div', 'del-box');
      var inp = document.createElement('input');
      inp.type = 'password'; inp.className = 'del-in'; inp.maxLength = 64; inp.autocomplete = 'off';
      inp.setAttribute('placeholder', t('card.delph')); inp.setAttribute('aria-label', t('card.delph'));
      var go = el('button', 'act del-go', t('card.del'));
      go.type = 'button';
      function submitPw() {
        var pw = String(inp.value || '').trim();
        if (!pw) { toast(t('toast.delneed')); try { inp.focus(); } catch (e) {} return; }
        doDelete({ password: pw }, go);
      }
      go.addEventListener('click', submitPw);
      inp.addEventListener('keydown', function (ev) { if (ev.key === 'Enter') { ev.preventDefault(); submitPw(); } });
      box.appendChild(inp); box.appendChild(go);
      art.appendChild(box);
      boxOpen = true;
      setTimeout(function () { try { inp.focus(); } catch (e) {} }, 20);
    }
    b.addEventListener('click', function () {
      var tok = delTokGet(it.id);
      if (tok) {
        if (!armed) { armed = true; b.textContent = t('card.delconfirm'); b.classList.add('armed'); armT = setTimeout(disarm, 3200); return; }
        disarm();
        doDelete({ token: tok }, b);
        return;
      }
      if (boxOpen) { closeBox(); disarm(); return; }
      openBox();
    });
    return b;
  }

  /* --- item card --- */
  /* 만료 표시: 신고가 3회 이상(x/g 어느 쪽이든)일 때만 흐리게(1회 신고로 내려가지 않게) */
  /* 확인된 대표 코드(FEAT_CODE, HZIVTM)는 신고가 쌓여도 절대 흐리게 처리하지 않는다 */
  function isDead(it) { if (it.c === FEAT_CODE) return false; return (Number(it.x) || 0) >= 3 || (Number(it.g) || 0) >= 3; }
  function card(it) {
    var isVer = it.c === FEAT_CODE; /* 확인된 대표 코드: 맨 위 고정 카드 */
    var link = isLink(it.c); /* URL 초대코드: 왼쪽 정보 + 오른쪽 클릭형 OG 미리보기 2컬럼 */
    var hasOg = hasOgCard(it); /* URL 카드 + 공식 가입 URL 이 있는 코드 카드(v51: Meta Muse HZIVTM 포함)도 2컬럼 */
    var art = el('article', 'inv' + (isDead(it) ? ' dead' : '') + (isVer ? ' verified' : '') + (hasOg ? ' has-og' : ''));
    var wrap = hasOg ? el('div', 'inv-main') : art;
    var top = el('div', 'inv-top');
    var svcKey = canonSvc(it.s);
    var svcBadge = el('span', 'svc' + (isCustom(it.s) ? ' custom' : ''));
    if (ICONS[svcKey]) svcBadge.appendChild(iconImg(svcKey, 13));
    svcBadge.appendChild(el('span', 'svc-nm', svcLabel(it.s)));
    top.appendChild(svcBadge);
    if (isVer) top.appendChild(el('span', 'chip2 ver', t('verified')));
    /* 만료 신고 1회 이상이면 빨간 딱지로 즉시 표시(흐림·정렬·삭제 기준은 3회 그대로) */
    /* 단 상단에서 확인한 코드(FEAT_CODE, HZIVTM)는 장난·오클릭 신고로 빨간 딱지가 붙지 않게 보호한다 */
    var repN = it.c === FEAT_CODE ? 0 : Math.max(Number(it.x) || 0, Number(it.g) || 0);
    if (repN >= 1) {
      var repLeft = repLeftMs(it);
      top.appendChild(el('span', 'chip2 repx', repLeft !== null ? fmt(t('card.repexp'), repLeftH(repLeft)) : fmt(t('card.repx'), repN)));
    }
    if (isDead(it)) top.appendChild(el('span', 'chip2 gone', t('card.dead')));
    else if (typeof it.r === 'number') top.appendChild(el('span', 'chip2' + (it.r > 0 ? '' : ' gone'), it.r > 0 ? fmt(t('card.left'), it.r) : t('card.gone')));
    else top.appendChild(el('span', 'chip2', t('card.unknown')));
    if (it.u) top.appendChild(el('span', 'chip2', fmt(t('card.usedn'), it.u)));
    top.appendChild(el('span', 'when', ago(it.t)));
    wrap.appendChild(top);

    var row = el('div', 'code-row');
    var code = el('span', 'code' + (link ? ' link' : ''), link ? it.c.replace(/^https?:\/\//, '') : it.c);
    code.title = it.c;
    row.appendChild(code);
    var cp = el('button', 'cp', t('card.copy'));
    cp.type = 'button';
    cp.addEventListener('click', function () {
      copy(it.c);
      cp.textContent = t('card.copied');
      cp.classList.add('ok');
      toast(t('toast.copied'));
      setTimeout(function () { cp.textContent = t('card.copy'); cp.classList.remove('ok'); }, 1600);
    });
    row.appendChild(cp);
    wrap.appendChild(row);

    /* v52: 혜택이 비어도 2줄 자리를 항상 차지해 카드 높이를 균일하게 유지 */
    var bEl = el('p', 'benefit' + (it.b ? '' : ' is-empty'), it.b || '');
    if (!it.b) bEl.setAttribute('aria-hidden', 'true');
    wrap.appendChild(bEl);

    var foot = el('div', 'inv-foot');
    foot.appendChild(el('span', 'nick', it.n || t('card.anon')));
    var bu = el('button', 'act used' + (it.mine ? ' done' : ''), t('card.used'));
    bu.type = 'button';
    bu.addEventListener('click', function () { bump(it, 'use', bu); });
    foot.appendChild(bu);
    var br = el('button', 'act', t('card.report'));
    br.type = 'button';
    br.addEventListener('click', function () { bump(it, 'report', br); });
    foot.appendChild(br);
    if (it.c !== FEAT_CODE) foot.appendChild(delButton(it, art));
    wrap.appendChild(foot);
    if (hasOg) {
      art.appendChild(wrap);
      art.appendChild(ogCard(it));
    }
    return art;
  }

  function bump(it, kind, btn) {
    btn.disabled = true;
    fetch(API + '/' + kind, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ id: it.id })
    }).then(function (r) {
      return r.json().then(function (d) { return d; }, function () { return null; });
    }).then(function (data) {
      btn.disabled = false;
      if (!data || !data.ok) { toast((data && data.error === 'rate') ? t('err.rate') : t('err.generic')); return; }
      /* 서버가 즉시 삭제(만료 신고 2회)했다고 알려 오면 목록에서도 바로 뺀다 */
      if (data.deleted) {
        var delId = data.id || it.id;
        state.items = state.items.filter(function (x) { return x.id !== delId; });
        refreshPromoted();
        toast(t('toast.repdel'));
        try { render(); } catch (e) { if (window.console) console.error(e); }
        return;
      }
      /* v55: 이미 만료 신고된 코드(같은 IP든 다른 IP든) → 중복 신고 없이 남은 시간 안내 */
      if (data.dup) {
        if (data.item) { ['u', 'r', 'x', 'g', 'xt', 'expAt'].forEach(function (k) { if (k in data.item) it[k] = data.item[k]; }); }
        if (data.already) toast(fmt(t('toast.repwait'), repLeftH(data.leftMs || 0)));
        else toast(t('toast.repdup'));
        try { render(); } catch (e) { if (window.console) console.error(e); }
        return;
      }
      if (data.item) {
        ['u', 'r', 'x', 'g', 'xt', 'expAt'].forEach(function (k) { if (k in data.item) it[k] = data.item[k]; });
      } else {
        it.u = (it.u || 0) + (kind === 'use' ? 1 : 0);
      }
      if (kind === 'use') { it.mine = true; toast(t('toast.used')); }
      else { toast(t('toast.reported')); }
      /* 성공 토스트가 render() 예외 때문에 '실패' 토스트로 덮이지 않게 분리 */
      try { render(); } catch (e) { if (window.console) console.error(e); }
    }).catch(function () { btn.disabled = false; toast(t('err.generic')); });
  }

  /* --- render --- */
  /* 탭을 고르면 그 서비스의 코드 형식 안내를 띄운다 — 지금은 vooy(부이)만 */
  var TAB_HINT_SVCS = { vooy: 1 };
  function updateSvcHint() {
    var box = document.getElementById('svcHint');
    if (!box) return;
    var txt = '';
    if (state.service !== 'all' && state.service !== '__custom' && TAB_HINT_SVCS[state.service]) {
      txt = fmtHint(state.service);
    }
    box.textContent = txt;
    if (txt) box.hidden = false; else box.hidden = true;
  }
  function render() {
    syncTabsPressed();
    updateSvcHint();
    buildServiceList();
    renderAiVisits();
    var listBox = document.getElementById('list');
    listBox.replaceChildren();

    if (state.loading) {
      listBox.appendChild(el('p', 'loading', t('loading')));
      return;
    }

    var q = state.q.trim().toLowerCase();
    var rows = state.items.filter(function (it) {
      if (state.service === 'all') { /* keep */ }
      else if (state.service === '__custom') { if (!isCustom(it.s)) return false; }
      else if (canonSvc(it.s) !== state.service) return false;
      if (!q) return true;
      return (svcHay(it.s) + ' ' + it.c + ' ' + (it.b || '') + ' ' + (it.n || '')).toLowerCase().indexOf(q) >= 0;
    });
    function goodTier(it) {
      /* 잔여 확인됨 우선: ① 살아 있고 잔여>0(신고 없음) ② 살아 있고 잔여>0(신고 1~2회) ③ 잔여 0 ④ 잔여 미상 ⑤ 만료 신고 누적 */
      if (isDead(it)) return 4;
      if (typeof it.r === 'number') {
        if (it.r > 0) return (Math.max(Number(it.x) || 0, Number(it.g) || 0) >= 1) ? 1 : 0;
        return 2;
      }
      return 3;
    }
    rows.sort(function (a, b) {
      if (state.sort === 'used') return (b.u || 0) - (a.u || 0) || (a.t < b.t ? 1 : -1);
      if (state.sort === 'left') {
        var ar = (typeof a.r === 'number' && !isDead(a)) ? a.r : -1;
        var br = (typeof b.r === 'number' && !isDead(b)) ? b.r : -1;
        return br - ar || (a.t < b.t ? 1 : -1);
      }
      if (state.sort === 'good') {
        var ta = goodTier(a), tb = goodTier(b);
        if (ta !== tb) return ta - tb;
        return a.t < b.t ? 1 : (a.t > b.t ? -1 : 0);
      }
      return a.t < b.t ? 1 : (a.t > b.t ? -1 : 0);
    });
    /* 확인된 대표 코드(HZIVTM)는 탭·정렬과 무관하게 목록 맨 위에 고정한다 */
    for (var fi = 0; fi < rows.length; fi++) {
      if (rows[fi] && rows[fi].c === FEAT_CODE) {
        if (fi > 0) rows.unshift(rows.splice(fi, 1)[0]);
        break;
      }
    }

    if (!rows.length) {
      if (state.err) {
        var errBox = el('div', 'empty');
        errBox.appendChild(el('p', 't', t('err.load')));
        var retry = el('button', 'cp', t('err.retry'));
        retry.type = 'button';
        retry.style.marginTop = '12px';
        retry.addEventListener('click', function () { load(); });
        errBox.appendChild(retry);
        listBox.appendChild(errBox);
        return;
      }
      var searching = !!q;
      var empty = el('div', 'empty');
      empty.appendChild(el('p', 't', searching ? t('empty.srch') : (state.items.length ? t('empty.t.filter') : t('empty.t'))));
      empty.appendChild(el('p', 's', searching ? t('empty.srch.s') : (state.items.length ? t('empty.s2') : t('empty.s') + ' ' + t('empty.s2'))));
      var svcs = el('div', 'svcs');
      if (!searching) KNOWN.slice(0, 6).forEach(function (name) {
        var b = el('button', null, svcLabel(name));
        b.type = 'button';
        b.addEventListener('click', function () {
          var selEl = document.getElementById('service');
          selEl.value = name;
          var cw = document.getElementById('customWrap'); if (cw) cw.hidden = true;
          syncCodeHint();
          autoFillBenefit(name, true);
          document.getElementById('code').focus();
          document.getElementById('code').scrollIntoView({ behavior: 'smooth', block: 'center' });
        });
        svcs.appendChild(b);
      });
      empty.appendChild(svcs);
      listBox.appendChild(empty);
      return;
    }
    var limit = Math.min(shownLimit, rows.length); /* v56: PAGE=4 단위로 더보기 노출 */
    rows.slice(0, limit).forEach(function (it) { listBox.appendChild(card(it)); });
    /* v53: 2줄 말줄임으로 잘린 긴 혜택에만 cursor:pointer + title, 클릭하면 expanded 토글로 전체 펼침(다시 누르면 접힘) */
    [].slice.call(listBox.querySelectorAll('.benefit:not(.is-empty)')).forEach(function (b) {
      b.setAttribute('data-btoggle', '1');
      if (b.scrollHeight > b.clientHeight + 1) {
        b.classList.add('is-long');
        b.title = b.textContent;
        b.setAttribute('role', 'button');
        b.setAttribute('tabindex', '0');
        b.setAttribute('aria-expanded', 'false');
      }
      var toggleB = function () {
        if (!b.classList.contains('is-long')) return;
        var open = b.classList.toggle('expanded');
        b.setAttribute('aria-expanded', open ? 'true' : 'false');
      };
      b.addEventListener('click', toggleB);
      b.addEventListener('keydown', function (e) {
        if (e.key === 'Enter' || e.key === ' ') { if (b.classList.contains('is-long')) { e.preventDefault(); toggleB(); } }
      });
    });
    /* v53: 카드 왼쪽(.inv-main)의 빈 영역을 눌러도 펼침/접힘 — 내부 button·a·.benefit 클릭은 제외 */
    [].slice.call(listBox.querySelectorAll('.inv-main')).forEach(function (main) {
      main.addEventListener('click', function (e) {
        if (e.target && e.target.closest && e.target.closest('button,a,input,select,textarea,.benefit')) return;
        var b = main.querySelector('.benefit.is-long');
        if (!b) return;
        var open = b.classList.toggle('expanded');
        b.setAttribute('aria-expanded', open ? 'true' : 'false');
      });
    });

    if (rows.length > limit) {
      var left = rows.length - limit;
      var wrapBtn = el('div', 'more-wrap');
      var more = el('button', 'more-btn', t('more').replace('{n}', String(Math.min(PAGE, left))));
      more.type = 'button';
      more.addEventListener('click', function () {
        shownLimit += PAGE;
        render();
        var cards = listBox.querySelectorAll('.inv');
        if (cards.length) {
          var target = cards[Math.max(0, limit - 1)];
          if (target && target.scrollIntoView) target.scrollIntoView({ block: 'start', behavior: 'smooth' });
        }
      });
      wrapBtn.appendChild(more);
      var leftNote = el('p', 'more-left', t('more.left').replace('{n}', String(left)));
      wrapBtn.appendChild(leftNote);
      listBox.appendChild(wrapBtn);
    }
  }

  /* --- i18n --- */
  var OG_LOCALE = { ko: 'ko_KR', en: 'en_US', ja: 'ja_JP', 'zh-TW': 'zh_TW', es: 'es_ES', ar: 'ar_AR', hi: 'hi_IN', pt: 'pt_BR', fr: 'fr_FR' };
  function langPath(lang) { return lang === 'zh-TW' ? 'zh-tw' : lang; }
  function saveLang(lang) {
    try { localStorage.setItem('invites-lang', lang); } catch (e) {}
    try { document.cookie = 'dlang=' + encodeURIComponent(lang) + '; path=/; max-age=31536000; samesite=lax'; } catch (e) {}
  }
  function applyLang(lang, explicit) {
    if (!D[lang]) lang = 'ko';
    state.lang = lang;
    if (explicit) saveLang(lang);
    document.documentElement.lang = lang === 'zh-TW' ? 'zh-Hant' : lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    var d = D[lang] || D.ko;
    [].slice.call(document.querySelectorAll('[data-i18n]')).forEach(function (n) {
      var k = n.getAttribute('data-i18n');
      if (k in d) n.textContent = d[k];
    });
    [].slice.call(document.querySelectorAll('[data-i18n-ph]')).forEach(function (n) {
      var k = n.getAttribute('data-i18n-ph');
      if (k in d) n.setAttribute('placeholder', d[k]);
    });
    [].slice.call(document.querySelectorAll('[data-i18n-aria]')).forEach(function (n) {
      var k = n.getAttribute('data-i18n-aria');
      if (k in d) n.setAttribute('aria-label', d[k]);
    });
    [].slice.call(document.querySelectorAll('[data-i18n-title]')).forEach(function (n) {
      var k = n.getAttribute('data-i18n-title');
      if (k in d) n.setAttribute('title', d[k]);
    });
    document.title = t('title');
    var md = document.querySelector('meta[name="description"]');
    if (md) md.setAttribute('content', t('desc'));
    var ogt = document.querySelector('meta[property="og:title"]');
    if (ogt) ogt.setAttribute('content', t('title'));
    var ogd = document.querySelector('meta[property="og:description"]');
    if (ogd) ogd.setAttribute('content', t('desc'));
    var ogu = document.querySelector('meta[property="og:locale"]');
    if (ogu) ogu.setAttribute('content', OG_LOCALE[lang] || 'en_US');
    var langSel = document.getElementById('langSel');
    if (langSel) langSel.value = lang;
    var optCustom = document.querySelector('#service option[value="__custom"]');
    if (optCustom) optCustom.textContent = t('reg.custom');
    var svcSel = document.getElementById('service');
    if (svcSel) {
      [].slice.call(svcSel.options).forEach(function (o) {
        if (o.value !== '__custom') o.textContent = svcLabel(o.value);
      });
    }
    syncCodeHint();
    updateCodeDup();
    if (typeof autoFillBenefit === 'function') autoFillBenefit(curServiceName(), true);
    buildTabs();
    render();
    if (typeof syncRecMoreText === 'function') syncRecMoreText();
    /* 주소도 언어에 맞춘다: /es 같은 경로가 있으면 그 경로를, 없으면 ?lang= 를 쓴다 */
    try {
      var u = new URL(location.href);
      var segs = u.pathname.split('/');
      var first = (segs[1] || '').toLowerCase();
      var langSegs = ['ko', 'en', 'ja', 'zh-tw', 'zh', 'es', 'ar', 'hi', 'pt', 'fr'];
      if (langSegs.indexOf(first) >= 0) {
        var rest = '/' + segs.slice(2).join('/');
        u.pathname = (lang === 'ko' ? '' : '/' + langPath(lang)) + rest;
        u.searchParams.delete('lang');
      } else if (lang === 'ko') {
        u.searchParams.delete('lang');
      } else {
        u.searchParams.set('lang', lang);
      }
      history.replaceState(null, '', u.pathname + (u.search ? u.search : '') + u.hash);
    } catch (e) {}
    /* 언어가 바뀌었으니 첫 페인트 전 가림(i18n-hide)을 바로 푼다 */
    document.documentElement.classList.remove('i18n-hide');
  }

  /* --- data --- */
  function load() {
    state.loading = true;
    render();
    fetch(API, { headers: { 'accept': 'application/json' } })
      .then(function (r) { return r.json(); })
      .then(function (data) {
        state.loading = false;
        if (data && data.ok && Array.isArray(data.items)) {
          state.items = data.items;
          state.total = (typeof data.total === 'number' && isFinite(data.total)) ? data.total : data.items.length;
          state.err = false;
        } else { state.items = []; state.err = true; }
        refreshPromoted();
        buildTabs();
        render();
        updateCodeDup();
      })
      .catch(function () { state.loading = false; state.err = true; buildTabs(); render(); updateCodeDup(); });
  }

  /* --- form --- */
  /* 고른 서비스에 맞는 입력 예시를 코드 칸 placeholder 로 보여 준다 */
  function syncCodeHint() {
    var sel = document.getElementById('service');
    var name = '';
    if (sel) {
      var nameBox = document.getElementById('svcName');
      name = sel.value === '__custom' ? (nameBox ? nameBox.value : '') : sel.value;
    }
    var box = document.getElementById('code');
    if (!box) return;
    box.setAttribute('placeholder', fmtHint(name));
  }
  /* --- 심플 복붙 등록 (2026-12-20): 서비스별 대표 기본 혜택 자동 채움 --- */
  var BF_ALIAS = {
    'metamuse': 'Meta Muse', 'muse': 'Meta Muse', '메타뮤즈': 'Meta Muse', '뮤즈': 'Meta Muse',
    'pickle': 'Pickle', '피클': 'Pickle',
    'naverbird': 'Naver Bird', '네이버버드': 'Naver Bird', '버드': 'Naver Bird', 'bird': 'Naver Bird',
    'momoai': 'Momo AI', '모모ai': 'Momo AI', '모모': 'Momo AI', 'momo': 'Momo AI',
    'keyring': 'Keyring', '키링': 'Keyring',
    'instinct': 'Instinct', '인스팅트': 'Instinct',
    'hark': 'Hark', '하크': 'Hark',
    'cue': 'Cue', '큐': 'Cue',
    'hyv': 'Hyv', '하이브': 'Hyv',
    'click': 'Click', '클릭': 'Click',
    'crack': 'Crack', '크랙': 'Crack',
    'manus': 'Manus', '마누스': 'Manus',
    'vooy': 'vooy', '부이': 'vooy', 'voy': 'vooy'
  };
  function benefitKey(name) {
    var k = fmtKey(name);
    if (k !== '__other') return k;
    var n = String(name || '').toLowerCase().replace(/\([^)]*\)/g, ' ').replace(/[^a-z0-9가-힣]/g, '');
    return BF_ALIAS[n] || '';
  }
  function defaultBenefit(name) {
    var k = benefitKey(name);
    if (!k) return '';
    var d = D[state.lang] || D.ko, key = 'bf.' + k;
    return (key in d) ? d[key] : (D.ko[key] || '');
  }
  function defaultBenefitFor(name) {
    var d = defaultBenefit(name);
    if (d) return d;
    var dd = D[state.lang] || D.ko, fb = dd['bf.__default'] || D.ko['bf.__default'] || '';
    return fb || '초대 혜택';
  }
  function autoFillBenefit(name, force) {
    var b = document.getElementById('benefit');
    if (!b) return;
    var cur = b.value.trim();
    if (cur && !(force && b.getAttribute('data-auto') === '1')) return;
    var d = defaultBenefitFor(name);
    if (!d) return;
    b.value = d;
    b.setAttribute('data-auto', '1');
  }
  function curServiceName() {
    var sel = document.getElementById('service');
    if (!sel) return '';
    return sel.value === '__custom' ? ((document.getElementById('svcName') || {}).value || '').trim() : sel.value;
  }

  function dmHostSvc(url) {
    var h = String(url || '').toLowerCase().replace(/^https?:\/\//, '').split('/')[0].replace(/^www\./, '');
    if (!h) return '';
    if (/(^|\.)muse\.ai$/.test(h)) return 'Meta Muse';
    if (/(^|\.)pickle\.com$/.test(h)) return 'Pickle';
    if (/(^|\.)instinct\.com$/.test(h)) return 'Instinct';
    if (/(^|\.)keyringapp\.ai$/.test(h)) return 'Keyring';
    if (/(^|\.)vooy\.com$/.test(h)) return 'vooy';
    if (/(^|\.)clickapp\.io$/.test(h)) return 'Click';
    if (/kydanet/.test(h)) return 'Kydanet';
    if (/(^|\.)hyv\.me$/.test(h)) return 'Hyv';
    if (/(^|\.)cue\.im$/.test(h)) return 'Cue';
    if (/(^|\.)claude\.ai$/.test(h)) return 'Claude';
    if (/(^|\.)bird\.naver\.com$/.test(h)) return 'Naver Bird';
    if (/(^|\.)usemomo\.ai$/.test(h)) return 'Momo AI';
    if (/(^|\.)hark\.com$/.test(h)) return 'Hark';
    if (/(^|\.)crack\.wrtn\.ai$/.test(h)) return 'Crack';
    if (/pine/.test(h)) return 'Pine Computer';
    return '';
  }
  function dmTextSvc(txt) {
    var s = ' ' + String(txt || '').toLowerCase() + ' ';
    if (/메타\s*뮤즈|뮤즈|meta\s*muse|\bmuse\b/.test(s)) return 'Meta Muse';
    if (/피클|\bpickle\b/.test(s)) return 'Pickle';
    if (/마누스|\bmanus\b/.test(s)) return 'Manus';
    if (/인스팅트|\binstinct\b/.test(s)) return 'Instinct';
    if (/키링|\bkeyring\b/.test(s)) return 'Keyring';
    if (/부이|\bvooy\b/.test(s)) return 'vooy';
    if (/키다넷|\bkydanet\b/.test(s)) return 'Kydanet';
    if (/파인\s*컴퓨터|파인|pine\s*computer/.test(s)) return 'Pine Computer';
    if (/하이브|\bhyv\b/.test(s)) return 'Hyv';
    if (/네이버\s*버드|버드|naver\s*bird/.test(s)) return 'Naver Bird';
    if (/모모\s*ai|모모|\bmomo\b/.test(s)) return 'Momo AI';
    if (/클로드|\bclaude\b/.test(s)) return 'Claude';
    if (/하크|\bhark\b/.test(s)) return 'Hark';
    if (/크랙|\bcrack\b/.test(s)) return 'Crack';
    if (/어사이드|\baside\b/.test(s)) return 'Aside';
    if (/팔리|\bpally\b/.test(s)) return 'Pally';
    if (/에어봇|\bairbot\b/.test(s)) return 'Airbot';
    if (/테오마|\btheoma\b/.test(s)) return 'Theoma';
    if (/펠로우|\bfellou\b/.test(s)) return 'Fellou';
    if (/클릭|\bclick\b/.test(s)) return 'Click';
    if (/\bcue\b|큐\s|\b큐\b/.test(s)) return 'Cue';
    return '';
  }
  var DM_STOP = { invite: 1, invites: 1, code: 1, codes: 1, link: 1, links: 1, join: 1, signup: 1, sign: 1, free: 1, token: 1, tokens: 1, credit: 1, credits: 1, bonus: 1, click: 1, here: 1, this: 1, that: 1, with: 1, from: 1, your: 1, you: 1, get: 1, both: 1, and: 1, the: 1, for: 1, please: 1, share: 1, friends: 1, friend: 1, referral: 1, waitlist: 1, app: 1, www: 1, http: 1, https: 1, com: 1, net: 1, org: 1, days: 1, day: 1, use: 1, using: 1, offer: 1, claim: 1, reward: 1, give: 1, take: 1 };
  function dmSvcToken(tkn, svc) {
    var a = String(tkn).toLowerCase();
    if (svc && a === String(svc).toLowerCase()) return true;
    for (var i = 0; i < SERVICES.length; i++) {
      if (String(SERVICES[i].k).toLowerCase() === a) return true;
      var al = SERVICES[i].a || [];
      for (var j = 0; j < al.length; j++) { if (String(al[j]).toLowerCase() === a) return true; }
    }
    return false;
  }
  function dmDetectInvite(raw) {
    var txt = String(raw || '').replace(/\s+/g, ' ').trim();
    if (!txt) return null;
    var sel = document.getElementById('service');
    var curName = sel ? (sel.value === '__custom' ? ((document.getElementById('svcName') || {}).value || '') : sel.value) : '';
    if (!/\s/.test(txt) && txt.length <= 120 && curName && fmtOk(curName, txt)) return null;
    var um = txt.match(/https?:\/\/[^\s<>"'`]+|(?:[a-z0-9-]+\.)+(?:ai|com|io|kr|app|me|net|org)(?:\/[^\s<>"'`]*)?/i);
    var url = um ? um[0].replace(/[),.;:!?'"\]}]+$/g, '') : '';
    if (url && !/^https?:\/\//i.test(url)) url = 'https://' + url;
    var svc = url ? dmHostSvc(url) : '';
    if (!svc) svc = dmTextSvc(txt);
    var code = '';
    if (svc === 'Meta Muse') {
      code = museCode(txt) || (url ? museCode(url) : '') || '';
      if (!code) {
        var m6 = txt.match(/(?:^|[\s:：=(\[])([A-Za-z0-9]{6})(?=$|[\s)\],.!?])/);
        if (m6) code = m6[1];
      }
    }
    if (!code && url && (!svc || fmtOk(svc, url))) code = url;
    if (!code) {
      var after = txt.match(/(?:초대\s*코드|초대\s*링크|코드|code|invite(?:\s*code)?|link)\s*[:：=\-]?\s*([A-Za-z0-9][A-Za-z0-9_\-\.\/:?=&]{3,120})/i);
      if (after) {
        var ac = after[1].replace(/[).,;!?'"\]}]+$/g, '');
        if (!dmSvcToken(ac, svc) && !DM_STOP[ac.toLowerCase()] && ((svc && fmtOk(svc, ac)) || (!svc && curName && fmtOk(curName, ac)))) code = ac;
      }
      if (!code) {
        var toks = txt.match(/[A-Za-z0-9][A-Za-z0-9_-]{3,80}/g) || [];
        var best = '', bestSc = 0, i, tkn, sc;
        for (i = 0; i < toks.length; i++) {
          tkn = toks[i].replace(/[_-]+$/, '');
          if (tkn.length < 4 || tkn.length > 80) continue;
          if (dmSvcToken(tkn, svc) || DM_STOP[tkn.toLowerCase()]) continue;
          if (/^(https?|www)$/i.test(tkn)) continue;
          if (/^[a-z]+$/.test(tkn) && tkn.length <= 10) continue;
          if (!fmtOk(svc || curName || '__other', tkn)) continue;
          sc = 0;
          if (/[0-9]/.test(tkn)) sc += 2;
          if (/[A-Z]/.test(tkn)) sc += 1;
          if (tkn.length >= 6 && tkn.length <= 24) sc += 1;
          if (sc > bestSc) { best = tkn; bestSc = sc; }
        }
        if (best) code = best;
      }
    }
    if (!code) return null;
    return { svc: svc || '', code: code };
  }
  /* 상세 입력(혜택·횟수·닉네임) 토글 — v51 조향: 하단 왼쪽 '상세 입력' 버튼으로 열고 닫으며, 기타(__custom) 선택 시 자동 열림 */
  var ADV_OPEN = false;
  function setAdvOpen(open) {
    ADV_OPEN = !!open;
    var adv = document.getElementById('regAdv');
    var btn = document.getElementById('advBtn');
    if (adv) adv.hidden = !ADV_OPEN;
    if (btn) btn.setAttribute('aria-expanded', ADV_OPEN ? 'true' : 'false');
  }
  function syncRegAdv() {
    var sel = document.getElementById('service');
    if (!sel) return;
    if (sel.value === '__custom') setAdvOpen(true);
  }
  /* ── v61: 코드 입력 즉시 중복 체크 — 등록 버튼을 누르기 전에 보드 목록(state.items=ALL)과 비교 ──
     서버(worker-tail.js invCreate)의 dkey 와 같은 기준: 서비스 + "|" + 코드 를 소문자로 바꾸고 공백을 모두 제거.
     이미 보드에 있는 코드면 #code 바로 아래(#codeDup)에 안내를 띄우고,
     등록 후 24시간 미만이면 등록 버튼을 잠근다(서버 409 dupe). 24시간 이상이면 교체 등록이 가능하므로
     안내만 띄우고 버튼은 열어 둔다(서버가 옛 항목 삭제 후 새 코드로 교체). */
  var DUP24_MS = 24 * 60 * 60 * 1000;
  var REG_BUSY = false;
  function dupNorm(v) { return String(v == null ? '' : v).toLowerCase().replace(/\s+/g, ''); }
  function boardDupHit(svc, code) {
    var ck = dupNorm(code);
    var sk = dupNorm(canonSvc(svc));
    if (!ck || !sk) return null;
    var items = state.items || [];
    var hit = null;
    for (var i = 0; i < items.length; i++) {
      var it = items[i];
      if (!it) continue;
      if (dupNorm(it.c) !== ck) continue;
      if (dupNorm(canonSvc(it.s)) !== sk) continue;
      var ms = Date.parse(it.t || '');
      var fresh = !(Date.now() - ms >= DUP24_MS); /* 서버와 같은 판정: 24시간 미만이거나 시각이 없으면 차단 */
      if (!hit || (fresh && !hit.fresh)) hit = { fresh: fresh, item: it };
      if (fresh) break;
    }
    return hit;
  }
  function updateCodeDup() {
    var codeInput = document.getElementById('code');
    var note = document.getElementById('codeDup');
    var btn = document.getElementById('submitBtn');
    if (!codeInput || !note) return;
    var hit = boardDupHit(curServiceName(), codeInput.value);
    if (!hit) {
      note.hidden = true;
      note.textContent = '';
      note.className = 'dup-note';
      if (btn && !REG_BUSY) btn.disabled = false;
      return;
    }
    note.textContent = t(hit.fresh ? 'reg.dup' : 'reg.dup24');
    note.className = 'dup-note ' + (hit.fresh ? 'block' : 'warn');
    note.hidden = false;
    if (btn && !REG_BUSY) btn.disabled = !!hit.fresh;
  }
  function initSimpleReg() {
    var codeInput = document.getElementById('code');
    var sel = document.getElementById('service');
    var ben = document.getElementById('benefit');
    if (ben) ben.addEventListener('input', function () { ben.setAttribute('data-auto', '0'); });
    if (!sel || !codeInput) return;
    codeInput.addEventListener('paste', function (ev) {
      var txt = '';
      try { txt = (ev.clipboardData || window.clipboardData).getData('text') || ''; } catch (e) {}
      if (!txt) return;
      var r = dmDetectInvite(txt);
      if (!r) {
        /* 이미 고른 서비스에 맞는 코드를 그대로 붙여넣은 경우: 복붙은 그대로 두고 기본 혜택만 채운다 */
        var cur = curServiceName(), t0 = txt.trim();
        if (cur && t0 && t0.length <= 120 && fmtOk(cur, t0)) autoFillBenefit(cur, true);
        return;
      }
      var svcName = document.getElementById('svcName'), changed = false;
      if (r.svc && sel) {
        sel.value = r.svc;
        if (sel.value !== r.svc) { if (svcName) svcName.value = r.svc; sel.value = '__custom'; }
        document.getElementById('customWrap').hidden = sel.value !== '__custom';
        syncRegAdv();
        syncCodeHint();
        changed = true;
      }
      if (r.code) { codeInput.value = r.code; changed = true; }
      if (!changed) return;
      ev.preventDefault();
      autoFillBenefit(curServiceName() || r.svc, true);
      var note = document.getElementById('dmPaste');
      if (note) {
        note.textContent = t('reg.paste').replace('{svc}', r.svc ? svcLabel(sel.value === '__custom' ? r.svc : sel.value) : '').replace(/^\s+|\s+$/g, '').replace(/\s{2,}/g, ' ');
        note.hidden = false;
      }
      try { codeInput.focus(); } catch (e) {}
    });
    codeInput.addEventListener('input', function () { var n = document.getElementById('dmPaste'); if (n) n.hidden = true; updateCodeDup(); });
    /* v61: 붙여넣기 직후(서비스 자동 감지·값 갱신 뒤)에도 즉시 중복 체크 — 기본 붙여넣기는 다음 틱에 값이 들어오므로 한 번 더 */
    codeInput.addEventListener('paste', function () { updateCodeDup(); setTimeout(updateCodeDup, 0); });
  }

  function initForm() {
    var sel = document.getElementById('service');
    KNOWN.forEach(function (k) {
      var o = document.createElement('option');
      o.value = k; o.textContent = svcLabel(k);
      sel.appendChild(o);
    });
    var c = document.createElement('option');
    c.value = '__custom'; c.textContent = t('reg.custom');
    sel.appendChild(c);
    autoFillBenefit(sel.value, true);
    syncRegAdv();
    var advBtn = document.getElementById('advBtn');
    if (advBtn) advBtn.addEventListener('click', function () { setAdvOpen(!ADV_OPEN); });

    sel.addEventListener('change', function () {
      document.getElementById('customWrap').hidden = sel.value !== '__custom';
      syncCodeHint();
      autoFillBenefit(curServiceName(), true);
      syncRegAdv();
      updateCodeDup();
    });
    var nameBox = document.getElementById('svcName');
    if (nameBox) nameBox.addEventListener('input', function () { syncCodeHint(); autoFillBenefit(nameBox.value, true); updateCodeDup(); });

    document.getElementById('regForm').addEventListener('submit', function (ev) {
      ev.preventDefault();
      var svcName = sel.value === '__custom'
        ? document.getElementById('svcName').value.trim()
        : sel.value;
      var code = document.getElementById('code').value.trim();
      if (!svcName) { toast(t('err.svc')); return; }
      if (!code) { toast(t('err.code')); return; }
      /* 서버와 같은 형식 검사를 먼저 해서, 잘못된 링크·문장은 그 자리에서 4개국 문구로 알려 준다 */
      if (!fmtOk(svcName, code)) { toast(t('err.format') + ' · ' + fmtHint(svcName)); return; }
      /* v61: 이미 보드에 있는 코드(24시간 미만)는 버튼이 잠겨 있어도 Enter 제출을 한 번 더 막는다 */
      var dupNow = boardDupHit(svcName, code);
      if (dupNow && dupNow.fresh) { updateCodeDup(); toast(t('reg.dup')); return; }
      /* 혜택·닉네임에 링크·도메인이 있으면 화면에서 먼저 막는다(서버 invPhishText 와 같은 규칙) */
      if (phishText(document.getElementById('benefit').value) || phishText(document.getElementById('nick').value)) { toast(t('err.format')); return; }
      /* v55: 삭제 비밀번호(선택) — 비워 두거나 4자 이상 */
      var delPwEl = document.getElementById('delPw');
      var delPwVal = delPwEl ? String(delPwEl.value || '').trim() : '';
      if (delPwVal && delPwVal.length < 4) { toast(t('err.delpw')); try { delPwEl.focus(); } catch (e) {} return; }
      /* 2칸 초심플 등록: 혜택·남은 횟수·닉네임은 비어 있으면 기본값으로 채운다 */
      var remRaw = document.getElementById('remaining').value.trim();
      var remNum = remRaw === '' ? 1 : parseInt(remRaw, 10);
      if (!isFinite(remNum) || remNum < 1) {
        toast(t('err.rem'));
        try { document.getElementById('remaining').focus(); } catch (e) {}
        return;
      }
      var benefitVal = document.getElementById('benefit').value.trim() || defaultBenefitFor(svcName);
      var nickVal = document.getElementById('nick').value.trim() || 'Anonymous';
      var payload = {
        service: svcName,
        code: code,
        benefit: benefitVal,
        remaining: Math.max(1, Math.min(9999, remNum)),
        nick: nickVal,
        delPw: delPwVal,
        hp: document.getElementById('hp').value,
        t0: T0
      };
      var btn = document.getElementById('submitBtn');
      REG_BUSY = true;
      btn.disabled = true;
      fetch(API, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(payload)
      }).then(function (r) { return r.json().then(function (d) { return { status: r.status, d: d }; }); })
        .then(function (res) {
          REG_BUSY = false;
          btn.disabled = false;
          if (!res.d || !res.d.ok) {
            var e = res.d && res.d.error;
            toast(e === 're24' ? t('err.re24') : (e === 'dupe' ? t('err.dupe') : (e === 'rate24' ? t('err.rate24') : (e === 'rate' ? t('err.rate') : (e === 'bad_request' ? t('err.req') : (e === 'invalid_format' ? t('err.format') : (e === 'og_invalid' ? t('err.ogInvalid') : t('err.generic'))))))));
            updateCodeDup();
            return;
          }
          if (res.d.item) {
            if (res.d.delTok) delTokSet(res.d.item.id, res.d.delTok);
            state.items.unshift(res.d.item);
            state.service = 'all';
            state.q = '';
            refreshPromoted();
            buildTabs();
            render();
          }
          document.getElementById('regForm').reset();
          document.getElementById('customWrap').hidden = true;
          setAdvOpen(false);
          syncRegAdv();
          document.getElementById('benefit').removeAttribute('data-auto');
          syncCodeHint();
          autoFillBenefit(curServiceName(), true);
          toast(t('toast.posted'));
          updateCodeDup();
        })
        .catch(function () { REG_BUSY = false; btn.disabled = false; toast(t('err.generic')); updateCodeDup(); });
    });
  }

  /* ── 우측 제휴 카드: AI 스폰서·SaaS 스폰서 2줄(10개) 접힘 + 더보기 (+N) 토글 (v51) ── */
  var REC_OPEN = {};
  var REC_LIMIT = 10;
  function recGroupItems(sub) {
    var out = [], n = sub ? sub.nextElementSibling : null;
    while (n && n.classList && n.classList.contains('rec-a')) { out.push(n); n = n.nextElementSibling; }
    return out;
  }
  function syncRecMoreText() {
    [].slice.call(document.querySelectorAll('.rec-more')).forEach(function (btn) {
      var k = btn.getAttribute('data-rec-group');
      var hiddenN = Number(btn.getAttribute('data-rec-n')) || 0;
      var open = !!REC_OPEN[k];
      btn.textContent = open ? t('tabs.less') : fmt(t('tabs.more'), hiddenN);
      btn.setAttribute('aria-expanded', open ? 'true' : 'false');
    });
  }
  function initRecMore() {
    var grid = document.querySelector('.rec-grid');
    if (!grid) return;
    [['rec.aiSpon', 'aiSpon'], ['rec.saasSpon', 'saasSpon']].forEach(function (pair) {
      var sub = grid.querySelector('.rec-sub[data-i18n="' + pair[0] + '"]');
      if (!sub) return;
      var g = pair[1];
      var items = recGroupItems(sub);
      if (items.length <= REC_LIMIT) return;
      var extras = items.slice(REC_LIMIT);
      extras.forEach(function (a) { a.setAttribute('data-rec-extra', g); if (REC_OPEN[g]) a.classList.add('rec-on'); });
      var hiddenN = extras.length;
      var btn = grid.querySelector('.rec-more[data-rec-group="' + g + '"]');
      if (!btn) {
        btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'rec-more';
        btn.setAttribute('data-rec-group', g);
        btn.setAttribute('data-rec-n', String(hiddenN));
        var last = items[items.length - 1];
        grid.insertBefore(btn, last.nextSibling);
        btn.addEventListener('click', function () {
          REC_OPEN[g] = !REC_OPEN[g];
          [].slice.call(grid.querySelectorAll('.rec-a[data-rec-extra="' + g + '"]')).forEach(function (a) {
            if (REC_OPEN[g]) a.classList.add('rec-on'); else a.classList.remove('rec-on');
          });
          syncRecMoreText();
        });
      }
    });
    syncRecMoreText();
  }

  /* ── 상단 프로모션 멀티카드 스트립 배너 (v54): 15곳 세로형 미니 타일 가로 스트립 · 3.5초 자동 스크롤 + 좌우 넘기기 ── */
  function initPromoBanner() {
    var root = document.getElementById('promoBanner');
    if (!root) return;
    var view = root.querySelector('.pb-view');
    var track = root.querySelector('.pb-track');
    if (!view || !track) return;
    var cards = [].slice.call(track.querySelectorAll('.pb-card'));
    var n = cards.length;
    if (!n) return;
    var idx = 0, timer = null, hovering = false, focused = false, progUntil = 0;
    var INTERVAL = 3500;
    function reduced() {
      try { return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches); } catch (e) { return false; }
    }
    function gapPx() {
      try { var g = parseFloat(getComputedStyle(track).columnGap || getComputedStyle(track).gap || '0'); return isFinite(g) ? g : 0; } catch (e) { return 0; }
    }
    function stepW() {
      if (n > 1) return cards[1].offsetLeft - cards[0].offsetLeft;
      return cards[0].offsetWidth + gapPx();
    }
    function visibleCount() {
      var w = track.clientWidth || view.clientWidth || 1;
      var sw = stepW() || 1;
      return Math.max(1, Math.floor((w + gapPx() + 0.5) / sw));
    }
    function maxStart() { return Math.max(0, n - visibleCount()); }
    function curIndex() {
      var sl = track.scrollLeft, base = cards[0].offsetLeft, best = 0, bd = 1e9;
      for (var k = 0; k < n; k++) {
        var dd = Math.abs((cards[k].offsetLeft - base) - sl);
        if (dd < bd) { bd = dd; best = k; }
      }
      var m = maxStart();
      return best > m ? m : best;
    }
    function paint(i) {
      var m = maxStart();
      idx = Math.max(0, Math.min(m, i));
      root.dataset.idx = String(idx);
      cards.forEach(function (c, k) { c.setAttribute('aria-current', k === idx ? 'true' : 'false'); });
    }
    function go(i, smooth) {
      var m = maxStart();
      var target = i < 0 ? m : (i > m ? 0 : i);
      var left = cards[target].offsetLeft - cards[0].offsetLeft;
      if (smooth) progUntil = Date.now() + 700;
      try {
        if (track.scrollTo) track.scrollTo({ left: left, behavior: smooth ? 'smooth' : 'auto' });
        else track.scrollLeft = left;
      } catch (e) { track.scrollLeft = left; }
      paint(target);
    }
    function stop() { if (timer) { clearInterval(timer); timer = null; } }
    function canAuto() { return !hovering && !focused && !reduced() && !document.hidden; }
    function kick() {
      stop();
      if (!canAuto()) return;
      timer = setInterval(function () {
        if (!canAuto()) return;
        var cur = curIndex();
        if (cur !== idx) paint(cur);
        if (idx >= maxStart()) go(0, true);
        else go(idx + 1, true);
      }, INTERVAL);
    }
    root.addEventListener('mouseenter', function () { hovering = true; stop(); });
    root.addEventListener('mouseleave', function () { hovering = false; kick(); });
    root.addEventListener('focusin', function (e) {
      /* 키보드 포커스(:focus-visible)일 때만 일시정지 — 마우스로 화살표를 눌렀을 때 포커스가 남아 자동 이동이 영영 멈추지 않게 */
      var kb = false;
      try { kb = !!(e.target && e.target.matches && e.target.matches(':focus-visible')); } catch (err) {}
      if (kb) { focused = true; stop(); }
    });
    root.addEventListener('focusout', function () { focused = false; kick(); });
    root.addEventListener('keydown', function (e) {
      if (e.key === 'ArrowLeft') { e.preventDefault(); go(curIndex() - 1, true); kick(); }
      else if (e.key === 'ArrowRight') { e.preventDefault(); go(curIndex() + 1, true); kick(); }
    });
    var sTimer = null;
    track.addEventListener('scroll', function () {
      if (Date.now() < progUntil) return;
      if (sTimer) clearTimeout(sTimer);
      sTimer = setTimeout(function () { paint(curIndex()); }, 90);
    }, { passive: true });
    track.addEventListener('pointerdown', function () { stop(); });
    track.addEventListener('pointerup', function () { kick(); });
    track.addEventListener('pointercancel', function () { kick(); });
    track.addEventListener('touchstart', function () { stop(); }, { passive: true });
    track.addEventListener('touchend', function () { kick(); }, { passive: true });
    document.addEventListener('visibilitychange', function () { if (document.hidden) stop(); else kick(); });
    window.addEventListener('resize', function () { go(Math.min(idx, maxStart()), false); });
    paint(0);
    kick();
  }

  /* --- boot --- */
  (function boot() {
    var picked = window.__PICKED_LANG || (window.__LANGNORM ? window.__LANGNORM(window.__DLANG__) : null) || 'ko';
    var langSel = document.getElementById('langSel');
    if (langSel) langSel.addEventListener('change', function () { applyLang(langSel.value, true); });
    document.querySelectorAll('[data-copy]').forEach(function (b) {
      b.addEventListener('click', function () {
        copy(b.getAttribute('data-copy'));
        b.textContent = t('card.copied');
        b.classList.add('ok');
        toast(t('toast.copied'));
        setTimeout(function () { b.textContent = t('card.copy'); b.classList.remove('ok'); }, 1600);
      });
    });
    if (window.matchMedia) {
      var mq = window.matchMedia('(max-width: 768px)');
      var onMq = function () { shownLimit = PAGE; buildTabs(); render(); };
      if (mq.addEventListener) mq.addEventListener('change', onMq);
      else if (mq.addListener) mq.addListener(onMq);
    }
    initForm();
    initSimpleReg();
    initRecMore();
    initPromoBanner();
    applyLang(picked);
    load();
    loadAiStats();
    /* 60초마다 방문 현황만 조용히 새로 읽는다(엣지 캐시 60초) */
    if (typeof setInterval === 'function') setInterval(function () { if (!document.hidden) loadAiStats(); }, 60000);
  })();
})();
