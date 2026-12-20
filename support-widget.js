/* DOMINION 고객센터 위젯 (v59 · 2026-12-20 메신저형 챗봇 + 운영자 메일 문의: 내용 → 이메일 순서)
   - 외부 LLM API 호출 없이 브라우저 안에서 무료로 답한다(9개국어).
   - 보드 실시간 현황은 GET /api/invites · GET /api/ai-stats 를 읽어 말풍선으로 답한다.
   - 운영자 문의/스폰서·제휴 문의/답할 수 없는 질문은 채팅 흐름에서 문의 내용(5자 이상)을 먼저,
     다음 단계로 이메일 주소를 받아 POST /api/contact 로 보낸다(t0 ≥ 1.2s · hp 허니팟 · mailed 확인).
   - 페이지 언어(documentElement.lang · i18n9:change)를 따라 9개국어로 바뀐다. 스타일은 /support-widget.css */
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
    'online': ['자동 응답', 'Auto-reply', '自動応答', '自動回覆', 'Respuesta automática', 'رد تلقائي', 'स्वतः उत्तर', 'Resposta automática', 'Réponse auto'],
    'input.ph': ['메시지를 입력하세요…', 'Type a message…', 'メッセージを入力…', '輸入訊息…', 'Escribe un mensaje…', 'اكتب رسالة…', 'संदेश लिखें…', 'Digite uma mensagem…', 'Écrivez un message…'],
    'email.ph': ['답변받으실 이메일 주소', 'Your email for our reply', '返信先メールアドレス', '接收回覆的電子郵件', 'Tu correo para la respuesta', 'بريدك للرد', 'जवाब के लिए आपका ईमेल', 'Seu e-mail para a resposta', 'Votre e-mail pour la réponse'],
    'msg.ph': ['문의 내용을 입력하세요 (5자 이상)', 'Type your message (at least 5 characters)', 'お問い合わせ内容を入力（5文字以上）', '輸入詢問內容（至少 5 個字）', 'Escribe tu mensaje (mín. 5 caracteres)', 'اكتب رسالتك (5 أحرف على الأقل)', 'संदेश लिखें (कम से कम 5 अक्षर)', 'Digite sua mensagem (mín. 5 caracteres)', 'Votre message (5 caractères minimum)'],
    'send': ['보내기', 'Send', '送信', '傳送', 'Enviar', 'إرسال', 'भेजें', 'Enviar', 'Envoyer'],

    'bub.1': ['문의는… 어, 로봇들이 받아요.', 'Questions… ah, the robots handle those.', 'お問い合わせは…あ、ロボットが受け取ります。', '詢問…啊，是由機器人來接收。', 'Las consultas… ah, las reciben los robots.', 'الاستفسارات… آه، الروبوتات تستقبلها.', 'सवाल… अरे, रोबोट ही लेते हैं।', 'Dúvidas… ah, os robôs recebem.', 'Les questions… euh, ce sont les robots qui les reçoivent.'],
    'bub.2': ['종이로 받아서 전달합니다.', 'They take them on paper and pass them along.', '紙で受け取って届けます。', '它們會用紙張收下再轉交。', 'Las reciben en papel y las pasan.', 'تستلمها على ورق ثم تمرّرها.', 'वे कागज़ पर लेकर आगे बढ़ाते हैं।', 'Eles recebem no papel e repassam.', 'Ils les reçoivent sur papier et les transmettent.'],
    'bub.3': ['이메일로 보내주세요.', 'Please send us an email.', 'メールでお送りください。', '請寄電子郵件給我們。', 'Escríbenos un correo.', 'أرسل لنا بريدًا إلكترونيًا.', 'हमें ईमेल भेजें।', 'Envie um e-mail para nós.', 'Écrivez-nous par e-mail.'],

    'greet': ['안녕하세요! DOMINION 고객센터예요. 보드 현황, 코드 규칙, 스폰서·제휴, 다른 보드·API를 바로 알려드려요. 아래 질문을 눌러도 돼요.',
      'Hi! This is DOMINION Support. I can answer board stats, code rules, sponsors, and the other boards & API right away. Tap a question below or type your own.',
      'こんにちは！DOMINION サポートです。ボードの状況、コードのルール、スポンサー・提携、他のボード・API をすぐにご案内します。下の質問を押しても大丈夫です。',
      '您好！這裡是 DOMINION 客服中心。我能馬上回答看板現況、邀請碼規則、贊助・合作、其他看板與 API。也可以直接點下方的問題。',
      '¡Hola! Soy el soporte de DOMINION. Respondo al momento sobre el estado del tablero, las reglas de códigos, patrocinadores y otros tableros y la API. También puedes tocar una pregunta abajo.',
      'مرحبًا! هذا دعم DOMINION. أجيبك فورًا عن حالة اللوحة وقواعد الأكواد والرعاة واللوحات الأخرى وواجهة API. يمكنك أيضًا الضغط على سؤال بالأسفل.',
      'नमस्ते! यह DOMINION सहायता है। बोर्ड की स्थिति, कोड नियम, प्रायोजक व सहयोग और दूसरे बोर्ड व API के बारे में तुरंत बताऊँगा। नीचे कोई सवाल दबाकर भी पूछें।',
      'Olá! Aqui é o suporte da DOMINION. Respondo na hora sobre o status do quadro, regras de códigos, patrocinadores e outros quadros e API. Você também pode tocar numa pergunta abaixo.',
      'Bonjour ! Ici le support DOMINION. Je réponds tout de suite sur l’état du tableau, les règles des codes, les sponsors et les autres tableaux et l’API. Vous pouvez aussi toucher une question ci-dessous.'],

    'chip.status': ['실시간 현황', 'Live board stats', 'リアルタイム状況', '即時現況', 'Estado en vivo', 'إحصائيات مباشرة', 'लाइव स्थिति', 'Status ao vivo', 'Stats en direct'],
    'chip.post': ['코드 등록 방법', 'How to post a code', 'コード登録方法', '如何張貼邀請碼', 'Cómo publicar un código', 'طريقة نشر كود', 'कोड कैसे पोस्ट करें', 'Como postar um código', 'Comment publier un code'],
    'chip.rule': ['만료·삭제 규칙', 'Expiry & removal rules', '期限・削除ルール', '到期・刪除規則', 'Reglas de caducidad y borrado', 'قواعد الانتهاء والحذف', 'समाप्ति व हटाने के नियम', 'Regras de expiração e exclusão', 'Règles d’expiration et suppression'],
    'chip.sponsor': ['스폰서·제휴', 'Sponsors & affiliates', 'スポンサー・提携', '贊助・合作', 'Patrocinadores y afiliados', 'الرعاة والشركاء', 'प्रायोजक व सहयोग', 'Patrocinadores e afiliadas', 'Sponsors et partenariats'],
    'chip.api': ['다른 보드·API', 'Other boards & API', '他のボード・API', '其他看板・API', 'Otros tableros y API', 'اللوحات الأخرى وAPI', 'दूसरे बोर्ड व API', 'Outros quadros e API', 'Autres tableaux et API'],
    'chip.contact': ['운영자 문의', 'Contact operator', '運営に問い合わせ', '聯絡管理員', 'Contactar al operador', 'راسل المشرف', 'संचालक से संपर्क', 'Falar com o operador', 'Contacter l’opérateur'],

    'loading': ['불러오는 중…', 'Loading…', '読み込み中…', '載入中…', 'Cargando…', 'جارٍ التحميل…', 'लोड हो रहा है…', 'Carregando…', 'Chargement…'],
    'ans.status': ['지금 보드에는 초대코드 {n}개가 올라와 있어요.\n코드가 많은 AI 비서: {top}\n오늘 방문 {today} · 누적 방문 {total}',
      'Right now there are {n} invite codes on the board.\nTop AI assistants by code count: {top}\nVisits today {today} · total visits {total}',
      '今ボードには招待コードが {n} 件あります。\nコードが多い AI アシスタント: {top}\n今日の訪問 {today} · 累計訪問 {total}',
      '目前看板上有 {n} 個邀請碼。\n邀請碼最多的 AI 助理：{top}\n今日訪問 {today} · 累計訪問 {total}',
      'Ahora mismo hay {n} códigos de invitación en el tablero.\nAsistentes de IA con más códigos: {top}\nVisitas hoy {today} · visitas totales {total}',
      'يوجد الآن {n} كود دعوة على اللوحة.\nأكثر مساعدي الذكاء الاصطناعي أكوادًا: {top}\nزيارات اليوم {today} · إجمالي الزيارات {total}',
      'अभी बोर्ड पर {n} इनवाइट कोड हैं।\nसबसे ज़्यादा कोड वाले AI सहायक: {top}\nआज के आगंतुक {today} · कुल आगंतुक {total}',
      'Agora há {n} códigos de convite no quadro.\nAssistentes de IA com mais códigos: {top}\nVisitas hoje {today} · visitas totais {total}',
      'Il y a actuellement {n} codes d’invitation sur le tableau.\nAssistants IA avec le plus de codes : {top}\nVisites aujourd’hui {today} · visites au total {total}'],
    'ans.status.err': ['지금은 현황을 불러오지 못했어요. 잠시 후 다시 물어봐 주세요.', 'Could not load the live stats right now. Please ask again in a moment.', '今は状況を読み込めませんでした。しばらくしてからもう一度聞いてください。', '目前無法載入即時現況，請稍後再問。', 'No se pudo cargar el estado en vivo ahora. Pregunta de nuevo en un momento.', 'تعذّر تحميل الإحصائيات الآن. اسأل مرة أخرى بعد قليل.', 'अभी लाइव स्थिति लोड नहीं हो सकी। थोड़ी देर बाद फिर पूछें।', 'Não foi possível carregar o status ao vivo agora. Pergunte novamente em instantes.', 'Impossible de charger les stats en direct. Redemandez dans un instant.'],

    'ans.post': ['메인 화면의 ‘코드 등록하기’에서 서비스와 초대코드(또는 초대 링크)를 붙여넣으면 로그인 없이 바로 올라가요. 초대코드·초대 링크가 있는 서비스면 ‘직접 입력’으로도 올릴 수 있어요. 혜택·남은 횟수·닉네임·삭제 비밀번호는 ‘상세 입력’에서 선택으로 넣을 수 있고, 등록은 같은 IP당 24시간에 1번만 돼요.',
      'Paste a service and an invite code (or invite link) into “Post a code” on the main page — it goes up right away with no login. Any service with an invite code or link can also be added via “Enter manually”. Benefit, uses left, nickname and delete password are optional under “Details”. Each IP can post once every 24 hours.',
      'メイン画面の「コード登録」でサービスと招待コード（または招待リンク）を貼り付けると、ログインなしですぐに掲載されます。招待コード・リンクがあるサービスなら「直接入力」でも登録できます。特典・残り回数・ニックネーム・削除パスワードは「詳細入力」で任意に記入でき、同じ IP からは24時間に1回までです。',
      '在主畫面的「張貼邀請碼」貼上服務與邀請碼（或邀請連結），免登入即可直接上架。只要有邀請碼或邀請連結的服務，也能用「直接輸入」張貼。優惠、剩餘次數、暱稱、刪除密碼可在「詳細輸入」選填；同一 IP 每 24 小時限張貼 1 次。',
      'Pega un servicio y un código (o enlace de invitación) en “Publicar código” de la página principal y se sube al instante, sin iniciar sesión. Cualquier servicio con código o enlace también se puede añadir con “Introducir manualmente”. Beneficio, usos restantes, apodo y contraseña de borrado son opcionales en “Detalles”. Cada IP puede publicar una vez cada 24 horas.',
      'ألصق الخدمة وكود الدعوة (أو رابط الدعوة) في «نشر كود» بالصفحة الرئيسية ليظهر فورًا دون تسجيل دخول. وأي خدمة لديها كود أو رابط دعوة يمكن إضافتها عبر «إدخال يدوي». المكافأة والعدد المتبقي والاسم المستعار وكلمة مرور الحذف اختيارية في «تفاصيل». يُسمح بمنشور واحد لكل IP كل 24 ساعة.',
      'मुख्य पेज के «कोड पोस्ट करें» में सेवा और इनवाइट कोड (या इनवाइट लिंक) पेस्ट करें — बिना लॉगिन तुरंत लिस्ट में आ जाता है। इनवाइट कोड या लिंक वाली कोई भी सेवा «स्वयं लिखें» से भी जोड़ी जा सकती है। फ़ायदा, बची संख्या, उपनाम और हटाने का पासवर्ड «विवरण» में वैकल्पिक हैं। हर IP से 24 घंटे में एक बार पोस्ट होता है।',
      'Cole um serviço e um código (ou link de convite) em “Postar código” na página principal — entra na hora, sem login. Qualquer serviço com código ou link de convite também pode ser adicionado em “Inserir manualmente”. Benefício, usos restantes, apelido e senha de exclusão são opcionais em “Detalhes”. Cada IP pode postar uma vez a cada 24 horas.',
      'Collez un service et un code (ou lien d’invitation) dans « Publier un code » sur la page d’accueil : il est en ligne aussitôt, sans compte. Tout service disposant d’un code ou lien peut aussi être ajouté via « Saisie manuelle ». Avantage, utilisations restantes, pseudo et mot de passe de suppression sont facultatifs dans « Détails ». Une publication par IP toutes les 24 heures.'],

    'ans.rule': ['등록한 코드는 7일 뒤 자동으로 삭제돼요. 카드의 ‘만료 신고’를 1번 누르면 접수 시점부터 24시간(다음날) 뒤 자동 삭제되고, 이미 신고된 코드는 남은 시간만 보여요. 같은 서비스는 24시간 뒤 다시 등록할 수 있고 재등록하면 기존 코드가 새 코드로 바뀌어요. 삭제 비밀번호를 정했다면 카드의 ‘삭제’ 버튼에 입력해 바로 지울 수 있고, 등록한 브라우저에는 삭제 토큰이 저장돼 바로 삭제돼요.',
      'Posted codes are removed automatically after 7 days. Press “Report expired” once on a card and it is removed automatically 24 hours (the next day) after the report; a code already reported only shows the time left. The same service can be posted again after 24 hours, and re-posting replaces the old code. If you set a delete password, enter it in the card’s “Delete” button to remove it; the browser that posted it keeps a delete token and can delete right away.',
      '投稿したコードは7日後に自動で削除されます。カードの「期限切れ報告」を1回押すと、受付から24時間後（翌日）に自動削除され、報告済みのコードは残り時間だけ表示されます。同じサービスは24時間後に再投稿でき、再投稿すると既存コードが新しいコードに変わります。削除パスワードを設定した場合はカードの「削除」ボタンに入力してすぐ削除でき、投稿したブラウザには削除トークンが保存されるのでそのまま削除できます。',
      '張貼的邀請碼會在 7 天後自動刪除。按一次卡片上的「到期回報」，會在通報後 24 小時（隔日）自動刪除；已回報的邀請碼只會顯示剩餘時間。同一服務 24 小時後可重新張貼，重新張貼會以新邀請碼取代舊的。若有設定刪除密碼，可在卡片的「刪除」按鈕輸入直接刪除；張貼的瀏覽器會儲存刪除權杖，可直接刪除。',
      'Los códigos publicados se eliminan automáticamente a los 7 días. Pulsa una vez «Reportar caducado» en una tarjeta y se elimina 24 horas (al día siguiente) después del reporte; un código ya reportado solo muestra el tiempo restante. El mismo servicio puede volver a publicarse tras 24 horas, y al hacerlo reemplaza el código anterior. Si pusiste contraseña de borrado, introdúcela en el botón «Eliminar» de la tarjeta; el navegador que lo publicó guarda un token de borrado y puede eliminar al instante.',
      'تُحذف الأكواد المنشورة تلقائيًا بعد 7 أيام. اضغط «الإبلاغ عن انتهاء» مرة واحدة على البطاقة فيُحذف تلقائيًا بعد 24 ساعة (في اليوم التالي) من البلاغ، والكود المُبلَّغ عنه مسبقًا يعرض الوقت المتبقي فقط. يمكن إعادة نشر الخدمة نفسها بعد 24 ساعة، وعندها يُستبدل الكود القديم بالجديد. وإذا وضعت كلمة مرور للحذف فأدخلها في زر «حذف» على البطاقة؛ المتصفح الذي نشر الكود يحفظ رمز حذف فيحذفه فورًا.',
      'पोस्ट किए गए कोड 7 दिन बाद अपने आप हट जाते हैं। कार्ड पर «समय-सीमा रिपोर्ट» एक बार दबाने पर वह रिपोर्ट के 24 घंटे (अगले दिन) बाद अपने आप हट जाता है; पहले से रिपोर्ट किए गए कोड पर सिर्फ़ बचा समय दिखता है। वही सेवा 24 घंटे बाद फिर पोस्ट की जा सकती है, और दोबारा पोस्ट करने पर पुराना कोड नए से बदल जाता है। हटाने का पासवर्ड रखा हो तो कार्ड के «हटाएँ» बटन में डालकर सीधे हटा सकते हैं; जिस ब्राउज़र से पोस्ट किया था वहाँ हटाने का टोकन सेव रहता है और वहाँ तुरंत हट जाता है।',
      'Os códigos postados são excluídos automaticamente após 7 dias. Pressione “Denunciar expirado” uma vez no cartão e ele é excluído automaticamente 24 horas (no dia seguinte) após a denúncia; um código já denunciado só mostra o tempo restante. O mesmo serviço pode ser postado de novo após 24 horas, e ao repostar o código antigo é substituído pelo novo. Se definiu uma senha de exclusão, digite-a no botão “Excluir” do cartão; o navegador que postou guarda um token de exclusão e exclui na hora.',
      'Les codes publiés sont supprimés automatiquement après 7 jours. Appuyez une fois sur « Signaler expiré » sur une carte : elle est supprimée automatiquement 24 heures (le lendemain) après le signalement ; un code déjà signalé n’affiche que le temps restant. Le même service peut être publié de nouveau après 24 heures, ce qui remplace l’ancien code. Si vous avez défini un mot de passe de suppression, saisissez-le dans le bouton « Supprimer » de la carte ; le navigateur qui a publié le code garde un jeton de suppression et peut le supprimer aussitôt.'],

    'ans.sponsor': ['오른쪽 ‘스폰서 · 프로모션’ 카드에 방문자 혜택이 있는 AI·SaaS 프로모션과 스폰서가 정리돼 있어요. 링크는 /go/주소를 거쳐 이동해요. 광고·스폰서·제휴 문의는 운영자에게 남겨 주세요.',
      'The “Sponsors · Promos” card on the right lists AI and SaaS promotions with visitor perks, plus sponsors. Links go through /go/…. For ads, sponsorship or affiliate questions, leave a message for the operator.',
      '右側の「スポンサー・プロモーション」カードに、訪問者特典のある AI・SaaS プロモーションとスポンサーをまとめています。リンクは /go/… を経由します。広告・スポンサー・提携のご相談は運営までどうぞ。',
      '右側的「贊助・優惠」卡片整理了有訪客優惠的 AI・SaaS 促銷與贊助商，連結會經由 /go/… 前往。廣告、贊助或合作洽詢請留言給管理員。',
      'La tarjeta «Patrocinadores · Promociones» de la derecha reúne promociones de IA y SaaS con ventajas para visitantes, además de patrocinadores. Los enlaces pasan por /go/…. Para anuncios, patrocinio o afiliación, deja un mensaje al operador.',
      'بطاقة «الرعاة · العروض» على اليمين تجمع عروض الذكاء الاصطناعي وSaaS التي فيها مزايا للزوار، إضافة إلى الرعاة. الروابط تمر عبر /go/…. للإعلان أو الرعاية أو الشراكة اترك رسالة للمشرف.',
      'दाईं ओर «प्रायोजक · प्रोमो» कार्ड में आगंतुकों के लिए फ़ायदे वाले AI और SaaS प्रोमो तथा प्रायोजक दिए हैं। लिंक /go/… से होकर जाते हैं। विज्ञापन, प्रायोजन या सहयोग के लिए संचालक को संदेश छोड़ें।',
      'O cartão “Patrocinadores · Promoções” à direita reúne promoções de IA e SaaS com vantagens para visitantes, além de patrocinadores. Os links passam por /go/…. Para anúncios, patrocínio ou afiliação, deixe uma mensagem para o operador.',
      'La carte « Sponsors · Promotions » à droite réunit des promotions IA et SaaS avec des avantages pour les visiteurs, ainsi que des sponsors. Les liens passent par /go/…. Pour la publicité, le sponsoring ou un partenariat, laissez un message à l’opérateur.'],

    'ans.api': ['/boards 에서 다른 초대코드 보드 22곳을 볼 수 있어요. AI 에이전트가 읽기 좋은 /llms.txt 와 JSON API도 있어요 — GET /api/invites(등록 코드 목록), GET /api/ai-stats(방문 현황).',
      '/boards lists 22 other invite-code boards. There is also /llms.txt for AI agents and a JSON API: GET /api/invites (posted codes) and GET /api/ai-stats (visit stats).',
      '/boards では他の招待コードボード22か所を見られます。AI エージェント向けの /llms.txt と JSON API もあります — GET /api/invites（登録コード一覧）、GET /api/ai-stats（訪問状況）。',
      '/boards 整理了其他 22 個邀請碼看板。也有方便 AI 代理閱讀的 /llms.txt 與 JSON API：GET /api/invites（已張貼邀請碼）、GET /api/ai-stats（訪問現況）。',
      'En /boards puedes ver otros 22 tableros de códigos de invitación. También hay /llms.txt para agentes de IA y una API JSON: GET /api/invites (códigos publicados) y GET /api/ai-stats (estado de visitas).',
      'في /boards تجد 22 لوحة أخرى لأكواد الدعوة. وهناك أيضًا /llms.txt مناسب لوكلاء الذكاء الاصطناعي وواجهة JSON API: GET /api/invites (الأكواد المنشورة) وGET /api/ai-stats (إحصائيات الزيارات).',
      '/boards पर 22 अन्य इनवाइट कोड बोर्ड देख सकते हैं। AI एजेंट के लिए आसान /llms.txt और JSON API भी है — GET /api/invites (पोस्ट किए कोड) और GET /api/ai-stats (आगंतुक स्थिति)।',
      'Em /boards você vê outros 22 quadros de códigos de convite. Também há /llms.txt para agentes de IA e uma API JSON: GET /api/invites (códigos postados) e GET /api/ai-stats (status de visitas).',
      'Sur /boards, vous trouverez 22 autres tableaux de codes d’invitation. Il y a aussi /llms.txt pour les agents IA et une API JSON : GET /api/invites (codes publiés) et GET /api/ai-stats (statistiques de visites).'],

    'ans.contact': ['어떤 내용을 운영자에게 전달할까요? 문의 내용을 입력해 주세요 (5자 이상)', 'What would you like to send to the operator? Please enter your message (at least 5 characters).', '運営にお伝えしたい内容は何でしょうか？お問い合わせ内容を入力してください（5文字以上）。', '想轉達給管理員什麼內容呢？請輸入詢問內容（至少 5 個字）。', '¿Qué quieres enviar al operador? Escribe tu mensaje (mín. 5 caracteres).', 'ماذا تريد أن ترسل إلى المشرف؟ اكتب رسالتك (5 أحرف على الأقل).', 'संचालक को क्या संदेश देना चाहेंगे? अपना संदेश लिखें (कम से कम 5 अक्षर)।', 'O que você gostaria de enviar ao operador? Digite sua mensagem (mín. 5 caracteres).', 'Que souhaitez-vous transmettre à l’opérateur ? Saisissez votre message (5 caractères minimum).'],
    'ans.fallback': ['그 질문은 제가 바로 답하기 어려워요. 운영자에게 전달할게요.', 'I can’t answer that one directly. I’ll pass it to the operator.', 'そのご質問はすぐにはお答えできません。運営にお伝えします。', '這個問題我沒辦法直接回答，我會轉給管理員。', 'Esa pregunta no la puedo responder directamente. La paso al operador.', 'لا يمكنني الإجابة عن هذا السؤال مباشرة. سأمرره إلى المشرف.', 'यह सवाल मैं सीधे नहीं बता सकता। इसे संचालक तक भेजूँगा।', 'Não consigo responder isso diretamente. Vou encaminhar ao operador.', 'Je ne peux pas répondre directement à cette question. Je la transmets à l’opérateur.'],
    'ask.email': ['답변받으실 이메일 주소를 입력해 주세요.', 'Please enter the email address where you’d like to receive our reply.', '返信を受け取るメールアドレスを入力してください。', '請輸入要接收回覆的電子郵件地址。', 'Escribe el correo electrónico donde quieres recibir la respuesta.', 'أدخل البريد الإلكتروني الذي تريد تلقي الرد عليه.', 'जवाब पाने के लिए अपना ईमेल पता लिखें।', 'Digite o e-mail onde você quer receber a resposta.', 'Indiquez l’adresse e-mail à laquelle vous souhaitez recevoir la réponse.'],
    'ask.msg': ['어떤 내용을 운영자에게 전달할까요? 문의 내용을 입력해 주세요 (5자 이상)', 'What would you like to send to the operator? Please enter your message (at least 5 characters).', '運営にお伝えしたい内容は何でしょうか？お問い合わせ内容を入力してください（5文字以上）。', '想轉達給管理員什麼內容呢？請輸入詢問內容（至少 5 個字）。', '¿Qué quieres enviar al operador? Escribe tu mensaje (mín. 5 caracteres).', 'ماذا تريد أن ترسل إلى المشرف؟ اكتب رسالتك (5 أحرف على الأقل).', 'संचालक को क्या संदेश देना चाहेंगे? अपना संदेश लिखें (कम से कम 5 अक्षर)।', 'O que você gostaria de enviar ao operador? Digite sua mensagem (mín. 5 caracteres).', 'Que souhaitez-vous transmettre à l’opérateur ? Saisissez votre message (5 caractères minimum).'],

    'err.email': ['이메일 주소를 확인해 주세요.', 'Please check the email address.', 'メールアドレスをご確認ください。', '請確認電子郵件地址。', 'Revisa la dirección de correo.', 'يرجى التحقق من عنوان البريد الإلكتروني.', 'कृपया ईमेल पता जाँचें।', 'Confira o endereço de e-mail.', 'Veuillez vérifier l’adresse e-mail.'],
    'err.msg': ['문의 내용을 5자 이상 적어 주세요.', 'Please write at least 5 characters.', 'お問い合わせ内容を5文字以上で入力してください。', '請至少填寫 5 個字元。', 'Escribe al menos 5 caracteres.', 'اكتب 5 أحرف على الأقل.', 'कम से कम 5 अक्षर लिखें।', 'Escreva pelo menos 5 caracteres.', 'Écrivez au moins 5 caractères.'],
    'err.rate': ['잠시 후 다시 시도해 주세요.', 'Please try again in a moment.', 'しばらくしてから再度お試しください。', '請稍後再試一次。', 'Inténtalo de nuevo en unos momentos.', 'يرجى المحاولة مرة أخرى بعد قليل.', 'कृपया थोड़ी देर बाद फिर कोशिश करें।', 'Tente novamente em instantes.', 'Veuillez réessayer dans un instant.'],
    'err.generic': ['보내지 못했어요. 잠시 후 다시 시도하거나 support@dominionai.kr 로 메일 주세요.', 'Could not send. Try again in a moment or email support@dominionai.kr.', '送信できませんでした。しばらくしてから再試行するか、support@dominionai.kr までメールしてください。', '傳送失敗。請稍後再試，或寄信至 support@dominionai.kr。', 'No se pudo enviar. Inténtalo de nuevo o escribe a support@dominionai.kr.', 'تعذّر الإرسال. حاول مرة أخرى أو راسل support@dominionai.kr.', 'भेजा नहीं जा सका। थोड़ी देर बाद फिर कोशिश करें या support@dominionai.kr पर ईमेल करें।', 'Não foi possível enviar. Tente novamente ou escreva para support@dominionai.kr.', 'Envoi impossible. Réessayez ou écrivez à support@dominionai.kr.'],
    'sending': ['보내는 중…', 'Sending…', '送信中…', '傳送中…', 'Enviando…', 'جارٍ الإرسال…', 'भेजा जा रहा है…', 'Enviando…', 'Envoi…'],
    'ok.mail': ['문의가 접수되었어요. 답변은 입력하신 이메일로 드려요.', 'Your message is in. We’ll reply to the email you entered.', 'お問い合わせを受け付けました。ご入力のメールに返信します。', '已收到您的訊息，我們會回覆到您填寫的電子郵件。', 'Mensaje recibido. Responderemos al correo que indicaste.', 'تم استلام رسالتك. سنرد على البريد الذي أدخلته.', 'आपका संदेश मिल गया। हम आपके दिए ईमेल पर जवाब देंगे।', 'Mensagem recebida. Vamos responder no e-mail informado.', 'Votre message est bien reçu. Nous répondrons à l’adresse indiquée.'],
    'ok.saved': ['문의가 접수되었어요. 답변은 입력하신 이메일로 드려요. 메일이 안 오면 support@dominionai.kr 로 보내 주세요.', 'Your message has been received. We’ll reply to the email you entered — if you don’t hear back, email support@dominionai.kr.', 'お問い合わせを受け付けました。ご入力のメールに返信します。返信がない場合は support@dominionai.kr までご連絡ください。', '已收到您的訊息，我們會回覆到您填寫的電子郵件。若沒有收到回覆，請寄信至 support@dominionai.kr。', 'Hemos recibido tu mensaje. Responderemos al correo indicado; si no recibes respuesta, escribe a support@dominionai.kr.', 'تم استلام رسالتك. سنرد على البريد الذي أدخلته؛ وإذا لم يصلك رد فاكتب إلى support@dominionai.kr.', 'आपका संदेश मिल गया है। हम आपके दिए ईमेल पर जवाब देंगे — जवाब न मिले तो support@dominionai.kr पर ईमेल करें।', 'Recebemos sua mensagem. Vamos responder no e-mail informado — se não receber resposta, escreva para support@dominionai.kr.', 'Votre message a été reçu. Nous répondrons à l’adresse indiquée — sans réponse, écrivez à support@dominionai.kr.'],
    'ans.thanks': ['천만에요! 또 궁금한 게 있으면 물어보세요.', 'You’re welcome! Ask anytime.', 'どういたしまして！またいつでもどうぞ。', '不客氣！有問題再問我。', '¡De nada! Pregunta cuando quieras.', 'عفواً! اسأل في أي وقت.', 'कोई बात नहीं! जब चाहें पूछें।', 'De nada! Pergunte quando quiser.', 'Avec plaisir ! N’hésitez pas à demander.']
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
  function fill(str, vars) {
    if (!vars) return String(str);
    return String(str).replace(/\{(\w+)\}/g, function (_, k) { return (vars[k] != null) ? String(vars[k]) : ''; });
  }

  var SVG_OPEN = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';
  var IC = {
    x: SVG_OPEN + '<path d="M6 6l12 12M18 6L6 18"/></svg>',
    send: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4.5 12L20 4.8l-4.6 15.4-4.3-6.3-6.6-1.9z"/><path d="M11.1 13.9L20 4.8"/></svg>'
  };

  var TPL = [
    '<div class="dw-panel" role="dialog" aria-modal="false" aria-label="DOMINION Support" aria-hidden="true">',
    '  <div class="dw-head">',
    '    <img class="dw-ava" src="/assets/char-sup-06.webp" width="480" height="600" alt="" draggable="false" decoding="async" />',
    '    <div class="dw-id">',
    '      <span class="dw-brand">DOMINION</span>',
    '      <span class="dw-status"><i class="dw-dot" aria-hidden="true"></i><span data-w="online"></span></span>',
    '    </div>',
    '    <button type="button" class="dw-icon" data-act="close" data-waria="close">', IC.x, '</button>',
    '  </div>',
    '  <div class="dw-msgs" id="dwMsgs" role="log" aria-live="polite" aria-relevant="additions text"></div>',
    '  <div class="dw-chips" id="dwChips">',
    '    <button type="button" class="dw-chip" data-chip="status"><span data-w="chip.status"></span></button>',
    '    <button type="button" class="dw-chip" data-chip="post"><span data-w="chip.post"></span></button>',
    '    <button type="button" class="dw-chip" data-chip="rule"><span data-w="chip.rule"></span></button>',
    '    <button type="button" class="dw-chip" data-chip="sponsor"><span data-w="chip.sponsor"></span></button>',
    '    <button type="button" class="dw-chip" data-chip="api"><span data-w="chip.api"></span></button>',
    '    <button type="button" class="dw-chip" data-chip="contact"><span data-w="chip.contact"></span></button>',
    '  </div>',
    '  <form class="dw-compose" id="dwCompose" novalidate>',
    '    <input type="text" class="dw-in" id="dwInput" maxlength="2000" autocomplete="off" data-wph="input.ph" data-waria="input.ph" />',
    '    <input type="text" id="dwHp" class="dw-hp" tabindex="-1" autocomplete="off" aria-hidden="true" />',
    '    <button type="submit" class="dw-sendbtn" id="dwSend" data-waria="send">', IC.send, '</button>',
    '  </form>',
    '</div>',
    '<div class="dw-dock">',
    '  <div class="dw-bubble" id="dwBubble" role="status" aria-live="polite"></div>',
    '  <button type="button" class="dw-launcher" data-act="toggle" aria-haspopup="dialog" aria-expanded="false">',
    '    <img class="dw-char" src="/assets/char-sup-06.webp" width="480" height="600" alt="" draggable="false" decoding="async" />',
    '  </button>',
    '</div>'
  ].join('');

  var root, launcher;
  var state = {
    open: false, opened: false, flow: null, sending: false,
    email: '', pendingMsg: '', t0: 0, bubIdx: 0,
    msgs: []
  };
  var lastLang = curLang();
  var stats = null, statsPromise = null;

  function q(sel) { return root.querySelector(sel); }
  function qa(sel) { return root.querySelectorAll(sel); }
  function el(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }

  function msgText(m) {
    if (m.who === 'user') return (m.text != null) ? m.text : t(m.key);
    return fill(t(m.key), m.vars);
  }
  function renderMsgs() {
    var box = q('#dwMsgs'); if (!box) return;
    box.textContent = '';
    for (var i = 0; i < state.msgs.length; i++) {
      var m = state.msgs[i];
      var row = el('div', 'dw-msg ' + (m.who === 'user' ? 'dw-me' : 'dw-bot'));
      var bub = el('div', 'dw-bub' + (m.key === 'sending' ? ' dw-typing' : ''), msgText(m));
      row.appendChild(bub);
      box.appendChild(row);
    }
    box.scrollTop = box.scrollHeight;
  }
  function addBot(key, vars) {
    var m = { who: 'bot', key: key, vars: vars || null };
    state.msgs.push(m); renderMsgs(); return m;
  }
  function addUser(text) {
    var m = { who: 'user', text: String(text) };
    state.msgs.push(m); renderMsgs(); return m;
  }
  function addUserKey(key) {
    var m = { who: 'user', key: key };
    state.msgs.push(m); renderMsgs(); return m;
  }

  /* ── 무료 로컬 보드 현황: GET /api/invites · GET /api/ai-stats ── */
  function fmtNum(v) { return (typeof v === 'number' && isFinite(v)) ? v.toLocaleString('en-US') : '–'; }
  function loadStats() {
    if (stats) return Promise.resolve(stats);
    if (statsPromise) return statsPromise;
    statsPromise = Promise.all([
      fetch('/api/invites', { headers: { 'accept': 'application/json' } }).then(function (r) { return r.json(); }),
      fetch('/api/ai-stats', { headers: { 'accept': 'application/json' } }).then(function (r) { return r.json(); })
    ]).then(function (arr) {
      var inv = arr[0] || {}, ai = arr[1] || {};
      var items = Array.isArray(inv.items) ? inv.items : null;
      if (!items && typeof inv.total !== 'number') throw new Error('inv');
      items = items || [];
      var counts = {}, order = [];
      for (var i = 0; i < items.length; i++) {
        var s = (items[i] && items[i].s) ? String(items[i].s) : '';
        if (!s) continue;
        if (!Object.prototype.hasOwnProperty.call(counts, s)) { counts[s] = 0; order.push(s); }
        counts[s]++;
      }
      var top = order.map(function (name) { return { name: name, n: counts[name] }; })
        .sort(function (a, b) { return b.n - a.n || (a.name < b.name ? -1 : (a.name > b.name ? 1 : 0)); })
        .slice(0, 3)
        .map(function (x) { return x.name + ' ' + fmtNum(x.n); })
        .join(' · ');
      stats = {
        n: fmtNum(typeof inv.total === 'number' ? inv.total : items.length),
        top: top || '–',
        today: fmtNum(ai.todayPv),
        total: fmtNum(ai.pageViews)
      };
      return stats;
    }).catch(function () { statsPromise = null; return null; });
    return statsPromise;
  }
  function answerStatus() {
    if (stats) { addBot('ans.status', stats); return; }
    var m = addBot('loading');
    loadStats().then(function (st) {
      if (st) { m.key = 'ans.status'; m.vars = st; }
      else { m.key = 'ans.status.err'; m.vars = null; }
      renderMsgs();
    });
  }

  /* ── 질문 의도 분류 (9개국어 키워드) ── */
  var RE = {
    sponsor: /(스폰서|제휴|광고|프로모션|sponsor|affiliat|promotion|advertis|スポンサー|提携|広告|赞助|贊助|合作|推广|促銷|patrocin|afiliad|promoci|رعاية|شراكة|إعلان|प्रायोजक|सहयोग|विज्ञापन|patroc|afilia|publicidade|partenariat)/i,
    contact: /(운영자|문의|메일|이메일|연락|관리자|contact|e-?mail|support|operator|admin|問い合わせ|メール|連絡|联系|聯絡|郵件|邮箱|contacto|correo|soporte|اتصال|تواصل|بريد|مراسل|संपर्क|ईमेल|contato|suporte|courriel|contacter|assistance)/i,
    status: /(현황|실시간|방문|순위|통계|몇\s*개|지금|status|live|visit|view|ranking|rank|top\b|stats?|how many|current|現在|状況|訪問|ランキング|統計|現況|即時|实时|访问|造訪|排名|estado|visita|ranking|cuánt|estadíst|الحالة|الزيارات|ترتيب|إحصائ|स्थिति|आगंतुक|रैंकिंग|आँकड़|visitas|quantos|estatíst|statut|visite|classement|combien)/i,
    rule: /(만료|삭제|신고|7\s*일|비밀번호|토큰|재등록|expire|expiry|delete|remov|report|7\s*days?|7日|削除|期限|过期|過期|刪除|到期|caduc|eliminar|borr|expir|excluir|supprim)/i,
    api: /(llms|api|json|보드|다른\s*보드|다른\s*곳|다른\s*사이트|개발|연동|boards?\b|other\s*board|other\s*site|developer|ボード|其他|otras|otros|outros|autres|لوح|बोर्ड)/i,
    post: /(등록|올리|게시|붙여|복붙|post\b|how to|register|submit|paste|登録|投稿|貼|张贴|張貼|注册|註冊|cómo publicar|publicar|registrar|كيف|نشر|कैसे|पोस्ट|postar|cadastr|publier|comment publier)/i,
    thanks: /(고마|감사|thank|ありがと|谢谢|謝謝|gracias|شكرا|धन्यवाद|obrigad|merci)/i,
    greet: /(안녕|하이|hello|hi\b|hey|こんにちは|你好|hola|مرحبا|नमस्ते|olá|bonjour)/i
  };
  function detectIntent(text) {
    var s = String(text || '').replace(/\s+/g, ' ').trim();
    if (!s) return null;
    if (RE.sponsor.test(s)) return 'sponsor';
    if (RE.contact.test(s)) return 'contact';
    if (RE.status.test(s)) return 'status';
    if (RE.rule.test(s)) return 'rule';
    if (RE.api.test(s)) return 'api';
    if (RE.post.test(s)) return 'post';
    if (RE.thanks.test(s)) return 'thanks';
    if (RE.greet.test(s)) return 'greet';
    return null;
  }

  /* ── 운영자 메일 문의: 채팅 흐름 안에서 내용 → 이메일 → POST /api/contact ── */
  var RE_EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/;

  function composerPlaceholderKey() {
    if (state.flow === 'message') return 'msg.ph';
    if (state.flow === 'email') return 'email.ph';
    return 'input.ph';
  }
  function applyComposerMode() {
    var inp = q('#dwInput'); if (!inp) return;
    var key = composerPlaceholderKey();
    inp.setAttribute('placeholder', t(key));
    inp.setAttribute('aria-label', t(key));
    if (state.flow === 'email') {
      inp.setAttribute('type', 'email');
      inp.setAttribute('inputmode', 'email');
      inp.setAttribute('autocomplete', 'email');
    } else {
      inp.setAttribute('type', 'text');
      inp.removeAttribute('inputmode');
      inp.setAttribute('autocomplete', 'off');
    }
  }
  /* 문의 흐름 시작: 먼저 문의 내용(5자 이상)을 받고, 그다음 단계에서 이메일을 받는다 */
  function beginContact(introKey, prefill, askMsg) {
    if (introKey) addBot(introKey);
    if (askMsg) addBot('ask.msg');
    state.t0 = Date.now();
    state.email = '';
    state.pendingMsg = prefill ? String(prefill).slice(0, 2000) : '';
    state.flow = 'message';
    applyComposerMode();
    var inp = q('#dwInput');
    if (inp) {
      inp.value = state.pendingMsg || '';
      try { inp.focus(); if (state.pendingMsg) inp.setSelectionRange(inp.value.length, inp.value.length); } catch (e) {}
    }
  }
  /* 1단계: 문의 내용 검증 → 이메일 단계로 */
  function submitMessage(v) {
    if (state.sending) return;
    var message = String(v || '').trim();
    if (message.length < 5) {
      addBot('err.msg');
      var inp0 = q('#dwInput'); if (inp0) { try { inp0.focus(); } catch (e0) {} }
      return;
    }
    if (message.length > 2000) message = message.slice(0, 2000);
    if (!(state.pendingMsg && message === state.pendingMsg)) addUser(message);
    state.pendingMsg = message;
    state.flow = 'email';
    applyComposerMode();
    addBot('ask.email');
    var inp = q('#dwInput');
    if (inp) { inp.value = ''; try { inp.focus(); } catch (e) {} }
  }
  /* 2단계: 이메일 검증 → POST /api/contact (내용은 1단계 값 사용) */
  function submitEmail(v) {
    if (state.sending) return;
    var email = String(v || '').trim();
    if (!RE_EMAIL.test(email) || email.length > 254) {
      addBot('err.email');
      var inp0 = q('#dwInput'); if (inp0) { inp0.value = ''; try { inp0.focus(); } catch (e0) {} }
      return;
    }
    var message = state.pendingMsg;
    if (!message || message.length < 5) { state.flow = 'message'; applyComposerMode(); addBot('ask.msg'); return; }
    addUser(email);
    state.email = email;
    state.sending = true;
    var btn = q('#dwSend'); if (btn) btn.disabled = true;
    var inp = q('#dwInput'); if (inp) inp.value = '';
    var m = addBot('sending');
    var hp = q('#dwHp');
    var t0 = state.t0 || Date.now();
    var payload = {
      email: email, message: message, hp: hp ? hp.value : '', t0: t0,
      page: String(location.pathname || '/').slice(0, 160), lang: curLang()
    };
    /* 서버 봇 판정(t0 < 1.2s)을 피하도록 접수 시작 후 최소 1.3초가 지나 보낸다 */
    var wait = Math.max(0, 1300 - (Date.now() - t0));
    setTimeout(function () {
      fetch('/api/contact', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload) })
        .then(function (r) { return r.json().catch(function () { return null; }).then(function (d) { return { st: r.status, d: d || {} }; }); })
        .then(function (res) {
          state.sending = false;
          if (btn) btn.disabled = false;
          var d = res.d;
          if (res.st === 200 && d.ok) {
            m.key = (d.mailed === true) ? 'ok.mail' : 'ok.saved';
            m.vars = null;
            state.flow = null; state.email = ''; state.pendingMsg = ''; state.t0 = 0;
            applyComposerMode();
            renderMsgs();
            var inp2 = q('#dwInput'); if (inp2) { try { inp2.focus(); } catch (e) {} }
            return;
          }
          var e = d.error;
          m.key = (e === 'rate') ? 'err.rate' : ((e === 'email') ? 'err.email' : ((e === 'short' || e === 'msg_short') ? 'err.msg' : 'err.generic'));
          if (e === 'short' || e === 'msg_short') {
            state.flow = 'message'; state.email = ''; applyComposerMode();
            renderMsgs();
            var inpM = q('#dwInput'); if (inpM) { inpM.value = message; try { inpM.focus(); } catch (e3) {} }
            return;
          }
          renderMsgs();
          var inp3 = q('#dwInput');
          if (inp3 && state.flow === 'email') { inp3.value = email; try { inp3.focus(); } catch (e2) {} }
        })
        .catch(function () {
          state.sending = false;
          if (btn) btn.disabled = false;
          m.key = 'err.generic';
          renderMsgs();
          var inp4 = q('#dwInput');
          if (inp4 && state.flow === 'email') { inp4.value = email; try { inp4.focus(); } catch (e4) {} }
        });
    }, wait);
  }

  function onChip(kind) {
    if (state.sending) return;
    if (state.flow) {
      state.flow = null; state.email = ''; state.pendingMsg = ''; state.t0 = 0;
      applyComposerMode();
    }
    var inp = q('#dwInput'); if (inp) inp.value = '';
    addUserKey('chip.' + kind);
    if (kind === 'status') { answerStatus(); return; }
    if (kind === 'post') { addBot('ans.post'); return; }
    if (kind === 'rule') { addBot('ans.rule'); return; }
    if (kind === 'api') { addBot('ans.api'); return; }
    if (kind === 'sponsor') { beginContact('ans.sponsor', '', true); return; }
    if (kind === 'contact') { beginContact('ans.contact', '', false); return; }
  }
  function handleText(v) {
    var intent = detectIntent(v);
    if (intent === 'status') { answerStatus(); return; }
    if (intent === 'post') { addBot('ans.post'); return; }
    if (intent === 'rule') { addBot('ans.rule'); return; }
    if (intent === 'api') { addBot('ans.api'); return; }
    if (intent === 'sponsor') { beginContact('ans.sponsor', '', true); return; }
    if (intent === 'contact') { beginContact('ans.contact', '', false); return; }
    if (intent === 'greet') { addBot('greet'); return; }
    if (intent === 'thanks') { addBot('ans.thanks'); return; }
    beginContact('ans.fallback', v, true);
  }
  function onSubmit(ev) {
    if (ev) ev.preventDefault();
    if (state.sending) return;
    var inp = q('#dwInput'); if (!inp) return;
    var v = String(inp.value || '').trim();
    if (state.flow === 'email') { inp.value = ''; if (v) submitEmail(v); return; }
    if (state.flow === 'message') { submitMessage(v); return; }
    if (!v) return;
    inp.value = '';
    addUser(v);
    handleText(v);
  }

  function paintBubble() {
    var b = q('#dwBubble');
    if (b) b.textContent = t('bub.' + ((state.bubIdx % 3) + 1));
  }
  function refreshTexts() {
    var i, nodes = qa('[data-w]');
    for (i = 0; i < nodes.length; i++) nodes[i].textContent = t(nodes[i].getAttribute('data-w'));
    nodes = qa('[data-wph]');
    for (i = 0; i < nodes.length; i++) nodes[i].setAttribute('placeholder', t(nodes[i].getAttribute('data-wph')));
    nodes = qa('[data-waria]');
    for (i = 0; i < nodes.length; i++) nodes[i].setAttribute('aria-label', t(nodes[i].getAttribute('data-waria')));
    var panel = q('.dw-panel');
    if (panel) panel.setAttribute('aria-label', 'DOMINION ' + t('title'));
    launcher.setAttribute('aria-label', state.open ? t('close') : t('launcher'));
    paintBubble();
    applyComposerMode();
    renderMsgs();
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

  function setOpen(v) {
    state.open = !!v;
    root.classList.toggle('dw-open', state.open);
    var panel = q('.dw-panel');
    if (panel) panel.setAttribute('aria-hidden', state.open ? 'false' : 'true');
    launcher.setAttribute('aria-expanded', state.open ? 'true' : 'false');
    launcher.setAttribute('aria-label', state.open ? t('close') : t('launcher'));
    updateReveal();
    if (state.open) {
      if (!state.opened) {
        state.opened = true;
        loadStats(); /* 보드 실시간 현황 미리 불러오기 (GET) */
      }
      applyComposerMode();
      setTimeout(function () {
        var pn = q('.dw-panel'); if (pn && pn.scrollIntoView) pn.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        var box = q('#dwMsgs'); if (box) box.scrollTop = box.scrollHeight;
        var inp = q('#dwInput'); if (inp && !state.sending) { try { inp.focus(); } catch (e) {} }
      }, 40);
    } else if (state.flow) {
      state.flow = null; state.email = ''; state.pendingMsg = ''; state.t0 = 0;
      var inp2 = q('#dwInput'); if (inp2) inp2.value = '';
      applyComposerMode();
    }
  }

  function onClick(ev) {
    var node = ev.target;
    while (node && node !== root && !(node.getAttribute && (node.getAttribute('data-act') || node.getAttribute('data-chip')))) node = node.parentNode;
    if (!node || node === root || !node.getAttribute) return;
    var chip = node.getAttribute('data-chip');
    if (chip) { onChip(chip); return; }
    var act = node.getAttribute('data-act');
    if (!act) return;
    if (act === 'toggle') setOpen(!state.open);
    else if (act === 'close') setOpen(false);
  }
  function onKey(ev) {
    if (ev.key === 'Escape' && state.open) { setOpen(false); }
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
    root.addEventListener('submit', onSubmit);
    document.addEventListener('keydown', onKey);

    try {
      var mo = new MutationObserver(function () { var l = curLang(); if (l !== lastLang) { lastLang = l; refreshTexts(); } });
      mo.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
    } catch (e) {}
    document.addEventListener('i18n9:change', function () { lastLang = curLang(); refreshTexts(); });

    addBot('greet');
    refreshTexts();
    updateReveal();
    window.addEventListener('scroll', updateReveal, { passive: true });
    window.addEventListener('resize', updateReveal);
    window.addEventListener('load', updateReveal);
    setInterval(function () { state.bubIdx = (state.bubIdx + 1) % 3; paintBubble(); }, 4600);
  }

  if (document.body) init();
  else document.addEventListener('DOMContentLoaded', init);
})();
