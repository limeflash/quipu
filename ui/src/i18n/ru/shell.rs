//! Russian for the frame (header, sections, failures), the shared wording of
//! `fmt.rs` (times, dates, machines, kinds), the Overview with its map, Privacy
//! and Sharing. `(English text, Russian text)`; keep the `{name}` parts.

pub const TABLE: &[(&str, &str)] = &[
    // app.rs: the frame
    (
        "A secret was removed here before anything was stored",
        "Секрет удалён здесь до того, как что-либо было сохранено",
    ),
    ("secret removed: ", "секрет удалён: "),
    (
        "The window closes itself after 30 minutes without use. Capture and search keep working without it. Start it again with ",
        "Окно закрывается само после 30 минут без использования. Захват и поиск работают и без него. Запустить снова: ",
    ),
    ("Memory", "Память"),
    ("About you", "О вас"),
    ("Connections", "Подключения"),
    ("Machines", "Машины"),
    ("Storage & sync", "Хранилище"),
    ("Models & cost", "Модели и стоимость"),
    ("Sharing", "Общий доступ"),
    ("This space", "Это пространство"),
    ("Privacy", "Приватность"),
    ("Settings", "Настройки"),
    ("Connecting", "Подключение"),
    ("Not connected", "Нет связи"),
    (
        "{n} problem|{n} problems",
        "{n} проблема|{n} проблемы|{n} проблем",
    ),
    ("Capturing, not compressing", "Захват идёт, сжатия нет"),
    ("Nothing captured yet", "Пока ничего не захвачено"),
    ("Memory is being written", "Память пишется"),
    ("Search memory", "Поиск по памяти"),
    ("Sections", "Разделы"),
    // fmt.rs: times, dates, names
    ("just now", "только что"),
    ("{n} min ago", "{n} мин назад"),
    ("{n} h ago", "{n} ч назад"),
    ("yesterday", "вчера"),
    (
        "{n} day ago|{n} days ago",
        "{n} день назад|{n} дня назад|{n} дней назад",
    ),
    (
        "{n} week ago|{n} weeks ago",
        "{n} неделю назад|{n} недели назад|{n} недель назад",
    ),
    ("Jan", "янв"),
    ("Feb", "фев"),
    ("Mar", "мар"),
    ("Apr", "апр"),
    ("May", "мая"),
    ("Jun", "июн"),
    ("Jul", "июл"),
    ("Aug", "авг"),
    ("Sep", "сен"),
    ("Oct", "окт"),
    ("Nov", "ноя"),
    ("Dec", "дек"),
    ("under a minute", "меньше минуты"),
    ("{n} min", "{n} мин"),
    ("{h} h {m} min", "{h} ч {m} мин"),
    ("no project", "без проекта"),
    ("about you", "о вас"),
    ("this machine", "эта машина"),
    ("machine {id}", "машина {id}"),
    ("rule", "правило"),
    ("fact about you", "факт о вас"),
    ("decision", "решение"),
    ("architecture", "архитектура"),
    ("bugfix", "исправление"),
    ("feature", "функция"),
    ("refactor", "рефакторинг"),
    ("config", "конфигурация"),
    ("pattern", "паттерн"),
    ("discovery", "находка"),
    ("learning", "урок"),
    ("Session of {when}", "Сессия от {when}"),
    ("live", "идёт"),
    ("waiting", "ждёт"),
    ("set aside", "отложена"),
    ("done", "готова"),
    // overview.rs
    (
        "Install the hooks into an agent",
        "Установите хуки в агента",
    ),
    (
        "Claude Code or Codex. This is what captures a session",
        "Claude Code или Codex. Именно хуки захватывают сессию",
    ),
    ("Not available yet", "Пока недоступно"),
    ("Install hooks", "Установить хуки"),
    ("Choose a model", "Выбрать модель"),
    (
        "It turns captured sessions into records. You can do this later, capture works without it",
        "Она превращает захваченные сессии в записи. Можно сделать позже, захват работает и без неё",
    ),
    ("Connect a store", "Подключить хранилище"),
    (
        "Only needed for a second machine. Local only is a complete setup",
        "Нужно только для второй машины. Только локально — тоже полноценная настройка",
    ),
    ("Needs attention", "Требует внимания"),
    ("[ NEEDS ATTENTION ]", "[ ТРЕБУЕТ ВНИМАНИЯ ]"),
    ("Retry", "Повторить"),
    ("Rebuild index", "Перестроить индекс"),
    ("[ CAPTURE ]", "[ ЗАХВАТ ]"),
    ("Nothing waiting", "Ничего не ждёт"),
    (
        "{n} event waiting|{n} events waiting",
        "{n} событие ждёт|{n} события ждут|{n} событий ждут",
    ),
    ("oldest {when}", "самое старое: {when}"),
    (
        "{n} session set aside|{n} sessions set aside",
        "{n} сессия отложена|{n} сессии отложены|{n} сессий отложено",
    ),
    ("[ MODELS ]", "[ МОДЕЛИ ]"),
    ("None connected", "Нет подключённых"),
    (
        "Sessions are captured but not turned into records",
        "Сессии захватываются, но не превращаются в записи",
    ),
    (" · tried again at {time}", " · повторная попытка в {time}"),
    ("[ LAST 24 HOURS ]", "[ ЗА ПОСЛЕДНИЕ 24 ЧАСА ]"),
    (
        "{n} record|{n} records",
        "{n} запись|{n} записи|{n} записей",
    ),
    (
        "from {calls} calls, {input} tokens in, {output} out",
        "вызовов: {calls}, токенов на входе: {input}, на выходе: {output}",
    ),
    (
        "{n} failed round|{n} failed rounds",
        "{n} неудачный раунд|{n} неудачных раунда|{n} неудачных раундов",
    ),
    (
        "second opinion: {judged} judged, {doubted} doubted",
        "второе мнение: оценено {judged}, усомнилось в {doubted}",
    ),
    ("[ SYNC ]", "[ СИНХРОНИЗАЦИЯ ]"),
    ("Local only", "Только локально"),
    (
        "No store connected, which is a complete setup",
        "Хранилище не подключено, это тоже полноценная настройка",
    ),
    ("A shared folder", "Общая папка"),
    (
        "Not paired yet. Run quipu pair show, or quipu pair join",
        "Сопряжения ещё нет. Выполните quipu pair show или quipu pair join",
    ),
    (
        "Paired. Nothing taken from another machine yet",
        "Сопряжено. С другой машины пока ничего не взято",
    ),
    (
        "Paired with {n} other machine|Paired with {n} other machines",
        "Сопряжено с {n} другой машиной|Сопряжено с {n} другими машинами|Сопряжено с {n} другими машинами",
    ),
    ("Last synced {when}", "Синхронизировано: {when}"),
    ("Not synced yet", "Ещё не синхронизировано"),
    ("[ RECENT SESSIONS ]", "[ ПОСЛЕДНИЕ СЕССИИ ]"),
    ("All sessions →", "Все сессии →"),
    ("No sessions yet", "Сессий пока нет"),
    // map.rs
    (
        "Each record will show here as a dot once the first session is captured",
        "Каждая запись появится здесь точкой, когда будет захвачена первая сессия",
    ),
    ("Reading", "Чтение"),
    (" · out of date", " · устарела"),
    (
        " · {week} this week · last written {when}",
        " · {week} за эту неделю · последняя запись: {when}",
    ),
    (" in every project", " во всех проектах"),
    ("As of {date}", "На {date}"),
    (
        "{n} record was written since then|{n} records were written since then",
        "С тех пор записано: {n}|С тех пор записано: {n}|С тех пор записано: {n}",
    ),
    ("nothing waiting", "ничего не ждёт"),
    (
        "Capturing, not compressing · {waiting}",
        "Захват идёт, сжатия нет · {waiting}",
    ),
    (
        "Nothing written in the last day",
        "За последние сутки ничего не записано",
    ),
    (
        "{n} written in the last day",
        "За последние сутки записано: {n}",
    ),
    (
        "the {n} oldest record has no room here|the {n} oldest records have no room here",
        "{n} самая старая запись не поместилась|{n} самые старые записи не поместились|{n} самых старых записей не поместились",
    ),
    ("records so far", "записей пока"),
    (
        "records in {n} project|records in {n} projects",
        "записей в {n} проекте|записей в {n} проектах|записей в {n} проектах",
    ),
    ("Open records →", "Открыть записи →"),
    ("Rescan", "Пересканировать"),
    ("Memory map", "Карта памяти"),
    (
        "Every record drawn as a dot, grouped by project",
        "Каждая запись нарисована точкой, сгруппированы по проектам",
    ),
    ("Color the dots by", "Цвет точек по"),
    ("Project", "Проект"),
    ("Kind", "Тип"),
    ("Machine", "Машина"),
    ("Rewind", "Назад во времени"),
    (
        "Show memory as it was up to 30 days ago",
        "Показать память такой, какой она была до 30 дней назад",
    ),
    ("Today", "Сегодня"),
    (
        "{n} out-of-date record is hidden from this view. Nothing was deleted|{n} out-of-date records are hidden from this view. Nothing was deleted",
        "{n} устаревшая запись скрыта из этого вида. Ничего не удалено|{n} устаревшие записи скрыты из этого вида. Ничего не удалено|{n} устаревших записей скрыто из этого вида. Ничего не удалено",
    ),
    (
        "{n} record is out of date. It shows as a hollow dot and is kept for history|{n} records are out of date. They show as hollow dots and are kept for history",
        "{n} запись устарела. Она показана пустой точкой и хранится для истории|{n} записи устарели. Они показаны пустыми точками и хранятся для истории|{n} записей устарело. Они показаны пустыми точками и хранятся для истории",
    ),
    ("Show them", "Показать"),
    ("Hide from view", "Скрыть"),
    // privacy.rs
    (
        "Secrets are removed before anything touches the disk",
        "Секреты удаляются до того, как что-либо попадёт на диск",
    ),
    (
        "[ TRY IT. RUNS ON THIS MACHINE ]",
        "[ ПОПРОБУЙТЕ. РАБОТАЕТ НА ЭТОЙ МАШИНЕ ]",
    ),
    ("Paste any text", "Вставьте любой текст"),
    ("What would be stored", "Что было бы сохранено"),
    (
        "Nothing here looks like a secret. ",
        "Здесь нет ничего похожего на секрет. ",
    ),
    (
        "{n} secret would be removed. |{n} secrets would be removed. ",
        "{n} секрет будет удалён. |{n} секрета будут удалены. |{n} секретов будет удалено. ",
    ),
    (
        "This is the same scanner that reads every captured event",
        "Это тот же сканер, который читает каждое захваченное событие",
    ),
    (
        "[ REPOSITORIES THIS SPACE REFUSES ]",
        "[ РЕПОЗИТОРИИ, КОТОРЫЕ ЭТО ПРОСТРАНСТВО ОТКЛОНЯЕТ ]",
    ),
    (
        "None. This space records every repository",
        "Нет. Это пространство записывает каждый репозиторий",
    ),
    ("Test a repository address", "Проверить адрес репозитория"),
    ("Not a repository address", "Это не адрес репозитория"),
    (
        "{key} is refused, it matches {pattern}. Nothing from it is captured",
        "{key} отклонён, он подходит под {pattern}. Из него ничего не захватывается",
    ),
    (
        "{key} is allowed in this space",
        "{key} разрешён в этом пространстве",
    ),
    (
        "Raw events are kept for {n} day on this machine and are never synced|Raw events are kept for {n} days on this machine and are never synced",
        "Сырые события хранятся {n} день на этой машине и никогда не синхронизируются|Сырые события хранятся {n} дня на этой машине и никогда не синхронизируются|Сырые события хранятся {n} дней на этой машине и никогда не синхронизируются",
    ),
    (
        "Records and summaries stay. Session timelines for the last {n} day are lost|Records and summaries stay. Session timelines for the last {n} days are lost",
        "Записи и сводки остаются. Хронология сессий за последний {n} день теряется|Записи и сводки остаются. Хронология сессий за последние {n} дня теряется|Записи и сводки остаются. Хронология сессий за последние {n} дней теряется",
    ),
    ("Delete all raw events", "Удалить все сырые события"),
    // sharing.rs
    (
        "Sharing is off for this space. Nothing from a work space is ever shared",
        "Общий доступ в этом пространстве выключен. Ничего из рабочего пространства никогда не передаётся",
    ),
    (
        "Sharing uses the connected store. Each friend gets a token of their own",
        "Общий доступ использует подключённое хранилище. У каждого друга свой токен",
    ),
    (
        "Both need a store every member can reach. This space is local only",
        "Для обоих нужно хранилище, доступное каждому участнику. Это пространство только локальное",
    ),
    (
        "Your memory stays yours. A share is a separate box with its own key that you and the people you invite both put chosen projects into",
        "Ваша память остаётся вашей. Общий доступ — отдельный ящик со своим ключом, в который вы и приглашённые вами люди кладёте выбранные проекты",
    ),
    (
        "A share shows the other person records and session summaries, so they see what you worked on and when. What they already received cannot be taken back. Your rules, prompts and raw events are never shared",
        "Общий доступ показывает другому человеку записи и сводки сессий, так что он видит, над чем и когда вы работали. Уже полученное не вернуть. Ваши правила, промпты и сырые события никогда не передаются",
    ),
    ("not built yet", "ещё не сделано"),
    ("Share a project", "Поделиться проектом"),
    ("Join a share", "Присоединиться к общему доступу"),
    ("No model can answer", "Ни одна модель не отвечает"),
    // The memory map: groups, archive, pins and order
    (
        "{n} more project|{n} more projects",
        "ещё {n} проект|ещё {n} проекта|ещё {n} проектов",
    ),
    (
        "Archive, {n}",
        "Архив, {n}",
    ),
    (
        "One dot is one record",
        "Одна точка — одна запись",
    ),
    (
        "One dot is {n} records",
        "Одна точка — {n} записей",
    ),
    (
        "Colour goes to the largest projects. Pin one to keep its colour",
        "Цвет получают самые большие проекты. Закрепите проект, чтобы сохранить его цвет",
    ),
    (
        "Colour goes to the most recently written projects. Pin one to keep its colour",
        "Цвет получают проекты, куда писали последними. Закрепите проект, чтобы сохранить его цвет",
    ),
    (
        "{n} pinned, then the largest projects",
        "Закреплено: {n}, дальше самые большие проекты",
    ),
    (
        "{n} pinned, then the most recently written projects",
        "Закреплено: {n}, дальше проекты, куда писали последними",
    ),
    (
        "Order by",
        "Порядок",
    ),
    (
        "Order projects by",
        "Порядок проектов",
    ),
    (
        "Size",
        "Размер",
    ),
    (
        "Last record",
        "Последняя запись",
    ),
    (
        "Unpin {name}",
        "Открепить {name}",
    ),
    (
        "Pin {name}",
        "Закрепить {name}",
    ),
    (
        "Written to in the last 30 days",
        "Были записи за последние 30 дней",
    ),
    (
        "Archive",
        "Архив",
    ),
    (
        "{n} project with nothing new for over 30 days|{n} projects with nothing new for over 30 days",
        "{n} проект без нового больше 30 дней|{n} проекта без нового больше 30 дней|{n} проектов без нового больше 30 дней",
    ),
    (
        "Find a project",
        "Найти проект",
    ),
    (
        "Pinning one brings it back into colour",
        "Закреплённый проект снова получает цвет",
    ),
    (
        "Pin one to give it a colour on the map",
        "Закрепите проект, чтобы дать ему цвет на карте",
    ),
    (
        "No project matches",
        "Нет такого проекта",
    ),
    (
        "Pin {name} to give it a colour",
        "Закрепить {name}, чтобы дать ему цвет",
    ),
    (
        "Open {name}",
        "Открыть {name}",
    ),
    // Security
    ("Security", "Безопасность"),
    (
        "A closed session does not read the memory and is not recorded. A new session works as usual",
        "Закрытая сессия не читает память и не записывается. Новая сессия работает как обычно",
    ),
    ("Loading", "Загрузка"),
    ("The page did not load", "Не удалось загрузить страницу"),
    (
        "Quipu did not answer. Closed sessions stay closed",
        "Quipu не ответил. Закрытые сессии остаются закрытыми",
    ),
    ("No closed sessions", "Закрытых сессий нет"),
    (
        "Nothing is closed off from the memory, so there is nothing to touch by accident",
        "От памяти ничего не закрыто, поэтому задеть закрытое нельзя",
    ),
    (
        "If a session touches something closed, it appears here with the reason",
        "Если сессия заденет закрытое, она появится здесь вместе с причиной",
    ),
    ("Closed sessions", "Закрытые сессии"),
    (
        "{n} session closed by an older version|{n} sessions closed by an older version",
        "{n} сессия от старой версии программы|{n} сессии от старой версии программы|{n} сессий от старой версии программы",
    ),
    ("Reason unknown", "Причина неизвестна"),
    (
        "The {shown} newest are shown. {n} more is older|The {shown} newest are shown. {n} more are older",
        "Показаны {shown} новых. Ещё {n} сессия старше|Показаны {shown} новых. Ещё {n} сессии старше|Показаны {shown} новых. Ещё {n} сессий старше",
    ),
    (
        "older, not shown|older, not shown",
        "старше, не показана|старше, не показаны|старше, не показаны",
    ),
    (
        "closed session|closed sessions",
        "закрытая сессия|закрытые сессии|закрытых сессий",
    ),
    (
        "being checked|being checked",
        "проверяется|проверяются|проверяются",
    ),
    (
        "touched something closed|touched something closed",
        "задела закрытое|задели закрытое|задели закрытое",
    ),
    (
        "not checked|not checked",
        "не проверена|не проверены|не проверены",
    ),
    (
        "reason unknown|reason unknown",
        "причина неизвестна|причина неизвестна|причина неизвестна",
    ),
    ("Shorten", "Короче"),
    ("Show all", "Целиком"),
    ("closed today at {time}", "закрыта сегодня в {time}"),
    ("closed yesterday at {time}", "закрыта вчера в {time}"),
    ("closed on {date}", "закрыта {date}"),
    ("Session {id}", "Сессия {id}"),
    (
        "Could not open it. Quipu did not answer, and the session is still closed",
        "Не удалось открыть. Quipu не ответил, сессия осталась закрытой",
    ),
    ("Could not open it: {why}", "Не удалось открыть: {why}"),
    ("Touched a closed folder", "Задела закрытую папку"),
    ("Touched a closed repository", "Задела закрытый репозиторий"),
    ("Touched something closed", "Задела закрытое"),
    ("Still being checked", "Ещё проверяется"),
    ("Could not be checked", "Не удалось проверить"),
    (
        "It opens by itself if it touched nothing closed",
        "Откроется сама, если не задела ничего закрытого",
    ),
    (
        "The check of one of its commands did not finish, so it stays closed until you open it",
        "Проверка одной из её команд не закончилась, поэтому она закрыта, пока вы её не откроете",
    ),
    (
        "Closed by an older version",
        "Закрыта старой версией программы",
    ),
    (
        "The session will read the memory again, and its further work will be recorded, including what it remembers from the closed folder",
        "Сессия снова будет читать память, и её дальнейшая работа будет записываться, включая то, что она помнит из закрытой папки",
    ),
    (
        "The session will read the memory again, and its further work will be recorded, including what it remembers from the closed repository",
        "Сессия снова будет читать память, и её дальнейшая работа будет записываться, включая то, что она помнит из закрытого репозитория",
    ),
    (
        "The session will read the memory again, and its further work will be recorded, including anything it remembers from a closed place",
        "Сессия снова будет читать память, и её дальнейшая работа будет записываться, включая то, что она может помнить из закрытого",
    ),
    (
        "What was done while it was closed will not reach the memory",
        "Сделанное за время закрытия в память не попадёт",
    ),
    (
        "The check is done",
        "Проверка закончилась",
    ),
    (
        "It reads the memory again, and its work is recorded",
        "Она снова читает память, и её работа записывается",
    ),
    ("Open again", "Открыта"),
    ("Open session", "Открыть сессию"),
    ("Open it?", "Открыть?"),
    ("Open", "Открыть"),
    ("Opening…", "Открывается…"),
    ("Closed off from the memory", "Что закрыто от памяти"),
    ("Folders", "Папки"),
    ("Edited in the settings file", "Правятся в файле настроек"),
    ("No folder is closed", "Ни одна папка не закрыта"),
    ("Repositories", "Репозитории"),
    ("Change in Settings →", "Изменить в настройках →"),
    ("No repository is closed", "Ни один репозиторий не закрыт"),
    ("{n} of those shown", "{n} из показанных"),
    (
        "{n} session|{n} sessions",
        "{n} сессия|{n} сессии|{n} сессий",
    ),
    ("Open Security →", "Открыть «Безопасность» →"),
];
