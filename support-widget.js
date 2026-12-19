/* DOMINION 고객센터 위젯 — 페이지 아래(푸터 위) 인플로우 도크 + 6번 캐릭터·말풍선(9개국어) + 홈/메시지/도움말 3탭 카드 + 이메일 문의(POST /api/contact). 2026-12-19
   페이지 언어(documentElement.lang · i18n9:change)를 따라 9개국어로 바뀐다. 스타일은 /support-widget.css */
(function () {
  'use strict';
  if (window.__DOMINION_WIDGET__) return;
  window.__DOMINION_WIDGET__ = true;

  var LANGS = ['ko', 'en', 'ja', 'zh-TW', 'es', 'ar', 'hi', 'pt', 'fr'];

  /* 9개국어 사전: [ko, en, ja, zh-TW, es, ar, hi, pt, fr] */
  var K = {
    'launcher': ['도움말 · 문의', 'Help & support', 'ヘルプ・お問い合わせ', '說明・聯絡', 'Ayuda y contacto', 'المساعدة والدعم', 'मदद और संपर्क', 'Ajuda e contato', 'Aide et assistance'],
    'bub.1': ['문의는… 어, 로봇들이 받아요.', 'Questions… ah, the robots handle those.', 'お問い合わせは…あ、ロボットが受け取ります。', '詢問…啊，是由機器人來接收。', 'Las consultas… ah, las reciben los robots.', 'الاستفسارات… آه، الروبوتات تستقبلها.', 'सवाल… अरे, रोबोट ही लेते हैं।', 'Dúvidas… ah, os robôs recebem.', 'Les questions… euh, ce sont les robots qui les reçoivent.'],
    'bub.2': ['종이로 받아서 전달합니다.', 'They take them on paper and pass them along.', '紙で受け取って届けます。', '它們會用紙張收下再轉交。', 'Las reciben en papel y las pasan.', 'تستلمها على ورق ثم تمرّرها.', 'वे कागज़ पर लेकर आगे बढ़ाते हैं।', 'Eles recebem no papel e repassam.', 'Ils les reçoivent sur papier et les transmettent.'],
    'bub.3': ['이메일로 보내주세요.', 'Please send us an email.', 'メールでお送りください。', '請寄電子郵件給我們。', 'Escríbenos un correo.', 'أرسل لنا بريدًا إلكترونيًا.', 'हमें ईमेल भेजें।', 'Envie um e-mail para nós.', 'Écrivez-nous par e-mail.'],
    'close': ['닫기', 'Close', '閉じる', '關閉', 'Cerrar', 'إغلاق', 'बंद करें', 'Fechar', 'Fermer'],
    'greet': ['안녕하세요 👋\n도움이 필요하신가요?', 'Hello 👋\nHow can we help?', 'こんにちは 👋\nお困りですか？', '您好 👋\n需要什麼協助嗎？', 'Hola 👋\n¿Necesitas ayuda?', 'مرحبًا 👋\nهل تحتاج إلى مساعدة؟', 'नमस्ते 👋\nक्या आपको मदद चाहिए?', 'Olá 👋\nPrecisa de ajuda?', 'Bonjour 👋\nBesoin d’aide ?'],
    'reg': ['초대코드 바로 등록하기', 'Post an invite code', '招待コードを今すぐ登録', '立即張貼邀請碼', 'Publicar un código de invitación', 'انشر كود دعوة الآن', 'इनवाइट कोड अभी पोस्ट करें', 'Postar um código de convite', 'Publier un code d’invitation'],
    'rules': ['만료·자동 정리 규칙 보기', 'Expiry & auto-cleanup rules', '期限切れ・自動整理のルールを見る', '查看到期・自動整理規則', 'Ver reglas de caducidad y limpieza', 'عرض قواعد الانتهاء والتنظيف التلقائي', 'समय-सीमा और ऑटो-क्लीनअप नियम देखें', 'Ver regras de expiração e limpeza', 'Voir les règles d’expiration et de nettoyage'],
    'msg': ['메시지를 보내주세요', 'Send us a message', 'メッセージを送る', '傳送訊息給我們', 'Envíanos un mensaje', 'أرسل لنا رسالة', 'हमें संदेश भेजें', 'Envie uma mensagem', 'Envoyez-nous un message'],
    'search': ['도움말 검색', 'Search help', 'ヘルプを検索', '搜尋說明', 'Buscar ayuda', 'ابحث في المساعدة', 'मदद खोजें', 'Pesquisar ajuda', 'Rechercher dans l’aide'],
    'status.ok': ['Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational', 'Status: All Systems Operational'],
    'status.sub': ['정상 운영 중', 'All systems operational', '正常に稼働中', '系統正常運作', 'Todo funciona correctamente', 'جميع الأنظمة تعمل بشكل طبيعي', 'सभी सिस्टम सामान्य हैं', 'Tudo funcionando normalmente', 'Tous les systèmes fonctionnent'],
    'status.bad': ['일부 서비스 점검 중', 'Some systems are under maintenance', '一部システムを点検中', '部分系統維護中', 'Algunos sistemas en mantenimiento', 'بعض الأنظمة قيد الصيانة', 'कुछ सिस्टम रखरखाव में हैं', 'Alguns sistemas em manutenção', 'Certains systèmes sont en maintenance'],
    'status.updated': ['업데이트 {t}', 'Updated {t}', '更新 {t}', '更新於 {t}', 'Actualizado {t}', 'آخر تحديث {t}', 'अपडेट {t}', 'Atualizado {t}', 'Mis à jour {t}'],
    'tab.home': ['홈', 'Home', 'ホーム', '首頁', 'Inicio', 'الرئيسية', 'होम', 'Início', 'Accueil'],
    'tab.msg': ['메시지', 'Messages', 'メッセージ', '訊息', 'Mensajes', 'الرسائل', 'संदेश', 'Mensagens', 'Messages'],
    'tab.help': ['도움말', 'Help', 'ヘルプ', '說明', 'Ayuda', 'المساعدة', 'मदद', 'Ajuda', 'Aide'],
    'ag.title': ['DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent', 'DOMINION Agent'],
    'ag.meta': ['DOMINION Agent · AI 도우미 · 방금 전', 'DOMINION Agent · AI Agent · just now', 'DOMINION Agent · AI エージェント · たった今', 'DOMINION Agent · AI 小幫手 · 剛剛', 'DOMINION Agent · Agente IA · ahora mismo', 'DOMINION Agent · وكيل ذكاء اصطناعي · الآن', 'DOMINION Agent · AI एजेंट · अभी', 'DOMINION Agent · Agente de IA · agora mesmo', 'DOMINION Agent · Agent IA · à l’instant'],
    'ag.intro': ['안녕하세요! DOMINION 도우미입니다. 아래에서 골라 주시거나 이메일로 문의해 주세요.', 'Hi! I’m the DOMINION agent. Pick an option below or send us an email.', 'こんにちは！DOMINION エージェントです。下の選択肢を選ぶか、メールでお問い合わせください。', '您好！我是 DOMINION 小幫手。請從下方選擇，或以電子郵件聯絡我們。', '¡Hola! Soy el agente de DOMINION. Elige una opción abajo o envíanos un correo.', 'مرحبًا! أنا وكيل DOMINION. اختر أحد الخيارات أدناه أو أرسل لنا بريدًا إلكترونيًا.', 'नमस्ते! मैं DOMINION एजेंट हूँ। नीचे कोई विकल्प चुनें या हमें ईमेल भेजें।', 'Olá! Sou o agente do DOMINION. Escolha uma opção abaixo ou nos envie um e-mail.', 'Bonjour ! Je suis l’agent DOMINION. Choisissez une option ci-dessous ou écrivez-nous par e-mail.'],
    'pill.reg': ['초대코드 등록', 'Post a code', '招待コード登録', '張貼邀請碼', 'Publicar código', 'نشر كود', 'कोड पोस्ट करें', 'Postar código', 'Publier un code'],
    'pill.rules': ['만료/삭제 문의', 'Expiry / removal', '期限切れ・削除の相談', '到期／刪除詢問', 'Caducidad / borrado', 'الانتهاء / الحذف', 'समय-सीमा / हटाना', 'Expiração / remoção', 'Expiration / suppression'],
    'pill.email': ['이메일 문의하기', 'Send an email', 'メールで問い合わせる', '用電子郵件聯絡', 'Enviar un correo', 'أرسل بريدًا إلكترونيًا', 'ईमेल से पूछें', 'Enviar e-mail', 'Contacter par e-mail'],
    'pill.form': ['등록 폼으로 가기', 'Go to the form', '登録フォームへ', '前往表單', 'Ir al formulario', 'الانتقال إلى النموذج', 'फ़ॉर्म पर जाएँ', 'Ir para o formulário', 'Aller au formulaire'],
    'pill.home': ['처음으로', 'Start over', '最初に戻る', '重新開始', 'Volver al inicio', 'ابدأ من جديد', 'फिर से शुरू करें', 'Recomeçar', 'Recommencer'],
    'ag.reg': ['메인 화면의 초대코드 등록 폼에서 서비스와 코드(또는 초대 링크)만 입력하면 로그인 없이 바로 올라갑니다. 등록은 IP당 24시간에 1회만 가능하고, 닉네임은 비워 두면 익명으로 표시됩니다.',
      'Enter a service and a code (or invite link) in the post form on the main page — it goes up right away with no login. One post per IP every 24 hours; leave the nickname empty to stay anonymous.',
      'メイン画面の招待コード投稿フォームにサービスとコード（または招待リンク）を入れるだけで、ログインなしでそのまま掲載されます。投稿は IP ごとに24時間に1回まで、ニックネームは空欄なら匿名になります。',
      '在主畫面的邀請碼張貼表單輸入服務與邀請碼（或邀請連結），免登入即可直接上架。每個 IP 每 24 小時只能張貼 1 次，暱稱留空則以匿名顯示。',
      'Escribe el servicio y el código (o enlace de invitación) en el formulario de la página principal y se publica al instante, sin iniciar sesión. Solo una publicación por IP cada 24 horas; si dejas el apodo vacío se muestra como anónimo.',
      'أدخل الخدمة والكود (أو رابط الدعوة) في نموذج النشر بالصفحة الرئيسية ليظهر الكود فورًا دون تسجيل دخول. يُسمح بمنشور واحد لكل عنوان IP كل 24 ساعة، ويظهر الكود مجهولًا إذا تركت الاسم المستعار فارغًا.',
      'मुख्य पेज के पोस्ट फ़ॉर्म में सेवा और कोड (या इनवाइट लिंक) डालें — बिना लॉगिन के तुरंत लिस्ट में आ जाता है। हर IP से 24 घंटे में केवल एक पोस्ट; उपनाम खाली छोड़ें तो अनाम दिखेगा।',
      'Informe o serviço e o código (ou link de convite) no formulário da página principal e ele entra na hora, sem login. É um post por IP a cada 24 horas; deixe o apelido vazio para aparecer como anônimo.',
      'Saisissez un service et un code (ou lien d’invitation) dans le formulaire de la page d’accueil : il est publié aussitôt, sans compte. Une publication par IP toutes les 24 heures ; laissez le pseudo vide pour rester anonyme.'],
    'ag.rules': ['만료 신고는 같은 IP에서 1번만 집계되고, 서로 다른 IP에서 2번 신고되면 즉시 삭제됩니다. 신고 3회 이상 + 24시간, 1회 이상 + 72시간이 지나거나 등록 후 30일이 지나면 매일 자동 정리로 삭제됩니다. 확인된 대표 코드 HZIVTM은 신고·정리 대상에서 제외됩니다.',
      'One expiry report is counted per IP, and two reports from different IPs remove a code right away. A code is also removed by the daily cleanup after 3+ reports and 24 hours, after 1+ report and 72 hours, or 30 days after posting. The verified code HZIVTM is exempt from reports and cleanup.',
      '期限切れ報告は同じ IP からは1回だけ集計され、別々の IP から2回報告されると待たずにすぐ削除されます。報告3回以上＋24時間、1回以上＋72時間、または投稿から30日が過ぎると毎日の自動整理で削除されます。確認済みコード HZIVTM は対象外です。',
      '到期回報同一 IP 只計 1 次，來自不同 IP 的 2 次回報會立即刪除。回報 3 次以上＋24 小時、1 次以上＋72 小時，或張貼後滿 30 天，也會由每日自動整理刪除。已確認的代表邀請碼 HZIVTM 不列入回報與整理。',
      'Los reportes de caducidad cuentan una vez por IP, y dos reportes de IP distintas borran el código al momento. También se elimina en la limpieza diaria tras 3+ reportes y 24 horas, tras 1+ reporte y 72 horas, o 30 días después de publicarlo. El código verificado HZIVTM está exento.',
      'يُحتسب بلاغ الانتهاء مرة واحدة لكل IP، وبلاغان من عنواني IP مختلفين يحذفان الكود فورًا. كما يُحذف الكود في التنظيف اليومي بعد 3 بلاغات أو أكثر مع 24 ساعة، أو بلاغ واحد أو أكثر مع 72 ساعة، أو بعد 30 يومًا من النشر. الكود الموثّق HZIVTM مستثنى من البلاغات والتنظيف.',
      'समय-सीमा रिपोर्ट हर IP से एक ही बार गिनी जाती है, और दो अलग IP से 2 रिपोर्ट आने पर कोड तुरंत हट जाता है। इसके अलावा 3+ रिपोर्ट और 24 घंटे, 1+ रिपोर्ट और 72 घंटे, या पोस्ट करने के 30 दिन बाद रोज़ाना सफ़ाई में भी हटता है। सत्यापित कोड HZIVTM इनमें शामिल नहीं है।',
      'Uma denúncia de expiração conta uma vez por IP, e duas denúncias de IPs diferentes removem o código na hora. Também é removido na limpeza diária após 3+ denúncias e 24 horas, após 1+ denúncia e 72 horas, ou 30 dias após postado. O código verificado HZIVTM é isento.',
      'Un signalement d’expiration compte une fois par IP, et deux signalements d’IP différentes suppriment le code immédiatement. Le code est aussi retiré par le nettoyage quotidien après 3 signalements ou plus et 24 h, après 1 signalement ou plus et 72 h, ou 30 jours après sa publication. Le code vérifié HZIVTM en est exempté.'],
    'ag.email': ['회신받을 이메일과 문의 내용을 적어 보내 주세요.', 'Enter the email for our reply and your message below.', '返信を受け取るメールアドレスとお問い合わせ内容を入力して送信してください。', '請填寫要收回復的電子郵件與詢問內容後送出。', 'Escribe tu correo para la respuesta y el mensaje.', 'أدخل بريدك الإلكتروني للرد واكتب رسالتك.', 'जवाब के लिए अपना ईमेल और अपना संदेश लिखें।', 'Informe o e-mail para resposta e sua mensagem.', 'Indiquez l’e-mail pour la réponse et votre message.'],
    'em.email': ['이메일', 'Email', 'メールアドレス', '電子郵件', 'Correo electrónico', 'البريد الإلكتروني', 'ईमेल', 'E-mail', 'E-mail'],
    'em.email.ph': ['email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com'],
    'em.msg': ['문의 내용', 'Message', 'お問い合わせ内容', '詢問內容', 'Mensaje', 'الرسالة', 'संदेश', 'Mensagem', 'Message'],
    'em.msg.ph': ['무엇을 도와드릴까요?', 'How can we help?', 'どのようなご用件ですか？', '需要什麼協助？', '¿En qué podemos ayudarte?', 'كيف يمكننا مساعدتك؟', 'हम कैसे मदद कर सकते हैं?', 'Como podemos ajudar?', 'Comment pouvons-nous vous aider ?'],
    'em.send': ['보내기', 'Send', '送信', '傳送', 'Enviar', 'إرسال', 'भेजें', 'Enviar', 'Envoyer'],
    'em.sending': ['보내는 중…', 'Sending…', '送信中…', '傳送中…', 'Enviando…', 'جارٍ الإرسال…', 'भेजा जा रहा है…', 'Enviando…', 'Envoi…'],
    'em.ok': ['문의가 접수되었습니다. 회신은 입력하신 이메일로 드립니다.', 'Your message has been received. We’ll reply to the email you entered.', 'お問い合わせを受け付けました。ご入力のメールに返信します。', '已收到您的訊息，我們會回覆到您填寫的電子郵件。', 'Hemos recibido tu mensaje. Responderemos al correo que indicaste.', 'تم استلام رسالتك. سنرد على البريد الإلكتروني الذي أدخلته.', 'आपका संदेश मिल गया है। हम आपके दिए ईमेल पर जवाब देंगे।', 'Recebemos sua mensagem. Vamos responder no e-mail informado.', 'Votre message a bien été reçu. Nous répondrons à l’adresse indiquée.'],
    'em.ok.mail': ['문의가 접수되었습니다. 회신은 입력하신 이메일로 드립니다. 답장이 없다면 support@dominionai.kr 로 메일 주세요.', 'Your message has been received. We’ll reply to the email you entered — if you don’t hear back, email support@dominionai.kr.', 'お問い合わせを受け付けました。ご入力のメールに返信します。返信がない場合は support@dominionai.kr までご連絡ください。', '已收到您的訊息，我們會回覆到您填寫的電子郵件。若沒有收到回覆，請寄信至 support@dominionai.kr。', 'Hemos recibido tu mensaje. Responderemos al correo indicado; si no recibes respuesta, escribe a support@dominionai.kr.', 'تم استلام رسالتك. سنرد على البريد الذي أدخلته؛ وإذا لم يصلك رد فاكتب إلى support@dominionai.kr.', 'आपका संदेश मिल गया है। हम आपके दिए ईमेल पर जवाब देंगे — जवाब न मिले तो support@dominionai.kr पर ईमेल करें।', 'Recebemos sua mensagem. Vamos responder no e-mail informado — se não receber resposta, escreva para support@dominionai.kr.', 'Votre message a été reçu. Nous répondrons à l’adresse indiquée — sans réponse, écrivez à support@dominionai.kr.'],
    'em.err.email': ['이메일 주소를 확인해 주세요.', 'Please check the email address.', 'メールアドレスをご確認ください。', '請確認電子郵件地址。', 'Revisa la dirección de correo.', 'يرجى التحقق من عنوان البريد الإلكتروني.', 'कृपया ईमेल पता जाँचें।', 'Confira o endereço de e-mail.', 'Veuillez vérifier l’adresse e-mail.'],
    'em.err.msg': ['문의 내용을 5자 이상 적어 주세요.', 'Please write at least 5 characters.', 'お問い合わせ内容を5文字以上で入力してください。', '請至少填寫 5 個字元。', 'Escribe al menos 5 caracteres.', 'اكتب 5 أحرف على الأقل.', 'कम से कम 5 अक्षर लिखें।', 'Escreva pelo menos 5 caracteres.', 'Écrivez au moins 5 caractères.'],
    'em.err.rate': ['잠시 후 다시 시도해 주세요.', 'Please try again in a moment.', 'しばらくしてから再度お試しください。', '請稍後再試一次。', 'Inténtalo de nuevo en unos momentos.', 'يرجى المحاولة مرة أخرى بعد قليل.', 'कृपया थोड़ी देर बाद फिर कोशिश करें।', 'Tente novamente em instantes.', 'Veuillez réessayer dans un instant.'],
    'em.err.generic': ['보내지 못했습니다. 잠시 후 다시 시도하거나 support@dominionai.kr 로 메일 주세요.', 'Could not send. Try again in a moment or email support@dominionai.kr.', '送信できませんでした。しばらくしてから再試行するか、support@dominionai.kr までメールしてください。', '傳送失敗。請稍後再試，或寄信至 support@dominionai.kr。', 'No se pudo enviar. Inténtalo de nuevo o escribe a support@dominionai.kr.', 'تعذّر الإرسال. حاول مرة أخرى أو راسل support@dominionai.kr.', 'भेजा नहीं जा सका। थोड़ी देर बाद फिर कोशिश करें या support@dominionai.kr पर ईमेल करें।', 'Não foi possível enviar. Tente novamente ou escreva para support@dominionai.kr.', 'Envoi impossible. Réessayez ou écrivez à support@dominionai.kr.'],
    'r1': ['같은 IP에서는 만료 신고가 1번만 집계됩니다.', 'Only one expiry report is counted per IP.', '同じ IP からの期限切れ報告は1回だけ集計されます。', '同一 IP 的到期回報只計 1 次。', 'Los reportes de caducidad cuentan una vez por IP.', 'يُحتسب بلاغ الانتهاء مرة واحدة لكل IP.', 'हर IP से समय-सीमा रिपोर्ट केवल एक बार गिनी जाती है।', 'Uma denúncia de expiração conta uma vez por IP.', 'Un signalement d’expiration compte une fois par IP.'],
    'r2': ['서로 다른 IP에서 2번 신고되면 즉시 삭제됩니다.', 'Two reports from different IPs remove the code immediately.', '別々の IP から2回報告されると即座に削除されます。', '來自不同 IP 的 2 次回報會立即刪除。', 'Dos reportes de IP distintas lo borran al momento.', 'بلاغان من عنواني IP مختلفين يحذفان الكود فورًا.', 'दो अलग IP से 2 रिपोर्ट आने पर कोड तुरंत हट जाता है।', 'Duas denúncias de IPs diferentes removem o código na hora.', 'Deux signalements d’IP différentes suppriment le code immédiatement.'],
    'r3': ['신고 3회 이상 + 24시간, 또는 1회 이상 + 72시간이 지나면 삭제됩니다.', 'Removed after 3+ reports and 24 hours, or 1+ report and 72 hours.', '報告3回以上＋24時間、または1回以上＋72時間で削除されます。', '回報 3 次以上＋24 小時，或 1 次以上＋72 小時後刪除。', 'Se borra tras 3+ reportes y 24 h, o 1+ reporte y 72 h.', 'يُحذف بعد 3 بلاغات أو أكثر مع 24 ساعة، أو بلاغ واحد أو أكثر مع 72 ساعة.', '3+ रिपोर्ट और 24 घंटे, या 1+ रिपोर्ट और 72 घंटे बाद हट जाता है।', 'Removido após 3+ denúncias e 24 h, ou 1+ denúncia e 72 h.', 'Supprimé après 3 signalements ou plus et 24 h, ou 1 signalement ou plus et 72 h.'],
    'r4': ['등록 후 30일이 지난 코드는 매일 자동 정리로 삭제됩니다.', 'Codes older than 30 days are removed by the daily cleanup.', '投稿から30日を過ぎたコードは毎日の自動整理で削除されます。', '張貼後滿 30 天的邀請碼會由每日自動整理刪除。', 'Los códigos con más de 30 días se borran en la limpieza diaria.', 'تُحذف الأكواد التي مضى على نشرها 30 يومًا في التنظيف اليومي.', 'पोस्ट करने के 30 दिन से पुराने कोड रोज़ाना सफ़ाई में हटा दिए जाते हैं।', 'Códigos com mais de 30 dias são removidos na limpeza diária.', 'Les codes de plus de 30 jours sont retirés par le nettoyage quotidien.'],
    'r5': ['확인된 대표 코드(HZIVTM)는 신고·자동 정리 대상에서 제외됩니다.', 'The verified code (HZIVTM) is exempt from reports and cleanup.', '確認済みの代表コード（HZIVTM）は報告・自動整理の対象外です。', '已確認的代表邀請碼（HZIVTM）不列入回報與自動整理。', 'El código verificado (HZIVTM) está exento de reportes y limpieza.', 'الكود الموثّق (HZIVTM) مستثنى من البلاغات والتنظيف.', 'सत्यापित कोड (HZIVTM) रिपोर्ट और सफ़ाई से मुक्त है।', 'O código verificado (HZIVTM) é isento de denúncias e limpeza.', 'Le code vérifié (HZIVTM) est exempté des signalements et du nettoyage.'],
    'help.title': ['도움말', 'Help', 'ヘルプ', '說明', 'Ayuda', 'المساعدة', 'मदद', 'Ajuda', 'Aide'],
    'help.count': ['도움말 주제 {n}개', '{n} help topics', 'ヘルプ {n}件', '{n} 個說明主題', '{n} temas de ayuda', '{n} مواضيع مساعدة', '{n} मदद विषय', '{n} tópicos de ajuda', '{n} sujets d’aide'],
    'help.none': ['검색 결과가 없습니다.', 'No matching help topics.', '該当するヘルプがありません。', '沒有符合的說明。', 'No hay resultados.', 'لا توجد نتائج مطابقة.', 'कोई मिलता-जुलता विषय नहीं मिला।', 'Nenhum tópico encontrado.', 'Aucun sujet correspondant.'],
    't1.t': ['보드 이용 · 코드 등록', 'Using the board · posting', 'ボードの使い方・コード登録', '看板使用・張貼邀請碼', 'Usar el tablero · publicar', 'استخدام اللوحة · نشر الأكواد', 'बोर्ड का उपयोग · कोड पोस्ट करना', 'Usar o quadro · postar', 'Utiliser le tableau · publier'],
    't1.b': ['로그인 없이 서비스 이름과 초대코드(또는 초대 링크)를 입력하면 바로 공개 보드에 올라갑니다. 등록은 IP당 24시간에 1회만 가능하고, 닉네임은 비워 두면 익명으로 표시됩니다. ‘사용함’을 누르면 잔여 횟수가 하나 줄어듭니다.',
      'Enter a service and an invite code (or link) with no login and it goes straight onto the public board. One post per IP every 24 hours; an empty nickname shows as anonymous. “Used it” lowers the remaining count by one.',
      'ログインなしでサービス名と招待コード（または招待リンク）を入力すると、すぐに公開ボードに載ります。投稿は IP ごとに24時間に1回まで、ニックネームが空欄なら匿名表示です。「使用した」を押すと残り回数が1つ減ります。',
      '免登入輸入服務名稱與邀請碼（或邀請連結），就會直接上到公開看板。每個 IP 每 24 小時限張貼 1 次，暱稱留空以匿名顯示。按「已使用」會讓剩餘次數減 1。',
      'Sin iniciar sesión, escribe el servicio y el código (o enlace) y aparece en el tablero público. Un post por IP cada 24 h; un apodo vacío se muestra como anónimo. “Usado” resta uno al contador de usos restantes.',
      'أدخل اسم الخدمة والكود (أو الرابط) دون تسجيل دخول ليظهر مباشرة على اللوحة العامة. يُسمح بمنشور واحد لكل IP كل 24 ساعة، والاسم الفارغ يظهر مجهولًا. زر «استخدمته» ينقص العدد المتبقي بواحد.',
      'बिना लॉगिन सेवा का नाम और इनवाइट कोड (या लिंक) डालें और वह सीधे सार्वजनिक बोर्ड पर आ जाता है। हर IP से 24 घंटे में एक पोस्ट; उपनाम खाली हो तो अनाम दिखता है। «इस्तेमाल किया» दबाने पर बची संख्या एक कम हो जाती है।',
      'Sem login, informe o serviço e o código (ou link) e ele entra direto no quadro público. Um post por IP a cada 24 h; apelido vazio aparece como anônimo. “Usei” diminui em um o número de usos restantes.',
      'Sans compte, saisissez le service et le code (ou lien) : il apparaît aussitôt sur le tableau public. Une publication par IP toutes les 24 h ; un pseudo vide s’affiche en anonyme. « Utilisé » retire un au nombre d’utilisations restantes.'],
    't2.t': ['만료 신고 · 2 IP 즉시 삭제', 'Expiry reports · 2 IPs = instant removal', '期限切れ報告・別 IP 2件で即削除', '到期回報・2 個 IP 立即刪除', 'Reportes de caducidad · 2 IP = borrado inmediato', 'بلاغات الانتهاء · عنوانان IP = حذف فوري', 'समय-सीमा रिपोर्ट · 2 IP = तुरंत हटाना', 'Denúncias de expiração · 2 IPs = remoção imediata', 'Signalements d’expiration · 2 IP = suppression immédiate'],
    't3.t': ['추천 AI 툴 · 제휴 혜택', 'Recommended AI tools · offers', 'おすすめ AI ツール・特典', '推薦 AI 工具・優惠', 'Herramientas de IA · ofertas', 'أدوات الذكاء الاصطناعي · العروض', 'सुझाए गए AI टूल · ऑफ़र', 'Ferramentas de IA · ofertas', 'Outils IA recommandés · offres'],
    't3.b': ['추천 AI 툴에는 제휴 링크가 포함되어 있습니다. ‘-50%’·‘+$20’ 같은 숫자 표시는 방문자 혜택이 공식 안내로 확인된 툴이고, 링크를 통해 가입·결제하면 사이트 운영에 도움이 됩니다.',
      'The recommended AI tools include affiliate links. A number such as “-50%” or “+$20” marks a tool whose visitor offer is confirmed in its official guide, and signing up or paying through the link helps keep the site running.',
      'おすすめ AI ツールにはアフィリエイトリンクが含まれています。「-50%」「+$20」のような数字は、来訪者特典が公式案内で確認済みのツールです。リンクから登録・購入するとサイトの運営に役立ちます。',
      '推薦 AI 工具包含聯盟連結。「-50%」「+$20」等數字代表訪客優惠已獲官方公告確認，透過連結註冊或付款能幫助網站營運。',
      'Las herramientas recomendadas incluyen enlaces de afiliado. Un número como “-50%” o “+$20” indica una oferta confirmada en la guía oficial, y registrarte o pagar a través del enlace ayuda a mantener el sitio.',
      'تتضمن أدوات الذكاء الاصطناعي الموصى بها روابط تابعة. الرقم مثل «-50%» أو «+$20» يدل على عرض مؤكد في الدليل الرسمي، والتسجيل أو الدفع عبر الرابط يساعد في استمرار الموقع.',
      'सुझाए गए AI टूल में एफ़िलिएट लिंक शामिल हैं। «-50%» या «+$20» जैसा अंक उन टूल को दिखाता है जिनका ऑफ़र आधिकारिक गाइड में पुष्ट है, और लिंक से साइनअप या भुगतान साइट चलाने में मदद करता है।',
      'As ferramentas recomendadas incluem links de afiliado. Um número como “-50%” ou “+$20” indica uma oferta confirmada no guia oficial, e assinar ou pagar pelo link ajuda a manter o site.',
      'Les outils IA recommandés contiennent des liens d’affiliation. Un nombre comme « -50 % » ou « +$20 » signale une offre confirmée dans le guide officiel, et s’inscrire ou payer via le lien aide à faire vivre le site.'],
    't4.t': ['코드 삭제 · support@ 문의', 'Remove a code · contact support@', 'コード削除・support@ へ連絡', '刪除邀請碼・聯絡 support@', 'Borrar un código · escribir a support@', 'حذف كود · تواصل مع support@', 'कोड हटाना · support@ से संपर्क', 'Remover um código · contato support@', 'Supprimer un code · contacter support@'],
    't4.b': ['올린 코드를 내리거나 잘못 올린 코드를 삭제하려면 support@dominionai.kr 로 코드와 사유를 보내 주세요. 아래 버튼으로 바로 메시지를 보낼 수도 있습니다.',
      'To take down a code you posted or remove a wrong one, email the code and reason to support@dominionai.kr — or send a message right from the button below.',
      '投稿したコードの取り下げや誤って投稿したコードの削除は、コードと理由を support@dominionai.kr までお送りください。下のボタンからも直接メッセージを送れます。',
      '若要下架自己張貼的邀請碼或刪除誤貼的邀請碼，請把邀請碼與原因寄到 support@dominionai.kr，也可以按下方按鈕直接傳訊息。',
      'Para retirar un código que publicaste o borrar uno equivocado, envía el código y el motivo a support@dominionai.kr, o manda un mensaje con el botón de abajo.',
      'لإزالة كود نشرته أو حذف كود خاطئ، أرسل الكود والسبب إلى support@dominionai.kr، أو أرسل رسالة مباشرة من الزر أدناه.',
      'अपना पोस्ट किया कोड हटाने या गलत कोड हटाने के लिए कोड और कारण support@dominionai.kr पर भेजें — या नीचे के बटन से सीधे संदेश भेजें।',
      'Para retirar um código que você postou ou remover um errado, envie o código e o motivo para support@dominionai.kr — ou mande uma mensagem pelo botão abaixo.',
      'Pour retirer un code que vous avez publié ou supprimer un code erroné, envoyez le code et le motif à support@dominionai.kr — ou envoyez un message via le bouton ci-dessous.']
  };
  var T = {};
  (function () {
    for (var i = 0; i < LANGS.length; i++) {
      T[LANGS[i]] = {};
      for (var k in K) if (Object.prototype.hasOwnProperty.call(K, k)) T[LANGS[i]][k] = K[k][i];
    }
  })();

  function curLang() {
    var l = String(document.documentElement.getAttribute('lang') || '').toLowerCase();
    if (l.indexOf('zh') === 0) return 'zh-TW';
    for (var i = 0; i < LANGS.length; i++) if (LANGS[i].toLowerCase() === l) return LANGS[i];
    var w = window.__LANG__ || window.__DLANG__;
    if (w && T[w]) return w;
    return 'ko';
  }
  function t(k) { var d = T[curLang()] || T.ko; return (k in d) ? d[k] : (T.ko[k] || k); }
  function tf(k, v) { return String(t(k)).split('{n}').join(v).split('{t}').join(v); }
  function esc(s) { return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'); }
  function fmtTime(ms) { var d = new Date(ms); function p(n) { return (n < 10 ? '0' : '') + n; } return p(d.getHours()) + ':' + p(d.getMinutes()); }

  var SVG_OPEN = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';
  var IC = {
    chat: '<svg class="dw-ic-chat" viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 3.2c-5.1 0-9.2 3.4-9.2 7.7 0 2.2 1.1 4.2 2.9 5.5-.1 1.1-.6 2.4-1.6 3.3 2 .2 3.8-.5 5-1.3 1 .2 1.9.3 2.9.3 5.1 0 9.2-3.4 9.2-7.7S17.1 3.2 12 3.2z" fill="currentColor"/></svg>',
    down: '<svg class="dw-ic-x" viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M6 9l6 6 6-6" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    x: SVG_OPEN + '<path d="M6 6l12 12M18 6L6 18"/></svg>',
    back: SVG_OPEN + '<path d="M15 5l-7 7 7 7" class="dw-dir"/></svg>',
    arrow: SVG_OPEN + '<path d="M9 5l7 7-7 7"/></svg>',
    chev: SVG_OPEN + '<path d="M6 9l6 6 6-6"/></svg>',
    loupe: SVG_OPEN + '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>',
    check: SVG_OPEN + '<path d="M5 12.6l4.4 4.4L19 7.6"/></svg>',
    plus: SVG_OPEN + '<circle cx="12" cy="12" r="8.5"/><path d="M12 8v8M8 12h8"/></svg>',
    doc: SVG_OPEN + '<path d="M5 4.5h14v15H5z"/><path d="M8.5 9.5h7M8.5 13h7M8.5 16.5h4"/></svg>',
    send: SVG_OPEN + '<path d="M4 11.5l16-6.5-6.2 16-2.6-6.2z"/>' + '</svg>',
    home: SVG_OPEN + '<path d="M3.5 11.5L12 4l8.5 7.5"/><path d="M5.5 10.5V20h5v-5.5h3V20h5v-9.5"/></svg>',
    msgb: SVG_OPEN + '<path d="M4 5.5h16v10.5H9l-5 4z"/></svg>',
    helpc: SVG_OPEN + '<circle cx="12" cy="12" r="8.5"/><path d="M9.6 9.3a2.5 2.5 0 1 1 3.4 2.4c-.7.3-1 .8-1 1.5v.3"/><circle cx="12" cy="16.8" r=".9" fill="currentColor" stroke="none"/></svg>',
    mark: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 2.8l2.2 6.4 6.4 2.2-6.4 2.2-2.2 6.4-2.2-6.4-6.4-2.2 6.4-2.2z" fill="currentColor"/></svg>',
    agent: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="3.5" y="3.5" width="6.4" height="6.4" rx="1.6"/><rect x="14.1" y="3.5" width="6.4" height="6.4" rx="1.6"/><rect x="3.5" y="14.1" width="6.4" height="6.4" rx="1.6"/><rect x="14.1" y="14.1" width="6.4" height="6.4" rx="1.6"/></svg>',
    next: SVG_OPEN + '<path d="M9 5l7 7-7 7" class="dw-dir"/></svg>'
  };

  var TPL = [
    '<div class="dw-panel" role="dialog" aria-modal="false" aria-label="DOMINION Agent" aria-hidden="true">',
    '  <section class="dw-view" data-view="home">',
    '    <div class="dw-hero">',
    '      <div class="dw-hero-top"><span class="dw-brand"><span class="dw-mark">', IC.mark, '</span>DOMINION</span>',
    '        <button type="button" class="dw-icon" data-act="close" data-waria="close">', IC.x, '</button></div>',
    '      <h2 class="dw-greet" data-w="greet"></h2>',
    '    </div>',
    '    <div class="dw-scroll dw-home-body">',
    '      <div class="dw-card"><button type="button" class="dw-row" data-act="goReg"><span class="dw-row-ic">', IC.plus, '</span><span data-w="reg"></span><span class="dw-arrow">', IC.arrow, '</span></button></div>',
    '      <div class="dw-card">',
    '        <button type="button" class="dw-row" data-act="toggleRules" aria-expanded="false"><span class="dw-row-ic">', IC.doc, '</span><span data-w="rules"></span><span class="dw-chev">', IC.chev, '</span></button>',
    '        <div class="dw-acc-body" id="dwRules" hidden><ul id="dwRulesList"></ul></div>',
    '      </div>',
    '      <div class="dw-card"><button type="button" class="dw-row" data-act="openMsg"><span class="dw-row-ic">', IC.msgb, '</span><span data-w="msg"></span><span class="dw-arrow">', IC.arrow, '</span></button></div>',
    '      <div class="dw-card dw-status" id="dwStatus">',
    '        <span class="dw-status-ico" aria-hidden="true">', IC.check, '</span>',
    '        <div><div class="dw-status-t" id="dwStatusT"></div><div class="dw-status-s" id="dwStatusS"></div></div>',
    '      </div>',
    '      <div class="dw-card dw-search">',
    '        <button type="button" class="dw-row" data-act="openHelp"><span class="dw-row-ic">', IC.loupe, '</span><span data-w="search"></span><span class="dw-arrow">', IC.arrow, '</span></button>',
    '        <div class="dw-quick" id="dwQuick"></div>',
    '      </div>',
    '    </div>',
    '  </section>',
    '  <section class="dw-view" data-view="msgs" hidden>',
    '    <div class="dw-subhead">',
    '      <button type="button" class="dw-icon" data-act="backHome" data-waria="tab.home">', IC.back, '</button>',
    '      <span class="dw-agent-mark">', IC.agent, '</span>',
    '      <span class="dw-subtitle" data-w="ag.title"></span>',
    '      <button type="button" class="dw-icon" data-act="close" data-waria="close">', IC.x, '</button>',
    '    </div>',
    '    <div class="dw-chat" id="dwChat" aria-live="polite"></div>',
    '    <div class="dw-pills" id="dwPills"></div>',
    '  </section>',
    '  <section class="dw-view" data-view="help" hidden>',
    '    <div class="dw-subhead dw-subhead-c">',
    '      <button type="button" class="dw-icon" data-act="backHome" data-waria="tab.home">', IC.back, '</button>',
    '      <span class="dw-subtitle" data-w="help.title"></span>',
    '      <button type="button" class="dw-icon" data-act="close" data-waria="close">', IC.x, '</button>',
    '    </div>',
    '    <div class="dw-help-body">',
    '      <label class="dw-help-search">', IC.loupe, '<input id="dwHelpQ" type="search" data-wph="search" autocomplete="off" /></label>',
    '      <div class="dw-count" id="dwCount"></div>',
    '      <div id="dwTopics"></div>',
    '    </div>',
    '  </section>',
    '  <nav class="dw-tabs">',
    '    <button type="button" class="dw-tab dw-on" data-tab="home" aria-pressed="true">', IC.home, '<span data-w="tab.home"></span></button>',
    '    <button type="button" class="dw-tab" data-tab="msgs" aria-pressed="false">', IC.msgb, '<span data-w="tab.msg"></span></button>',
    '    <button type="button" class="dw-tab" data-tab="help" aria-pressed="false">', IC.helpc, '<span data-w="tab.help"></span></button>',
    '  </nav>',
    '</div>',
    '<div class="dw-dock">',
    '  <div class="dw-bubble" id="dwBubble" role="status" aria-live="polite"></div>',
    '  <button type="button" class="dw-launcher" data-act="toggle" aria-haspopup="dialog" aria-expanded="false">',
    '    <img class="dw-char" src="/assets/char-sup-06.webp" width="480" height="600" alt="" draggable="false" decoding="async" />',
    '  </button>',
    '</div>'
  ].join('');

  var root, launcher, bubIdx = 0;
  var state = { open: false, tab: 'home', chatStarted: false, msgs: [], pills: [], formOpen: false, formT0: 0, draft: { email: '', message: '' }, helpOpen: -1, helpQuery: '', status: 'idle', time: 0 };
  var lastLang = curLang();

  function q(sel) { return root.querySelector(sel); }
  function qa(sel) { return root.querySelectorAll(sel); }
  function el(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }

  function topicsData() {
    return [
      { t: 't1.t', b: 't1.b', btn: 'pill.form' },
      { t: 't2.t', b: 'ag.rules' },
      { t: 't3.t', b: 't3.b' },
      { t: 't4.t', b: 't4.b', btn: 'pill.email' }
    ];
  }

  function renderRules() {
    var box = q('#dwRulesList'); if (!box) return;
    var h = '';
    for (var i = 1; i <= 5; i++) h += '<li>' + esc(t('r' + i)) + '</li>';
    box.innerHTML = h;
  }

  function renderQuick() {
    var box = q('#dwQuick'); if (!box) return;
    var list = topicsData(), h = '';
    for (var i = 0; i < list.length; i++) {
      h += '<button type="button" class="dw-quick-btn" data-act="quick" data-topic="' + i + '"><span>' + esc(t(list[i].t)) + '</span>' + IC.arrow + '</button>';
    }
    box.innerHTML = h;
  }

  function renderPills() {
    var box = q('#dwPills'); if (!box) return;
    var h = '';
    for (var i = 0; i < state.pills.length; i++) {
      var key = state.pills[i];
      h += '<button type="button" class="dw-pill" data-act="pill" data-pill="' + esc(key) + '">' + esc(t(key)) + '</button>';
    }
    box.innerHTML = h;
    box.hidden = state.pills.length === 0;
  }

  function buildForm() {
    var wrap = el('div', 'dw-form'); wrap.id = 'dwForm';
    wrap.innerHTML = '<div class="dw-form-lbl">' + esc(t('em.email')) + '</div>'
      + '<div class="dw-em-row"><input id="dwEmail" type="email" inputmode="email" autocomplete="email" maxlength="254" placeholder="' + esc(t('em.email.ph')) + '" aria-label="' + esc(t('em.email')) + '" />'
      + '<button type="button" class="dw-em-go" data-act="emailNext" aria-label="' + esc(t('em.send')) + '">' + IC.next + '</button></div>'
      + '<label class="dw-form-lbl" for="dwMsg">' + esc(t('em.msg')) + '</label>'
      + '<textarea id="dwMsg" rows="3" maxlength="2000" placeholder="' + esc(t('em.msg.ph')) + '"></textarea>'
      + '<input type="text" id="dwHp" class="dw-hp" tabindex="-1" autocomplete="off" aria-hidden="true" />'
      + '<div class="dw-err" id="dwErr" role="alert" hidden></div>'
      + '<button type="button" class="dw-send" id="dwSend" data-act="sendEmail">' + esc(t('em.send')) + '</button>';
    return wrap;
  }

  function renderChat() {
    var chat = q('#dwChat'); if (!chat) return;
    var em = q('#dwEmail'), ms = q('#dwMsg');
    if (em) state.draft.email = em.value;
    if (ms) state.draft.message = ms.value;
    var h = '';
    for (var i = 0; i < state.msgs.length; i++) {
      var m = state.msgs[i];
      if (m.r === 'user') {
        h += '<div class="dw-b dw-user">' + esc(m.pk ? t(m.pk) : m.text) + '</div>';
      } else {
        h += '<div class="dw-b dw-bot">' + esc(m.k ? t(m.k) : m.text) + '</div>';
        if (m.meta) h += '<div class="dw-meta">' + esc(t('ag.meta')) + '</div>';
      }
    }
    chat.innerHTML = h;
    if (state.formOpen) {
      chat.appendChild(buildForm());
      var e2 = q('#dwEmail'), m2 = q('#dwMsg');
      if (e2) e2.value = state.draft.email || '';
      if (m2) m2.value = state.draft.message || '';
    }
    chat.scrollTop = chat.scrollHeight;
  }

  function showErr(msg) {
    var er = q('#dwErr'); if (!er) return;
    er.textContent = msg || '';
    er.hidden = !msg;
  }

  function renderTopics() {
    var box = q('#dwTopics'); if (!box) return;
    var query = String(state.helpQuery || '').trim().toLowerCase();
    var all = topicsData(), list = [], i;
    for (i = 0; i < all.length; i++) {
      if (!query || (t(all[i].t) + ' ' + (all[i].b === 'ag.rules' ? t('ag.rules') : t(all[i].b))).toLowerCase().indexOf(query) >= 0) list.push({ tp: all[i], i: i });
    }
    var cnt = q('#dwCount'); if (cnt) cnt.textContent = tf('help.count', String(list.length));
    if (!list.length) { box.innerHTML = '<div class="dw-none">' + esc(t('help.none')) + '</div>'; return; }
    var h = '';
    for (i = 0; i < list.length; i++) {
      var tp = list[i].tp, idx = list[i].i, on = state.helpOpen === idx;
      h += '<div class="dw-topic' + (on ? ' dw-on' : '') + '" data-topic="' + idx + '">';
      h += '<button type="button" class="dw-topic-btn" data-act="topic" data-topic="' + idx + '" aria-expanded="' + (on ? 'true' : 'false') + '"><span class="dw-topic-t">' + esc(t(tp.t)) + '</span>' + IC.arrow + '</button>';
      if (on) {
        if (tp.b === 'ag.rules') {
          h += '<div class="dw-topic-body"><ul>';
          for (var r = 1; r <= 5; r++) h += '<li>' + esc(t('r' + r)) + '</li>';
          h += '</ul><button type="button" class="dw-linkbtn" data-act="pill" data-pill="pill.email">' + esc(t('pill.email')) + ' ' + IC.arrow + '</button></div>';
        } else {
          h += '<div class="dw-topic-body">' + esc(t(tp.b));
          if (tp.btn) {
            if (tp.btn === 'pill.form') h += '<br><button type="button" class="dw-linkbtn" data-act="goReg">' + esc(t('pill.form')) + ' ' + IC.arrow + '</button>';
            else h += '<br><button type="button" class="dw-linkbtn" data-act="pill" data-pill="' + esc(tp.btn) + '">' + esc(t(tp.btn)) + ' ' + IC.arrow + '</button>';
          }
          h += '</div>';
        }
      }
      h += '</div>';
    }
    box.innerHTML = h;
  }

  function paintStatus() {
    var tt = q('#dwStatusT'), ss = q('#dwStatusS'), box = q('#dwStatus');
    if (!tt || !ss) return;
    var bad = state.status === 'bad';
    if (box) box.classList.toggle('dw-bad', bad);
    tt.textContent = bad ? t('status.bad') : t('status.ok');
    var sub = bad ? '' : t('status.sub');
    if (state.time) sub = sub ? (sub + ' · ' + tf('status.updated', fmtTime(state.time))) : tf('status.updated', fmtTime(state.time));
    ss.textContent = sub;
  }

  function refreshTexts() {
    var i, nodes = qa('[data-w]');
    for (i = 0; i < nodes.length; i++) nodes[i].textContent = t(nodes[i].getAttribute('data-w'));
    nodes = qa('[data-wph]');
    for (i = 0; i < nodes.length; i++) nodes[i].setAttribute('placeholder', t(nodes[i].getAttribute('data-wph')));
    nodes = qa('[data-waria]');
    for (i = 0; i < nodes.length; i++) nodes[i].setAttribute('aria-label', t(nodes[i].getAttribute('data-waria')));
    launcher.setAttribute('aria-label', state.open ? t('close') : t('launcher'));
    paintBubble();
    renderRules(); renderQuick(); renderPills(); renderChat(); renderTopics(); paintStatus();
  }

  /* 말풍선: 9개국어 로테이션 */
  var BUB = ['bub.1', 'bub.2', 'bub.3'];
  function paintBubble() {
    var b = q('#dwBubble');
    if (b) b.textContent = t(BUB[bubIdx % BUB.length]);
  }
  /* 스크롤을 내려야(>=260px 또는 열림) 페이지 아래 구석에 모습을 드러낸다 */
  var REVEAL_AT = 260;
  function scrollTopNow() {
    return window.pageYOffset || document.documentElement.scrollTop || document.body.scrollTop || 0;
  }
  function updateReveal() {
    if (!root) return;
    var y = scrollTopNow();
    var maxY = Math.max(0, (document.documentElement.scrollHeight || 0) - (window.innerHeight || 0));
    var need = Math.min(REVEAL_AT, maxY);
    var show = state.open || y >= need;
    root.classList.toggle('dw-away', !show);
  }

  function startChat() {
    if (state.chatStarted) return;
    state.chatStarted = true;
    state.msgs = [{ r: 'bot', k: 'ag.intro', meta: 1 }];
    state.pills = ['pill.reg', 'pill.rules', 'pill.email'];
  }

  function openTab(tab) {
    state.tab = tab;
    var views = qa('.dw-view'), i;
    for (i = 0; i < views.length; i++) views[i].hidden = views[i].getAttribute('data-view') !== tab;
    var tabs = qa('.dw-tab');
    for (i = 0; i < tabs.length; i++) {
      var on = tabs[i].getAttribute('data-tab') === tab;
      tabs[i].classList.toggle('dw-on', on);
      tabs[i].setAttribute('aria-pressed', on ? 'true' : 'false');
    }
    if (tab === 'msgs') { startChat(); renderChat(); renderPills(); }
    if (tab === 'help') { var inp = q('#dwHelpQ'); if (inp) inp.value = state.helpQuery; renderTopics(); }
  }

  function goHelp(idx) {
    state.helpQuery = ''; state.helpOpen = idx;
    openTab('help');
    var inp = q('#dwHelpQ'); if (inp) inp.value = '';
    setTimeout(function () { var tEl = q('.dw-topic[data-topic="' + idx + '"]'); if (tEl && tEl.scrollIntoView) tEl.scrollIntoView({ block: 'nearest' }); }, 30);
  }

  function choosePill(key) {
    if (key === 'pill.home') {
      state.msgs = []; state.formOpen = false; state.chatStarted = false; state.draft.message = '';
      startChat(); renderChat(); renderPills(); return;
    }
    if (key === 'pill.form') { goReg(); return; }
    if (key === 'pill.email') {
      if (state.formOpen) { var em0 = q('#dwEmail'); if (em0) em0.focus(); return; }
      state.msgs.push({ r: 'user', pk: key });
      state.msgs.push({ r: 'bot', k: 'ag.email', meta: 1 });
      state.formOpen = true; state.formT0 = Date.now();
      state.pills = ['pill.home'];
    } else if (key === 'pill.reg') {
      state.msgs.push({ r: 'user', pk: key });
      state.msgs.push({ r: 'bot', k: 'ag.reg', meta: 1 });
      state.pills = ['pill.form', 'pill.email'];
    } else if (key === 'pill.rules') {
      state.msgs.push({ r: 'user', pk: key });
      state.msgs.push({ r: 'bot', k: 'ag.rules', meta: 1 });
      state.pills = ['pill.email', 'pill.home'];
    }
    renderChat(); renderPills();
    var chat = q('#dwChat'); if (chat) chat.scrollTop = chat.scrollHeight;
  }

  function goReg() {
    setOpen(false);
    var box = document.getElementById('regBox');
    if (box) {
      if (box.tagName === 'DETAILS') box.open = true;
      else if (typeof window.dmOpenReg === 'function') window.dmOpenReg();
      if (box.scrollIntoView) box.scrollIntoView({ behavior: 'smooth', block: 'center' });
      setTimeout(function () {
        var f = document.getElementById('code') || document.getElementById('service');
        if (f && f.focus) { try { f.focus({ preventScroll: true }); } catch (e) { f.focus(); } }
      }, 450);
      return;
    }
    var l = curLang();
    var pre = l === 'ko' ? '' : '/' + (l === 'zh-TW' ? 'zh-tw' : l);
    location.href = pre + '/#regBox';
  }

  function emailNext() {
    var em = q('#dwEmail'); if (!em) return;
    var email = (em.value || '').trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email) || email.length > 254) { showErr(t('em.err.email')); em.focus(); return; }
    showErr('');
    var ms = q('#dwMsg'); if (ms) ms.focus();
  }

  function sendEmail() {
    var em = q('#dwEmail'), ms = q('#dwMsg'), btn = q('#dwSend');
    if (!em || !ms) return;
    var email = (em.value || '').trim(), message = (ms.value || '').trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email) || email.length > 254) { showErr(t('em.err.email')); em.focus(); return; }
    if (message.length < 5) { showErr(t('em.err.msg')); ms.focus(); return; }
    if (message.length > 2000) message = message.slice(0, 2000);
    showErr('');
    if (btn) { btn.disabled = true; btn.textContent = t('em.sending'); }
    var hp = q('#dwHp');
    var payload = { email: email, message: message, hp: hp ? hp.value : '', t0: state.formT0 || 0, page: String(location.pathname || '/').slice(0, 160), lang: curLang() };
    fetch('/api/contact', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload) })
      .then(function (r) {
        return r.json().catch(function () { return null; }).then(function (d) { return { st: r.status, d: d }; });
      })
      .then(function (res) {
        var d = res.d || {};
        if (res.st === 200 && d.ok) {
          state.msgs.push({ r: 'user', text: message });
          state.msgs.push({ r: 'bot', k: d.mailed === false ? 'em.ok.mail' : 'em.ok', meta: 1 });
          state.formOpen = false; state.draft.message = ''; state.pills = ['pill.home'];
          renderChat(); renderPills();
          return;
        }
        if (btn) { btn.disabled = false; btn.textContent = t('em.send'); }
        var e = d.error;
        showErr(e === 'rate' ? t('em.err.rate') : (e === 'email' ? t('em.err.email') : ((e === 'short' || e === 'msg_short') ? t('em.err.msg') : t('em.err.generic'))));
      })
      .catch(function () {
        if (btn) { btn.disabled = false; btn.textContent = t('em.send'); }
        showErr(t('em.err.generic'));
      });
  }

  function checkStatus() {
    if (state.status === 'loading') return;
    if (state.status === 'ok' && Date.now() - state.time < 300000) return;
    state.status = 'loading';
    try {
      fetch('/api/ai-stats', { method: 'GET', headers: { accept: 'application/json' }, credentials: 'omit' })
        .then(function (r) { if (!r.ok) throw new Error('bad'); return r.json(); })
        .then(function () { state.status = 'ok'; state.time = Date.now(); paintStatus(); })
        .catch(function () { state.status = 'bad'; state.time = Date.now(); paintStatus(); });
    } catch (e) { state.status = 'bad'; state.time = Date.now(); paintStatus(); }
  }

  function setOpen(v) {
    state.open = !!v;
    root.classList.toggle('dw-open', state.open);
    var panel = q('.dw-panel');
    if (panel) panel.setAttribute('aria-hidden', state.open ? 'false' : 'true');
    launcher.setAttribute('aria-expanded', state.open ? 'true' : 'false');
    launcher.setAttribute('aria-label', state.open ? t('close') : t('launcher'));
    updateReveal();
    if (state.open) {
      checkStatus();
      if (state.tab === 'msgs') { startChat(); renderChat(); renderPills(); }
      if (state.tab === 'help') renderTopics();
      setTimeout(function () { var pn = q('.dw-panel'); if (pn && pn.scrollIntoView) pn.scrollIntoView({ block: 'nearest', behavior: 'smooth' }); }, 30);
    }
  }

  function onClick(ev) {
    var node = ev.target;
    while (node && node !== root && !(node.getAttribute && (node.getAttribute('data-act') || node.getAttribute('data-tab')))) node = node.parentNode;
    if (!node || node === root || !node.getAttribute) return;
    var tabBtn = node.getAttribute('data-tab');
    if (tabBtn) { openTab(tabBtn); return; }
    var act = node.getAttribute('data-act');
    if (!act) return;
    if (act === 'toggle') setOpen(!state.open);
    else if (act === 'close') setOpen(false);
    else if (act === 'goReg') goReg();
    else if (act === 'toggleRules') {
      var b = q('#dwRules'); if (!b) return;
      var showing = b.hidden; b.hidden = !showing; node.setAttribute('aria-expanded', showing ? 'true' : 'false');
    }
    else if (act === 'openMsg') openTab('msgs');
    else if (act === 'openHelp') {
      state.helpQuery = ''; state.helpOpen = -1;
      var inp = q('#dwHelpQ'); if (inp) inp.value = '';
      openTab('help');
      setTimeout(function () { var i2 = q('#dwHelpQ'); if (i2 && i2.focus) i2.focus(); }, 40);
    }
    else if (act === 'backHome') openTab('home');
    else if (act === 'pill') choosePill(node.getAttribute('data-pill'));
    else if (act === 'quick') goHelp(parseInt(node.getAttribute('data-topic'), 10) || 0);
    else if (act === 'topic') { var ti = parseInt(node.getAttribute('data-topic'), 10) || 0; state.helpOpen = state.helpOpen === ti ? -1 : ti; renderTopics(); }
    else if (act === 'emailNext') emailNext();
    else if (act === 'sendEmail') sendEmail();
  }

  function onInput(ev) {
    var id = ev.target && ev.target.id;
    if (id === 'dwEmail') state.draft.email = ev.target.value;
    else if (id === 'dwMsg') state.draft.message = ev.target.value;
    else if (id === 'dwHelpQ') { state.helpQuery = ev.target.value; renderTopics(); }
  }

  function onKey(ev) {
    if (ev.key === 'Escape' && state.open) { setOpen(false); return; }
    var id = ev.target && ev.target.id;
    if (ev.key === 'Enter') {
      if (id === 'dwEmail') { ev.preventDefault(); emailNext(); }
      else if (id === 'dwMsg' && (ev.ctrlKey || ev.metaKey)) { ev.preventDefault(); sendEmail(); }
    }
  }

  function init() {
    root = document.createElement('div');
    root.className = 'dw-root';
    root.id = 'dwRoot';
    root.innerHTML = TPL;
    var footer = document.querySelector('footer.site-footer');
    if (footer && footer.parentNode) footer.parentNode.insertBefore(root, footer);
    else document.body.appendChild(root);
    launcher = root.querySelector('.dw-launcher');

    root.addEventListener('click', onClick);
    root.addEventListener('input', onInput);
    document.addEventListener('keydown', onKey);

    try {
      var mo = new MutationObserver(function () { var l = curLang(); if (l !== lastLang) { lastLang = l; refreshTexts(); } });
      mo.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
    } catch (e) {}
    document.addEventListener('i18n9:change', function () { lastLang = curLang(); refreshTexts(); });

    refreshTexts();
    openTab('home');

    paintBubble();
    setInterval(function () { bubIdx = (bubIdx + 1) % BUB.length; paintBubble(); }, 4600);
    updateReveal();
    window.addEventListener('scroll', updateReveal, { passive: true });
    window.addEventListener('resize', updateReveal);
    window.addEventListener('load', updateReveal);

    /* #regBox 로 들어온 경우(다른 페이지에서 '등록 폼으로 가기') 캐릭터 패널을 펼친다 */
    if (location.hash === '#regBox' || location.hash === '#regForm') {
      var openReg = function () {
        var b = document.getElementById('regBox');
        if (!b) return;
        if (b.tagName === 'DETAILS') b.open = true;
        else if (typeof window.dmOpenReg === 'function') window.dmOpenReg();
      };
      if (document.readyState === 'complete') openReg(); else window.addEventListener('load', openReg);
    }
  }

  if (document.body) init();
  else document.addEventListener('DOMContentLoaded', init);
})();
