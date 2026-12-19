/* DOMINION 고객센터 위젯 (v55 · 2026-12-20) — 페이지 아래(푸터 위) 6번 캐릭터 도크 + 슬림 다크 글래스 패널.
   구성: 상단 헤더 + 2탭(문의·삭제 요청 / 도움말) — 문의 폼(POST /api/contact · Resend) + 접힘 FAQ.
   페이지 언어(documentElement.lang · i18n9:change)를 따라 9개국어로 바뀐다. 스타일은 /support-widget.css */
(function () {
  'use strict';
  if (window.__DOMINION_WIDGET__) return;
  window.__DOMINION_WIDGET__ = true;

  var LANGS = ['ko', 'en', 'ja', 'zh-TW', 'es', 'ar', 'hi', 'pt', 'fr'];

  /* 9개국어 사전: [ko, en, ja, zh-TW, es, ar, hi, pt, fr] */
  var K = {
    'launcher': ['도움말 · 문의', 'Help & support', 'ヘルプ・お問い合わせ', '說明・聯絡', 'Ayuda y contacto', 'المساعدة والدعم', 'मदद और संपर्क', 'Ajuda e contato', 'Aide et assistance'],
    'close': ['닫기', 'Close', '閉じる', '關閉', 'Cerrar', 'إغلاق', 'बंद करें', 'Fechar', 'Fermer'],
    'title': ['고객센터', 'Support', 'サポート', '客服中心', 'Soporte', 'الدعم', 'सहायता', 'Suporte', 'Assistance'],
    'tab.form': ['문의 · 삭제 요청', 'Contact · Removal', 'お問い合わせ・削除依頼', '聯絡・刪除申請', 'Contacto · Eliminación', 'تواصل · طلب حذف', 'संपर्क · हटाने का अनुरोध', 'Contato · Remoção', 'Contact · Suppression'],
    'tab.help': ['도움말', 'Help', 'ヘルプ', '說明', 'Ayuda', 'المساعدة', 'मदद', 'Ajuda', 'Aide'],
    'form.lead': ['문의나 코드 삭제 요청을 남겨 주세요. 회신은 입력하신 이메일로 드립니다.',
      'Leave a question or a code removal request. We reply to the email you enter.',
      'お問い合わせやコード削除のご依頼をどうぞ。ご入力のメールに返信します。',
      '歡迎留下詢問或邀請碼刪除申請，我們會回覆到您填寫的電子郵件。',
      'Deja tu consulta o solicitud de borrado de un código. Responderemos al correo que indiques.',
      'اترك سؤالك أو طلب حذف كود. سنرد على البريد الإلكتروني الذي تدخله.',
      'सवाल या कोड हटाने का अनुरोध यहाँ लिखें। जवाब आपके दिए ईमेल पर दिया जाएगा।',
      'Deixe sua dúvida ou pedido de remoção de código. Respondemos no e-mail informado.',
      'Laissez une question ou une demande de suppression de code. Nous répondons à l’adresse indiquée.'],
    'form.note': ['코드 삭제는 카드의 ‘삭제’ 버튼으로도 바로 할 수 있습니다(등록한 브라우저는 바로, 다른 기기는 삭제 비밀번호 필요).',
      'You can also delete a code with the “Delete” button on its card (instantly in the browser that posted it; a delete password elsewhere).',
      'コードはカードの「削除」ボタンからも削除できます（投稿したブラウザではそのまま、別の端末では削除パスワードが必要）。',
      '也可以直接按邀請碼卡片上的「刪除」按鈕（張貼的瀏覽器可直接刪除，其他裝置需輸入刪除密碼）。',
      'También puedes borrar un código con el botón «Eliminar» de su tarjeta (al instante en el navegador que lo publicó; en otro equipo hace falta la contraseña de borrado).',
      'يمكنك أيضًا حذف الكود من زر «حذف» على بطاقته (فورًا في المتصفح الذي نشره، وكلمة مرور الحذف من جهاز آخر).',
      'कोड को उसके कार्ड पर «हटाएँ» बटन से भी हटा सकते हैं (जिस ब्राउज़र से पोस्ट किया था वहाँ तुरंत, दूसरे डिवाइस पर हटाने का पासवर्ड चाहिए)।',
      'Você também pode excluir um código pelo botão “Excluir” no cartão (na hora no navegador que postou; em outro aparelho é preciso a senha de exclusão).',
      'Vous pouvez aussi supprimer un code via le bouton « Supprimer » de sa carte (immédiat dans le navigateur qui l’a publié ; mot de passe requis sur un autre appareil).'],
    'form.again': ['새 문의 보내기', 'Send another', '別のお問い合わせを送る', '再傳送一則', 'Enviar otra consulta', 'أرسل رسالة أخرى', 'एक और संदेश भेजें', 'Enviar outra mensagem', 'Envoyer un autre message'],
    'em.email': ['이메일', 'Email', 'メールアドレス', '電子郵件', 'Correo electrónico', 'البريد الإلكتروني', 'ईमेल', 'E-mail', 'E-mail'],
    'em.email.ph': ['email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com', 'email@example.com'],
    'em.msg': ['문의 내용', 'Message', 'お問い合わせ内容', '詢問內容', 'Mensaje', 'الرسالة', 'संदेश', 'Mensagem', 'Message'],
    'em.msg.ph': ['무엇을 도와드릴까요? (삭제 요청 시 서비스명과 코드를 적어 주세요)',
      'How can we help? (for removal, include the service and code)',
      'どのようなご用件ですか？（削除依頼はサービス名とコードをご記入ください）',
      '需要什麼協助？（刪除申請請附上服務名稱與邀請碼）',
      '¿En qué podemos ayudarte? (para borrar, incluye el servicio y el código)',
      'كيف يمكننا مساعدتك؟ (لطلب الحذف اذكر الخدمة والكود)',
      'हम कैसे मदद कर सकते हैं? (हटाने के लिए सेवा और कोड लिखें)',
      'Como podemos ajudar? (para remoção, inclua o serviço e o código)',
      'Comment pouvons-nous vous aider ? (pour une suppression, indiquez le service et le code)'],
    'em.send': ['보내기', 'Send', '送信', '傳送', 'Enviar', 'إرسال', 'भेजें', 'Enviar', 'Envoyer'],
    'em.sending': ['보내는 중…', 'Sending…', '送信中…', '傳送中…', 'Enviando…', 'جارٍ الإرسال…', 'भेजा जा रहा है…', 'Enviando…', 'Envoi…'],
    'em.ok': ['문의가 접수되었습니다. 회신은 입력하신 이메일로 드립니다.', 'Your message has been received. We’ll reply to the email you entered.', 'お問い合わせを受け付けました。ご入力のメールに返信します。', '已收到您的訊息，我們會回覆到您填寫的電子郵件。', 'Hemos recibido tu mensaje. Responderemos al correo que indicaste.', 'تم استلام رسالتك. سنرد على البريد الإلكتروني الذي أدخلته.', 'आपका संदेश मिल गया है। हम आपके दिए ईमेल पर जवाब देंगे।', 'Recebemos sua mensagem. Vamos responder no e-mail informado.', 'Votre message a bien été reçu. Nous répondrons à l’adresse indiquée.'],
    'em.ok.mail': ['문의가 접수되었습니다. 회신은 입력하신 이메일로 드립니다. 답장이 없다면 support@dominionai.kr 로 메일 주세요.', 'Your message has been received. We’ll reply to the email you entered — if you don’t hear back, email support@dominionai.kr.', 'お問い合わせを受け付けました。ご入力のメールに返信します。返信がない場合は support@dominionai.kr までご連絡ください。', '已收到您的訊息，我們會回覆到您填寫的電子郵件。若沒有收到回覆，請寄信至 support@dominionai.kr。', 'Hemos recibido tu mensaje. Responderemos al correo indicado; si no recibes respuesta, escribe a support@dominionai.kr.', 'تم استلام رسالتك. سنرد على البريد الذي أدخلته؛ وإذا لم يصلك رد فاكتب إلى support@dominionai.kr.', 'आपका संदेश मिल गया है। हम आपके दिए ईमेल पर जवाब देंगे — जवाब न मिले तो support@dominionai.kr पर ईमेल करें।', 'Recebemos sua mensagem. Vamos responder no e-mail informado — se não receber resposta, escreva para support@dominionai.kr.', 'Votre message a été reçu. Nous répondrons à l’adresse indiquée — sans réponse, écrivez à support@dominionai.kr.'],
    'em.err.email': ['이메일 주소를 확인해 주세요.', 'Please check the email address.', 'メールアドレスをご確認ください。', '請確認電子郵件地址。', 'Revisa la dirección de correo.', 'يرجى التحقق من عنوان البريد الإلكتروني.', 'कृपया ईमेल पता जाँचें।', 'Confira o endereço de e-mail.', 'Veuillez vérifier l’adresse e-mail.'],
    'em.err.msg': ['문의 내용을 5자 이상 적어 주세요.', 'Please write at least 5 characters.', 'お問い合わせ内容を5文字以上で入力してください。', '請至少填寫 5 個字元。', 'Escribe al menos 5 caracteres.', 'اكتب 5 أحرف على الأقل.', 'कम से कम 5 अक्षर लिखें।', 'Escreva pelo menos 5 caracteres.', 'Écrivez au moins 5 caractères.'],
    'em.err.rate': ['잠시 후 다시 시도해 주세요.', 'Please try again in a moment.', 'しばらくしてから再度お試しください。', '請稍後再試一次。', 'Inténtalo de nuevo en unos momentos.', 'يرجى المحاولة مرة أخرى بعد قليل.', 'कृपया थोड़ी देर बाद फिर कोशिश करें।', 'Tente novamente em instantes.', 'Veuillez réessayer dans un instant.'],
    'em.err.generic': ['보내지 못했습니다. 잠시 후 다시 시도하거나 support@dominionai.kr 로 메일 주세요.', 'Could not send. Try again in a moment or email support@dominionai.kr.', '送信できませんでした。しばらくしてから再試行するか、support@dominionai.kr までメールしてください。', '傳送失敗。請稍後再試，或寄信至 support@dominionai.kr。', 'No se pudo enviar. Inténtalo de nuevo o escribe a support@dominionai.kr.', 'تعذّر الإرسال. حاول مرة أخرى أو راسل support@dominionai.kr.', 'भेजा नहीं जा सका। थोड़ी देर बाद फिर कोशिश करें या support@dominionai.kr पर ईमेल करें।', 'Não foi possível enviar. Tente novamente ou escreva para support@dominionai.kr.', 'Envoi impossible. Réessayez ou écrivez à support@dominionai.kr.'],

    'faq.1.t': ['코드 등록 방법', 'How to post a code', 'コードの登録方法', '如何張貼邀請碼', 'Cómo publicar un código', 'كيفية نشر كود', 'कोड कैसे पोस्ट करें', 'Como postar um código', 'Comment publier un code'],
    'faq.1.b': ['메인 화면의 등록 폼에서 서비스와 초대코드(또는 초대 링크)만 넣으면 로그인 없이 바로 올라갑니다. AI 에이전트뿐 아니라 초대코드·초대링크가 있는 서비스면 ‘직접 입력’으로 등록할 수 있습니다. 혜택·남은 횟수·닉네임·삭제 비밀번호는 ‘상세 입력’에서 선택적으로 넣을 수 있고, 닉네임을 비우면 익명으로 표시됩니다. 등록은 IP당 24시간에 1회만 가능합니다.',
      'Enter a service and an invite code (or invite link) in the post form on the main page — it goes up right away with no login. Besides AI agents, any service with an invite code or link can be posted via “Enter manually”. Benefit, uses left, nickname and delete password are optional under “Details”; an empty nickname shows as anonymous. One post per IP every 24 hours.',
      'メイン画面の投稿フォームにサービスと招待コード（または招待リンク）を入れるだけで、ログインなしでそのまま掲載されます。AI エージェントに限らず、招待コード・招待リンクがあるサービスなら「直接入力」で投稿できます。特典・残り回数・ニックネーム・削除パスワードは「詳細入力」で任意に記入でき、ニックネームが空欄なら匿名表示です。投稿は IP ごとに24時間に1回まで。',
      '在主畫面的張貼表單輸入服務與邀請碼（或邀請連結），免登入即可直接上架。不只 AI 代理，只要是有邀請碼或邀請連結的服務都能以「直接輸入」張貼。優惠、剩餘次數、暱稱、刪除密碼可在「詳細輸入」選填；暱稱留空以匿名顯示。每個 IP 每 24 小時限張貼 1 次。',
      'Escribe el servicio y el código (o enlace de invitación) en el formulario de la página principal y se publica al instante, sin iniciar sesión. Además de agentes de IA, cualquier servicio con código o enlace de invitación puede publicarse con “Introducir manualmente”. Beneficio, usos restantes, apodo y contraseña de borrado son opcionales en “Detalles”; un apodo vacío se muestra como anónimo. Solo una publicación por IP cada 24 horas.',
      'أدخل الخدمة والكود (أو رابط الدعوة) في نموذج النشر بالصفحة الرئيسية ليظهر الكود فورًا دون تسجيل دخول. وإلى جانب وكلاء الذكاء الاصطناعي، يمكن نشر أي خدمة لديها كود أو رابط دعوة عبر «إدخال يدوي». المكافأة والعدد المتبقي والاسم المستعار وكلمة مرور الحذف اختيارية في «تفاصيل»، والاسم الفارغ يظهر مجهولًا. يُسمح بمنشور واحد لكل IP كل 24 ساعة.',
      'मुख्य पेज के पोस्ट फ़ॉर्म में सेवा और इनवाइट कोड (या इनवाइट लिंक) डालें — बिना लॉगिन के तुरंत लिस्ट में आ जाता है। AI एजेंट ही नहीं, इनवाइट कोड या लिंक वाली कोई भी सेवा «स्वयं लिखें» से पोस्ट हो सकती है। फ़ायदा, बची संख्या, उपनाम और हटाने का पासवर्ड «विवरण» में वैकल्पिक हैं; उपनाम खाली हो तो अनाम दिखता है। हर IP से 24 घंटे में एक पोस्ट।',
      'Informe o serviço e o código (ou link de convite) no formulário da página principal e ele entra na hora, sem login. Além de agentes de IA, qualquer serviço com código ou link de convite pode ser postado em “Inserir manualmente”. Benefício, usos restantes, apelido e senha de exclusão são opcionais em “Detalhes”; apelido vazio aparece como anônimo. Um post por IP a cada 24 horas.',
      'Saisissez un service et un code (ou lien d’invitation) dans le formulaire de la page d’accueil : il est publié aussitôt, sans compte. Outre les agents IA, tout service disposant d’un code ou lien d’invitation peut être publié via « Saisie manuelle ». Avantage, utilisations restantes, pseudo et mot de passe de suppression sont facultatifs dans « Détails » ; un pseudo vide s’affiche en anonyme. Une publication par IP toutes les 24 heures.'],
    'faq.2.t': ['만료 신고 — 1회면 다음날 삭제', 'Expiry report — one click, removed next day', '期限切れ報告 — 1回で翌日削除', '到期回報 — 一次即隔日刪除', 'Reporte de caducidad — una vez y se borra al día siguiente', 'بلاغ الانتهاء — مرة واحدة ويُحذف في اليوم التالي', 'समय-सीमा रिपोर्ट — एक बार, अगले दिन हटेगा', 'Denúncia de expiração — uma vez e exclui no dia seguinte', 'Signalement d’expiration — un clic, supprimé le lendemain'],
    'faq.2.b': ['카드의 ‘만료 신고’를 1번 누르면 접수 시점부터 24시간(다음날) 뒤 해당 코드가 자동으로 삭제됩니다. 이미 신고된 코드에 다시 누르면 중복으로 세지 않고 남은 시간만 안내합니다.',
      'Press “Report expired” once on a card and the code is removed automatically 24 hours (the next day) after the report. Pressing it again on an already reported code does not count twice and only shows the time remaining.',
      'カードの「期限切れ報告」を1回押すと、受付から24時間後（翌日）にそのコードが自動で削除されます。すでに報告済みのコードをもう一度押しても重複には数えず、残り時間だけを表示します。',
      '按一次卡片上的「到期回報」，該邀請碼會在通報後 24 小時（隔日）自動刪除。對已回報的邀請碼再按一次不會重複計算，只顯示剩餘時間。',
      'Pulsa una vez «Reportar caducado» en una tarjeta y el código se elimina automáticamente 24 horas (al día siguiente) después del reporte. Si lo pulsas de nuevo en un código ya reportado, no cuenta dos veces y solo muestra el tiempo restante.',
      'اضغط «الإبلاغ عن انتهاء» مرة واحدة على البطاقة ليُحذف الكود تلقائيًا بعد 24 ساعة (في اليوم التالي) من البلاغ. وإذا ضغطت مجددًا على كود مُبلَّغ عنه فلا يُحتسب مرتين، بل يظهر الوقت المتبقي فقط.',
      'कार्ड पर «समय-सीमा रिपोर्ट» एक बार दबाने पर वह कोड रिपोर्ट के 24 घंटे (अगले दिन) बाद अपने आप हट जाता है। पहले से रिपोर्ट किए गए कोड पर दोबारा दबाने पर दोहरी गिनती नहीं होती, सिर्फ़ बचा समय दिखता है।',
      'Pressione “Denunciar expirado” uma vez no cartão e o código é excluído automaticamente 24 horas (no dia seguinte) após a denúncia. Pressionar de novo em um código já denunciado não conta duas vezes e só mostra o tempo restante.',
      'Appuyez une fois sur « Signaler expiré » sur une carte : le code est supprimé automatiquement 24 heures (le lendemain) après le signalement. Appuyer à nouveau sur un code déjà signalé ne compte pas deux fois et affiche seulement le temps restant.'],
    'faq.3.t': ['자동 만료 — 등록 후 7일', 'Auto-expiry — 7 days after posting', '自動削除 — 投稿から7日', '自動到期 — 張貼後 7 天', 'Caducidad automática — 7 días tras publicar', 'انتهاء تلقائي — بعد 7 أيام من النشر', 'स्वतः समाप्ति — पोस्ट करने के 7 दिन बाद', 'Expiração automática — 7 dias após postar', 'Expiration automatique — 7 jours après publication'],
    'faq.3.b': ['등록된 코드는 등록 시각부터 7일이 지나면 자동으로 삭제됩니다. 아직 쓸 수 있는 코드는 7일 안에 내려 주세요.',
      'Posted codes are removed automatically 7 days after posting. Take down codes that no longer work before the 7 days are up.',
      '投稿されたコードは投稿から7日が過ぎると自動で削除されます。使えなくなったコードは7日以内に下げてください。',
      '張貼的邀請碼會在張貼後滿 7 天自動刪除。已失效的邀請碼請在 7 天內下架。',
      'Los códigos publicados se eliminan automáticamente 7 días después de publicarse. Retira los que ya no funcionen antes de que pasen los 7 días.',
      'تُحذف الأكواد المنشورة تلقائيًا بعد 7 أيام من نشرها. أزل الأكواد التي لم تعد تعمل قبل انقضاء المدة.',
      'पोस्ट किए गए कोड पोस्ट करने के 7 दिन बाद अपने आप हट जाते हैं। जो कोड काम न करें उन्हें 7 दिन के भीतर हटा दें।',
      'Os códigos postados são excluídos automaticamente 7 dias após a publicação. Remova os que não funcionam mais antes disso.',
      'Les codes publiés sont supprimés automatiquement 7 jours après leur publication. Retirez ceux qui ne fonctionnent plus d’ici là.'],
    'faq.4.t': ['삭제 비밀번호 · 바로 삭제', 'Delete password · remove anytime', '削除パスワード・その場で削除', '刪除密碼・立即刪除', 'Contraseña de borrado · eliminar al momento', 'كلمة مرور الحذف · حذف فوري', 'हटाने का पासवर्ड · तुरंत हटाना', 'Senha de exclusão · excluir na hora', 'Mot de passe de suppression · suppression immédiate'],
    'faq.4.b': ['등록할 때 ‘상세 입력’에서 삭제 비밀번호를 넣으면 다른 기기·브라우저에서도 카드의 ‘삭제’ 버튼에 비밀번호를 입력해 바로 지울 수 있습니다. 비밀번호를 넣지 않아도 등록한 브라우저에는 삭제 토큰이 저장되어 ‘삭제’ 버튼이 바로 동작합니다.',
      'If you set a delete password under “Details” when posting, you can remove the code from any device or browser by entering it in the card’s “Delete” button. Even without a password, the browser that posted the code keeps a delete token, so its “Delete” button works right away.',
      '投稿時に「詳細入力」で削除パスワードを設定すると、別の端末・ブラウザからもカードの「削除」ボタンにパスワードを入れてすぐ削除できます。パスワードを入れなくても、投稿したブラウザには削除トークンが保存され「削除」ボタンがそのまま使えます。',
      '張貼時在「詳細輸入」設定刪除密碼，之後在其他裝置或瀏覽器也能於卡片的「刪除」按鈕輸入密碼直接刪除。就算沒設密碼，張貼的瀏覽器也會儲存刪除權杖，按「刪除」即可直接移除。',
      'Si pones una contraseña de borrado en “Detalles” al publicar, podrás borrar el código desde cualquier equipo o navegador introduciéndola en el botón «Eliminar» de la tarjeta. Aunque no pongas contraseña, el navegador que lo publicó guarda un token de borrado y su botón «Eliminar» funciona directamente.',
      'إذا وضعت كلمة مرور للحذف في «تفاصيل» عند النشر، يمكنك حذف الكود من أي جهاز أو متصفح بإدخالها في زر «حذف» على البطاقة. وحتى بدون كلمة مرور، يحفظ المتصفح الذي نشر الكود رمز حذف فزر «حذف» لديه يعمل مباشرة.',
      'पोस्ट करते समय «विवरण» में हटाने का पासवर्ड रखने पर आप किसी भी डिवाइस या ब्राउज़र से कार्ड के «हटाएँ» बटन में पासवर्ड डालकर सीधे हटा सकते हैं। पासवर्ड न रखने पर भी जिस ब्राउज़र से पोस्ट किया था वहाँ हटाने का टोकन सेव रहता है, इसलिए «हटाएँ» बटन सीधे काम करता है।',
      'Se você definir uma senha de exclusão em “Detalhes” ao postar, pode remover o código de qualquer aparelho ou navegador digitando-a no botão “Excluir” do cartão. Mesmo sem senha, o navegador que postou guarda um token de exclusão, então o botão “Excluir” funciona na hora.',
      'Si vous définissez un mot de passe de suppression dans « Détails » lors de la publication, vous pouvez supprimer le code depuis n’importe quel appareil ou navigateur en le saisissant dans le bouton « Supprimer » de la carte. Sans mot de passe, le navigateur qui a publié le code garde un jeton de suppression : son bouton « Supprimer » fonctionne directement.'],
    'faq.5.t': ['재등록 — 24시간 이후', 'Re-posting — after 24 hours', '再投稿 — 24時間後から', '重新張貼 — 24 小時後', 'Volver a publicar — tras 24 horas', 'إعادة النشر — بعد 24 ساعة', 'फिर से पोस्ट करना — 24 घंटे बाद', 'Republicar — após 24 horas', 'Republication — après 24 heures'],
    'faq.5.b': ['같은 서비스는 24시간이 지난 뒤 다시 등록할 수 있으며, 재등록하면 기존 코드는 새 코드로 교체됩니다.',
      'The same service can be posted again after 24 hours; re-posting replaces the old code with the new one.',
      '同じサービスは24時間後に再投稿でき、再投稿すると既存コードは新しいコードに差し替わります。',
      '同一服務 24 小時後可重新張貼；重新張貼時舊邀請碼會被新邀請碼替換。',
      'El mismo servicio puede volver a publicarse tras 24 horas; al hacerlo, el código anterior se reemplaza por el nuevo.',
      'يمكن إعادة نشر الخدمة نفسها بعد 24 ساعة، وعندها يُستبدل الكود القديم بالكود الجديد.',
      'वही सेवा 24 घंटे बाद फिर से पोस्ट की जा सकती है; पुनः पोस्ट करने पर पुराना कोड नए कोड से बदल जाता है।',
      'O mesmo serviço pode ser postado novamente após 24 horas; ao repostar, o código antigo é substituído pelo novo.',
      'Le même service peut être publié de nouveau après 24 heures ; l’ancien code est alors remplacé par le nouveau.'],
    'faq.6.t': ['도움이 필요할 때', 'When you need help', 'お困りのときは', '需要協助時', 'Cuando necesites ayuda', 'عندما تحتاج إلى مساعدة', 'जब मदद चाहिए', 'Quando precisar de ajuda', 'En cas de besoin'],
    'faq.6.b': ['위 ‘문의 · 삭제 요청’ 탭에서 메시지를 보내 주시면 support@dominionai.kr 로 접수되어 이메일로 회신드립니다. support@dominionai.kr 로 직접 보내셔도 됩니다.',
      'Send a message from the “Contact · Removal” tab above — it reaches support@dominionai.kr and we reply by email. You can also email support@dominionai.kr directly.',
      '上の「お問い合わせ・削除依頼」タブから送信してください。support@dominionai.kr に届き、メールで返信します。support@dominionai.kr へ直接メールされても構いません。',
      '請從上方「聯絡・刪除申請」分頁傳送訊息，會寄達 support@dominionai.kr 並以電子郵件回覆。也可以直接寄信到 support@dominionai.kr。',
      'Envía un mensaje desde la pestaña «Contacto · Eliminación»: llega a support@dominionai.kr y respondemos por correo. También puedes escribir directamente a support@dominionai.kr.',
      'أرسل رسالة من تبويب «تواصل · طلب حذف» أعلاه، فهي تصل إلى support@dominionai.kr ونرد بالبريد الإلكتروني. ويمكنك أيضًا المراسلة مباشرة على support@dominionai.kr.',
      'ऊपर के «संपर्क · हटाने का अनुरोध» टैब से संदेश भेजें — वह support@dominionai.kr पर पहुँचता है और हम ईमेल से जवाब देते हैं। आप सीधे support@dominionai.kr पर भी ईमेल कर सकते हैं।',
      'Envie uma mensagem pela aba “Contato · Remoção” acima — ela chega a support@dominionai.kr e respondemos por e-mail. Você também pode escrever direto para support@dominionai.kr.',
      'Envoyez un message depuis l’onglet « Contact · Suppression » ci-dessus : il arrive à support@dominionai.kr et nous répondons par e-mail. Vous pouvez aussi écrire directement à support@dominionai.kr.'],

    'bub.1': ['문의·삭제 요청은 여기로 보내주세요.', 'Questions and removals? Send them here.', 'お問い合わせ・削除依頼はこちらへ。', '詢問與刪除申請請從這裡送。', 'Consultas y borrados, aquí.', 'الاستفسارات وطلبات الحذف من هنا.', 'सवाल और हटाने का अनुरोध यहीं भेजें।', 'Dúvidas e remoções, aqui.', 'Questions et suppressions, c’est ici.'],
    'bub.2': ['코드는 7일 뒤 자동으로 삭제돼요.', 'Codes expire automatically after 7 days.', 'コードは7日後に自動で消えます。', '邀請碼 7 天後自動刪除。', 'Los códigos caducan a los 7 días.', 'تنتهي الأكواد تلقائيًا بعد 7 أيام.', 'कोड 7 दिन बाद अपने आप हट जाते हैं।', 'Os códigos expiram após 7 dias.', 'Les codes expirent après 7 jours.'],
    'bub.3': ['도움말도 여기서 확인하세요.', 'Check the help topics here.', 'ヘルプもここでどうぞ。', '也可以在這裡查看說明。', 'Mira la ayuda aquí.', 'اطّلع على المساعدة هنا.', 'मदद भी यहीं देखें।', 'Veja a ajuda aqui.', 'Retrouvez l’aide ici.']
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
  function esc(s) { return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'); }

  var SVG_OPEN = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';
  var IC = {
    x: SVG_OPEN + '<path d="M6 6l12 12M18 6L6 18"/></svg>',
    chev: SVG_OPEN + '<path d="M6 9l6 6 6-6"/></svg>',
    check: SVG_OPEN + '<path d="M5 12.6l4.4 4.4L19 7.6"/></svg>',
    mark: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 2.8l2.2 6.4 6.4 2.2-6.4 2.2-2.2 6.4-2.2-6.4-6.4-2.2 6.4-2.2z" fill="currentColor"/></svg>'
  };

  var TPL = [
    '<div class="dw-panel" role="dialog" aria-modal="false" aria-label="DOMINION Support" aria-hidden="true">',
    '  <div class="dw-head">',
    '    <span class="dw-brand"><span class="dw-mark">', IC.mark, '</span>DOMINION</span>',
    '    <span class="dw-title" data-w="title"></span>',
    '    <button type="button" class="dw-icon" data-act="close" data-waria="close">', IC.x, '</button>',
    '  </div>',
    '  <nav class="dw-tabs" role="tablist">',
    '    <button type="button" class="dw-tab dw-on" data-tab="form" role="tab" aria-selected="true"><span data-w="tab.form"></span></button>',
    '    <button type="button" class="dw-tab" data-tab="help" role="tab" aria-selected="false"><span data-w="tab.help"></span></button>',
    '  </nav>',
    '  <section class="dw-view" data-view="form">',
    '    <div class="dw-form-wrap" id="dwFormWrap">',
    '      <p class="dw-lead" data-w="form.lead"></p>',
    '      <form class="dw-form" id="dwForm" novalidate>',
    '        <label class="dw-lbl" for="dwEmail" data-w="em.email"></label>',
    '        <input id="dwEmail" type="email" inputmode="email" autocomplete="email" maxlength="254" data-wph="em.email.ph" />',
    '        <label class="dw-lbl" for="dwMsg" data-w="em.msg"></label>',
    '        <textarea id="dwMsg" rows="4" maxlength="2000" data-wph="em.msg.ph"></textarea>',
    '        <input type="text" id="dwHp" class="dw-hp" tabindex="-1" autocomplete="off" aria-hidden="true" />',
    '        <div class="dw-err" id="dwErr" role="alert" hidden></div>',
    '        <button type="submit" class="dw-send" id="dwSend"><span data-w="em.send"></span></button>',
    '      </form>',
    '      <p class="dw-note" data-w="form.note"></p>',
    '    </div>',
    '    <div class="dw-done" id="dwDone" hidden>',
    '      <span class="dw-done-ic">', IC.check, '</span>',
    '      <p class="dw-done-tx" id="dwDoneTx"></p>',
    '      <button type="button" class="dw-again" data-act="again" data-w="form.again"></button>',
    '    </div>',
    '  </section>',
    '  <section class="dw-view" data-view="help" hidden>',
    '    <div class="dw-faq" id="dwFaq"></div>',
    '  </section>',
    '</div>',
    '<div class="dw-dock">',
    '  <div class="dw-bubble" id="dwBubble" role="status" aria-live="polite"></div>',
    '  <button type="button" class="dw-launcher" data-act="toggle" aria-haspopup="dialog" aria-expanded="false">',
    '    <img class="dw-char" src="/assets/char-sup-06.webp" width="480" height="600" alt="" draggable="false" decoding="async" />',
    '  </button>',
    '</div>'
  ].join('');

  var root, launcher, bubIdx = 0;
  var state = { open: false, tab: 'form', formT0: 0, faqOpen: -1, sending: false };
  var lastLang = curLang();
  var FAQ_N = 6;

  function q(sel) { return root.querySelector(sel); }
  function qa(sel) { return root.querySelectorAll(sel); }
  function el(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }

  function renderFaq() {
    var box = q('#dwFaq'); if (!box) return;
    var h = '';
    for (var i = 1; i <= FAQ_N; i++) {
      var on = state.faqOpen === i;
      h += '<div class="dw-faq-i' + (on ? ' dw-on' : '') + '" data-faq="' + i + '">';
      h += '<button type="button" class="dw-faq-q" data-act="faq" data-faq="' + i + '" aria-expanded="' + (on ? 'true' : 'false') + '"><span>' + esc(t('faq.' + i + '.t')) + '</span>' + IC.chev + '</button>';
      if (on) h += '<div class="dw-faq-a">' + esc(t('faq.' + i + '.b')) + '</div>';
      h += '</div>';
    }
    box.innerHTML = h;
  }

  function showErr(msg) {
    var er = q('#dwErr'); if (!er) return;
    er.textContent = msg || '';
    er.hidden = !msg;
  }

  function paintBubble() {
    var b = q('#dwBubble');
    if (b) b.textContent = t('bub.' + ((bubIdx % 3) + 1));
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
    renderFaq();
    var er = q('#dwErr'); if (er && !er.hidden) er.textContent = t('em.err.generic');
    if (state.sending) { var sb = q('#dwSend span'); if (sb) sb.textContent = t('em.sending'); }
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

  function openTab(tab) {
    state.tab = (tab === 'help') ? 'help' : 'form';
    var views = qa('.dw-view'), i;
    for (i = 0; i < views.length; i++) views[i].hidden = views[i].getAttribute('data-view') !== state.tab;
    var tabs = qa('.dw-tab');
    for (i = 0; i < tabs.length; i++) {
      var on = tabs[i].getAttribute('data-tab') === state.tab;
      tabs[i].classList.toggle('dw-on', on);
      tabs[i].setAttribute('aria-selected', on ? 'true' : 'false');
    }
    if (state.tab === 'form') { if (!state.formT0) state.formT0 = Date.now(); renderFaq(); }
    if (state.tab === 'help') renderFaq();
  }

  function resetForm() {
    var fw = q('#dwFormWrap'), done = q('#dwDone');
    if (fw) fw.hidden = false;
    if (done) done.hidden = true;
    var ms = q('#dwMsg'); if (ms) ms.value = '';
    showErr('');
    state.formT0 = Date.now();
    state.sending = false;
    var btn = q('#dwSend'); if (btn) btn.disabled = false;
    var sb = q('#dwSend span'); if (sb) sb.textContent = t('em.send');
  }

  function sendEmail() {
    if (state.sending) return;
    var em = q('#dwEmail'), ms = q('#dwMsg'), btn = q('#dwSend'), sb = q('#dwSend span');
    if (!em || !ms) return;
    var email = String(em.value || '').trim(), message = String(ms.value || '').trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email) || email.length > 254) { showErr(t('em.err.email')); try { em.focus(); } catch (e) {} return; }
    if (message.length < 5) { showErr(t('em.err.msg')); try { ms.focus(); } catch (e) {} return; }
    if (message.length > 2000) message = message.slice(0, 2000);
    showErr('');
    state.sending = true;
    if (btn) btn.disabled = true;
    if (sb) sb.textContent = t('em.sending');
    var hp = q('#dwHp');
    var payload = { email: email, message: message, hp: hp ? hp.value : '', t0: state.formT0 || 0, page: String(location.pathname || '/').slice(0, 160), lang: curLang() };
    fetch('/api/contact', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload) })
      .then(function (r) {
        return r.json().catch(function () { return null; }).then(function (d) { return { st: r.status, d: d || {} }; });
      })
      .then(function (res) {
        state.sending = false;
        if (btn) btn.disabled = false;
        if (sb) sb.textContent = t('em.send');
        var d = res.d;
        if (res.st === 200 && d.ok) {
          var tx = q('#dwDoneTx'); if (tx) tx.textContent = t(d.mailed === false ? 'em.ok.mail' : 'em.ok');
          var fw = q('#dwFormWrap'), done = q('#dwDone');
          if (fw) fw.hidden = true;
          if (done) done.hidden = false;
          var m2 = q('#dwMsg'); if (m2) m2.value = '';
          return;
        }
        var e = d.error;
        showErr(e === 'rate' ? t('em.err.rate') : (e === 'email' ? t('em.err.email') : ((e === 'short' || e === 'msg_short') ? t('em.err.msg') : t('em.err.generic'))));
      })
      .catch(function () {
        state.sending = false;
        if (btn) btn.disabled = false;
        if (sb) sb.textContent = t('em.send');
        showErr(t('em.err.generic'));
      });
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
      if (!state.formT0) state.formT0 = Date.now();
      renderFaq();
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
    else if (act === 'again') resetForm();
    else if (act === 'faq') {
      var i = parseInt(node.getAttribute('data-faq'), 10) || 0;
      state.faqOpen = state.faqOpen === i ? -1 : i;
      renderFaq();
    }
  }

  function onKey(ev) {
    if (ev.key === 'Escape' && state.open) { setOpen(false); return; }
    var id = ev.target && ev.target.id;
    if (ev.key === 'Enter' && (ev.ctrlKey || ev.metaKey) && id === 'dwMsg') { ev.preventDefault(); sendEmail(); }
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
    root.addEventListener('submit', function (ev) {
      if (ev.target && ev.target.id === 'dwForm') { ev.preventDefault(); sendEmail(); }
    });
    document.addEventListener('keydown', onKey);

    try {
      var mo = new MutationObserver(function () { var l = curLang(); if (l !== lastLang) { lastLang = l; refreshTexts(); } });
      mo.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
    } catch (e) {}
    document.addEventListener('i18n9:change', function () { lastLang = curLang(); refreshTexts(); });

    refreshTexts();
    openTab('form');
    state.formT0 = Date.now();

    setInterval(function () { bubIdx = (bubIdx + 1) % 3; paintBubble(); }, 4600);
    updateReveal();
    window.addEventListener('scroll', updateReveal, { passive: true });
    window.addEventListener('resize', updateReveal);
    window.addEventListener('load', updateReveal);
  }

  if (document.body) init();
  else document.addEventListener('DOMContentLoaded', init);
})();
