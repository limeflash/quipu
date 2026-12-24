//! What the bot says, in the owner's language in Telegram, else in English
//! (docs/DESIGN.md §10.5). Messages are sent as HTML: every value put into one
//! is escaped; a button's label is plain text.

/// `{pc}`, `{id}`, `{time}`, `{n}` and `{why}` are filled in.
pub(super) struct Words {
    pub connected: &'static str,
    pub title: &'static str,
    pub computer: &'static str,
    pub time: &'static str,
    pub session: &'static str,
    pub reason: &'static str,
    pub folder: &'static str,
    pub repository: &'static str,
    pub unfinished: &'static str,
    pub open: &'static str,
    pub keep: &'static str,
    pub ask: &'static str,
    pub ask_body: &'static str,
    pub cancel: &'static str,
    pub yes: &'static str,
    pub opened: &'static str,
    pub kept: &'static str,
    pub already: &'static str,
    pub stale: &'static str,
    pub failed: &'static str,
    /// For one, a few and many, as [`Words::group`] picks them.
    groups: [&'static str; 3],
    pub line_opened: &'static str,
    pub line_kept: &'static str,
    pub line_already: &'static str,
    pub line_stale: &'static str,
    pub line_failed: &'static str,
    pub open_one: &'static str,
    pub status: &'static str,
    pub paused: &'static str,
    pub help: &'static str,
    pub test: &'static str,
    slavic: bool,
}

impl Words {
    /// The heading of a message about `n` sessions.
    pub(super) fn group(&self, n: usize) -> &'static str {
        let form = if self.slavic {
            match (n % 10, n % 100) {
                (1, last) if last != 11 => 0,
                (2..=4, last) if !(12..=14).contains(&last) => 1,
                _ => 2,
            }
        } else if n == 1 {
            0
        } else {
            2
        };
        self.groups[form]
    }
}

/// The words for a `language_code` such as `ru` or `zh-hans`.
pub(super) fn of(language: &str) -> &'static Words {
    match language.split(['-', '_']).next().unwrap_or("") {
        "ru" => &RU,
        "fa" => &FA,
        "zh" => &ZH,
        "ja" => &JA,
        "ko" => &KO,
        "es" => &ES,
        "tr" => &TR,
        _ => &EN,
    }
}

pub(super) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Puts the values in, once: what a value holds is not filled in again.
pub(super) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let found = values.iter().find(|(name, _)| {
            rest[1..]
                .strip_prefix(name)
                .is_some_and(|after| after.starts_with('}'))
        });
        match found {
            Some((name, value)) => {
                out.push_str(value);
                rest = &rest[name.len() + 2..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub(super) const RU: Words = Words {
    connected: "Готово. Компьютер {pc} подключён. Напишу, когда сессия закроется",
    title: "Сессия закрыта",
    computer: "Компьютер: {pc}",
    time: "Время: {time}",
    session: "Сессия: {id}",
    reason: "Причина: {why}",
    folder: "задела закрытую папку",
    repository: "задела закрытый репозиторий",
    unfinished: "не удалось проверить",
    open: "Открыть",
    keep: "Оставить закрытой",
    ask: "Открыть сессию {id}?",
    ask_body: "Она снова будет читать память, и её дальнейшая работа будет записываться, включая то, что она помнит из закрытой папки",
    cancel: "Отмена",
    yes: "Да, открыть",
    opened: "Открыта в {time}",
    kept: "Оставлена закрытой",
    already: "Уже открыта на компьютере",
    stale: "Запрос устарел. Откройте сессию в админке",
    failed: "Не получилось открыть. Попробуйте в админке",
    groups: [
        "Закрыта {n} сессия на {pc}",
        "Закрыто {n} сессии на {pc}",
        "Закрыто {n} сессий на {pc}",
    ],
    line_opened: "открыта в {time}",
    line_kept: "оставлена закрытой",
    line_already: "уже открыта на компьютере",
    line_stale: "запрос устарел",
    line_failed: "не получилось открыть",
    open_one: "Открыть {id}",
    status: "{pc} на связи. Закрыто сессий: {n}",
    paused: "Не пишу 8 часов",
    help: "Пишу, когда сессия агента закрывается, и даю открыть её с телефона.\n\n/status: на связи ли компьютер и сколько сессий закрыто\n/pause: не писать 8 часов\n/help: эта справка",
    test: "Проверка связи: компьютер {pc}",
    slavic: true,
};

pub(super) const EN: Words = Words {
    connected: "Done. Computer {pc} is connected. I will write when a session is closed",
    title: "Session closed",
    computer: "Computer: {pc}",
    time: "Time: {time}",
    session: "Session: {id}",
    reason: "Reason: {why}",
    folder: "touched a closed folder",
    repository: "touched a closed repository",
    unfinished: "could not be checked",
    open: "Open",
    keep: "Keep closed",
    ask: "Open session {id}?",
    ask_body: "It will read the memory again, and what it does from now on will be recorded, including what it remembers from the closed folder",
    cancel: "Cancel",
    yes: "Yes, open",
    opened: "Opened at {time}",
    kept: "Kept closed",
    already: "Already open on the computer",
    stale: "This request is out of date. Open the session on the Quipu page",
    failed: "Could not open it. Try on the Quipu page",
    groups: [
        "{n} session closed on {pc}",
        "{n} sessions closed on {pc}",
        "{n} sessions closed on {pc}",
    ],
    line_opened: "opened at {time}",
    line_kept: "kept closed",
    line_already: "already open on the computer",
    line_stale: "out of date",
    line_failed: "could not open",
    open_one: "Open {id}",
    status: "{pc} is online. Closed sessions: {n}",
    paused: "I will not write for 8 hours",
    help: "I write when an agent's session is closed, and let you open it from your phone.\n\n/status: whether the computer is online and how many sessions are closed\n/pause: do not write for 8 hours\n/help: this text",
    test: "A test from computer {pc}",
    slavic: false,
};

pub(super) const FA: Words = Words {
    connected: "انجام شد. رایانهٔ {pc} وصل شد. وقتی نشستی بسته شود خبر می‌دهم",
    title: "نشست بسته شد",
    computer: "رایانه: {pc}",
    time: "زمان: {time}",
    session: "نشست: {id}",
    reason: "دلیل: {why}",
    folder: "به پوشه‌ای بسته دست زد",
    repository: "به مخزنی بسته دست زد",
    unfinished: "بررسی آن ممکن نشد",
    open: "باز کردن",
    keep: "بسته بماند",
    ask: "نشست {id} باز شود؟",
    ask_body: "این نشست دوباره حافظه را می‌خواند و کارهای بعدی آن ثبت می‌شود، از جمله آنچه از پوشهٔ بسته به یاد دارد",
    cancel: "لغو",
    yes: "بله، باز شود",
    opened: "در {time} باز شد",
    kept: "بسته ماند",
    already: "از قبل روی رایانه باز شده است",
    stale: "این درخواست منقضی شده است. نشست را در صفحهٔ Quipu باز کنید",
    failed: "باز نشد. در صفحهٔ Quipu امتحان کنید",
    groups: [
        "{n} نشست روی {pc} بسته شد",
        "{n} نشست روی {pc} بسته شد",
        "{n} نشست روی {pc} بسته شد",
    ],
    line_opened: "در {time} باز شد",
    line_kept: "بسته ماند",
    line_already: "از قبل باز است",
    line_stale: "منقضی شده",
    line_failed: "باز نشد",
    open_one: "باز کردن {id}",
    status: "{pc} در دسترس است. نشست‌های بسته: {n}",
    paused: "تا ۸ ساعت چیزی نمی‌نویسم",
    help: "وقتی نشست عاملی بسته شود خبر می‌دهم و می‌توانید آن را از تلفن باز کنید.\n\n/status: آیا رایانه در دسترس است و چند نشست بسته است\n/pause: تا ۸ ساعت ننویس\n/help: همین راهنما",
    test: "پیام آزمایشی از رایانهٔ {pc}",
    slavic: false,
};

pub(super) const ZH: Words = Words {
    connected: "完成。电脑 {pc} 已连接。有会话被关闭时我会通知你",
    title: "会话已关闭",
    computer: "电脑：{pc}",
    time: "时间：{time}",
    session: "会话：{id}",
    reason: "原因：{why}",
    folder: "触及了封闭的文件夹",
    repository: "触及了封闭的代码仓库",
    unfinished: "无法完成检查",
    open: "打开",
    keep: "保持关闭",
    ask: "打开会话 {id}？",
    ask_body: "它将再次读取记忆，之后的工作会被记录下来，包括它从封闭文件夹中记住的内容",
    cancel: "取消",
    yes: "是的，打开",
    opened: "已于 {time} 打开",
    kept: "保持关闭",
    already: "已在电脑上打开",
    stale: "该请求已过期。请在 Quipu 页面中打开会话",
    failed: "打开失败。请在 Quipu 页面中尝试",
    groups: [
        "{pc} 上有 {n} 个会话被关闭",
        "{pc} 上有 {n} 个会话被关闭",
        "{pc} 上有 {n} 个会话被关闭",
    ],
    line_opened: "已于 {time} 打开",
    line_kept: "保持关闭",
    line_already: "已在电脑上打开",
    line_stale: "请求已过期",
    line_failed: "打开失败",
    open_one: "打开 {id}",
    status: "{pc} 在线。已关闭的会话：{n}",
    paused: "8 小时内不再通知",
    help: "当代理的会话被关闭时我会通知你，并让你用手机打开它。\n\n/status：电脑是否在线，有多少会话被关闭\n/pause：8 小时内不通知\n/help：本帮助",
    test: "来自电脑 {pc} 的测试消息",
    slavic: false,
};

pub(super) const JA: Words = Words {
    connected: "完了しました。コンピューター {pc} を接続しました。セッションが閉じられたらお知らせします",
    title: "セッションが閉じられました",
    computer: "コンピューター：{pc}",
    time: "時刻：{time}",
    session: "セッション：{id}",
    reason: "理由：{why}",
    folder: "閉じられたフォルダーに触れました",
    repository: "閉じられたリポジトリに触れました",
    unfinished: "確認できませんでした",
    open: "開く",
    keep: "閉じたままにする",
    ask: "セッション {id} を開きますか？",
    ask_body: "このセッションは再びメモリーを読み、閉じられたフォルダーから覚えていることも含めて、今後の作業が記録されます",
    cancel: "キャンセル",
    yes: "はい、開きます",
    opened: "{time} に開きました",
    kept: "閉じたままにしました",
    already: "コンピューターですでに開かれています",
    stale: "このリクエストは期限切れです。Quipu のページでセッションを開いてください",
    failed: "開けませんでした。Quipu のページで試してください",
    groups: [
        "{pc} で {n} 件のセッションが閉じられました",
        "{pc} で {n} 件のセッションが閉じられました",
        "{pc} で {n} 件のセッションが閉じられました",
    ],
    line_opened: "{time} に開きました",
    line_kept: "閉じたまま",
    line_already: "すでに開かれています",
    line_stale: "期限切れ",
    line_failed: "開けませんでした",
    open_one: "{id} を開く",
    status: "{pc} は接続中です。閉じられたセッション：{n}",
    paused: "8 時間は通知しません",
    help: "エージェントのセッションが閉じられたらお知らせし、スマートフォンから開けるようにします。\n\n/status：コンピューターの接続状態と閉じられたセッションの数\n/pause：8 時間通知しない\n/help：このヘルプ",
    test: "コンピューター {pc} からのテストです",
    slavic: false,
};

pub(super) const KO: Words = Words {
    connected: "완료했습니다. 컴퓨터 {pc}가 연결되었습니다. 세션이 닫히면 알려 드리겠습니다",
    title: "세션이 닫혔습니다",
    computer: "컴퓨터: {pc}",
    time: "시간: {time}",
    session: "세션: {id}",
    reason: "이유: {why}",
    folder: "닫힌 폴더를 건드렸습니다",
    repository: "닫힌 저장소를 건드렸습니다",
    unfinished: "확인할 수 없었습니다",
    open: "열기",
    keep: "닫힌 상태 유지",
    ask: "세션 {id}을(를) 열까요?",
    ask_body: "이 세션은 다시 메모리를 읽게 되며, 닫힌 폴더에서 기억하는 내용을 포함해 앞으로의 작업이 기록됩니다",
    cancel: "취소",
    yes: "예, 열기",
    opened: "{time}에 열었습니다",
    kept: "닫힌 상태로 두었습니다",
    already: "컴퓨터에서 이미 열렸습니다",
    stale: "만료된 요청입니다. Quipu 페이지에서 세션을 여세요",
    failed: "열지 못했습니다. Quipu 페이지에서 시도하세요",
    groups: [
        "{pc}에서 세션 {n}개가 닫혔습니다",
        "{pc}에서 세션 {n}개가 닫혔습니다",
        "{pc}에서 세션 {n}개가 닫혔습니다",
    ],
    line_opened: "{time}에 열림",
    line_kept: "닫힌 상태 유지",
    line_already: "이미 열려 있음",
    line_stale: "만료됨",
    line_failed: "열지 못함",
    open_one: "{id} 열기",
    status: "{pc}가 연결되어 있습니다. 닫힌 세션: {n}",
    paused: "8시간 동안 알리지 않습니다",
    help: "에이전트 세션이 닫히면 알려 주고 휴대전화에서 열 수 있게 합니다.\n\n/status: 컴퓨터 연결 여부와 닫힌 세션 수\n/pause: 8시간 동안 알리지 않기\n/help: 도움말",
    test: "컴퓨터 {pc}에서 보낸 테스트 메시지",
    slavic: false,
};

pub(super) const ES: Words = Words {
    connected: "Listo. El equipo {pc} está conectado. Escribiré cuando se cierre una sesión",
    title: "Sesión cerrada",
    computer: "Equipo: {pc}",
    time: "Hora: {time}",
    session: "Sesión: {id}",
    reason: "Motivo: {why}",
    folder: "tocó una carpeta cerrada",
    repository: "tocó un repositorio cerrado",
    unfinished: "no se pudo comprobar",
    open: "Abrir",
    keep: "Dejar cerrada",
    ask: "¿Abrir la sesión {id}?",
    ask_body: "Volverá a leer la memoria y lo que haga a partir de ahora se registrará, incluido lo que recuerda de la carpeta cerrada",
    cancel: "Cancelar",
    yes: "Sí, abrir",
    opened: "Abierta a las {time}",
    kept: "Se deja cerrada",
    already: "Ya está abierta en el equipo",
    stale: "La solicitud ha caducado. Abra la sesión en la página de Quipu",
    failed: "No se pudo abrir. Pruebe en la página de Quipu",
    groups: [
        "{n} sesión cerrada en {pc}",
        "{n} sesiones cerradas en {pc}",
        "{n} sesiones cerradas en {pc}",
    ],
    line_opened: "abierta a las {time}",
    line_kept: "se deja cerrada",
    line_already: "ya está abierta",
    line_stale: "caducada",
    line_failed: "no se pudo abrir",
    open_one: "Abrir {id}",
    status: "{pc} está en línea. Sesiones cerradas: {n}",
    paused: "No escribiré durante 8 horas",
    help: "Escribo cuando se cierra la sesión de un agente y permito abrirla desde el teléfono.\n\n/status: si el equipo está en línea y cuántas sesiones hay cerradas\n/pause: no escribir durante 8 horas\n/help: esta ayuda",
    test: "Prueba desde el equipo {pc}",
    slavic: false,
};

pub(super) const TR: Words = Words {
    connected: "Tamam. {pc} bilgisayarı bağlandı. Bir oturum kapatıldığında yazacağım",
    title: "Oturum kapatıldı",
    computer: "Bilgisayar: {pc}",
    time: "Saat: {time}",
    session: "Oturum: {id}",
    reason: "Neden: {why}",
    folder: "kapalı bir klasöre dokundu",
    repository: "kapalı bir depoya dokundu",
    unfinished: "denetlenemedi",
    open: "Aç",
    keep: "Kapalı kalsın",
    ask: "{id} oturumu açılsın mı?",
    ask_body: "Oturum belleği yeniden okuyacak ve bundan sonraki çalışması, kapalı klasörden hatırladıkları da dahil, kaydedilecek",
    cancel: "İptal",
    yes: "Evet, aç",
    opened: "{time} itibarıyla açıldı",
    kept: "Kapalı bırakıldı",
    already: "Bilgisayarda zaten açılmış",
    stale: "İsteğin süresi doldu. Oturumu Quipu sayfasından açın",
    failed: "Açılamadı. Quipu sayfasından deneyin",
    groups: [
        "{pc}: {n} oturum kapatıldı",
        "{pc}: {n} oturum kapatıldı",
        "{pc}: {n} oturum kapatıldı",
    ],
    line_opened: "{time} itibarıyla açıldı",
    line_kept: "kapalı bırakıldı",
    line_already: "zaten açık",
    line_stale: "süresi doldu",
    line_failed: "açılamadı",
    open_one: "{id} oturumunu aç",
    status: "{pc} çevrimiçi. Kapalı oturum sayısı: {n}",
    paused: "8 saat boyunca yazmayacağım",
    help: "Bir aracının oturumu kapatıldığında yazarım ve telefondan açmanızı sağlarım.\n\n/status: bilgisayar çevrimiçi mi, kaç oturum kapalı\n/pause: 8 saat yazma\n/help: bu yardım",
    test: "{pc} bilgisayarından deneme iletisi",
    slavic: false,
};
