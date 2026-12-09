//! Russian for the Settings screen and the page-wide failure sentences.
//! `(English text, Russian text)`; the English is exactly what
//! `screens/settings.rs` and `Failure::sentence` give to `tr`, `tf` or `tn`.

pub const TABLE: &[(&str, &str)] = &[
    // The title and the block heads
    ("Settings", "Настройки"),
    (
        "For the {space} space. Every change is written at once",
        "Для пространства {space}. Каждое изменение записывается сразу",
    ),
    ("[ AGENTS ]", "[ АГЕНТЫ ]"),
    (
        "Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.",
        "При первом запуске Codex попросит одобрить новые хуки. Пока вы их не одобрите, из Codex ничего не записывается.",
    ),
    (
        "Approved already? Nothing to do.",
        "Уже одобрили? Делать ничего не нужно.",
    ),
    ("One more step, in Codex", "Ещё один шаг в Codex"),
    ("Open Codex as you usually do", "Откройте Codex, как обычно"),
    (
        "It lists the Quipu hooks and asks whether to trust them. Approve them",
        "Он покажет хуки Quipu и спросит, доверять ли им. Одобрите",
    ),
    (
        "This page cannot see whether you approved them: Codex keeps that to itself. So no tick will ever appear here",
        "Эта страница не видит, одобрили вы хуки или нет: Codex хранит это у себя. Поэтому отметки «готово» здесь не будет",
    ),
    ("I approved them", "Я одобрил"),
    ("Remind me later", "Напомнить позже"),
    (
        "Where capture is installed. Uninstall removes only what Quipu added",
        "Где установлен захват. Удаление убирает только то, что добавил Quipu",
    ),
    ("[ MEMORY ]", "[ ПАМЯТЬ ]"),
    (
        "How records are written in this space",
        "Как записываются записи в этом пространстве",
    ),
    ("[ THIS PAGE ]", "[ ЭТА СТРАНИЦА ]"),
    (
        "Only how this window looks. Nothing about memory changes",
        "Только внешний вид этого окна. Память не меняется",
    ),
    ("[ QUALITY ]", "[ КАЧЕСТВО ]"),
    (
        "The latest measurements on real sessions. Read only",
        "Последние замеры на настоящих сессиях. Только чтение",
    ),
    // Agents
    (
        "Hooks, the MCP server and a block in {file}",
        "Хуки, MCP-сервер и блок в {file}",
    ),
    (
        "Found {found} of {expected} hooks, {mcp}, {block}",
        "Найдено хуков: {found} из {expected}, {mcp}, {block}",
    ),
    ("the MCP server entry", "запись MCP-сервера"),
    ("no MCP server entry", "нет записи MCP-сервера"),
    ("the block in {file}", "блок в {file}"),
    ("no block in {file}", "нет блока в {file}"),
    (
        "Install adds hooks, the MCP server and a block in {file}",
        "Установка добавит хуки, MCP-сервер и блок в {file}",
    ),
    ("Removing…", "Удаление…"),
    ("Installing…", "Установка…"),
    (
        "Installed for this space",
        "Установлено для этого пространства",
    ),
    ("Partly installed", "Установлено частично"),
    (
        "Installed for space {space}",
        "Установлено для пространства {space}",
    ),
    (
        "Monocode keeps a Claude config for each signed-in account. Each is installed on its own",
        "Monocode хранит отдельный конфиг Claude для каждого аккаунта. Каждый устанавливается отдельно",
    ),
    ("{here} of {total} accounts here", "Здесь {here} из {total} аккаунтов"),
    ("Default account", "Аккаунт по умолчанию"),
    ("Same as Claude Code above", "Как у Claude Code выше"),
    ("Last used {when}", "Использовался {when}"),
    (
        "Monocode picks the hooks up on the next turn of a session. Accounts nobody is signed in to are not listed",
        "Monocode подхватит хуки на следующем ходе сессии. Аккаунты без входа не показаны",
    ),
    ("Not installed", "Не установлено"),
    ("Install", "Установить"),
    ("Cancel", "Отмена"),
    ("Uninstall", "Удалить"),
    ("the hooks", "хуки"),
    ("{n} hook|{n} hooks", "{n} хук|{n} хука|{n} хуков"),
    (
        "the quipu entry in the list of MCP servers",
        "запись quipu в списке MCP-серверов",
    ),
    ("the marked block in {file}", "отмеченный блок в {file}"),
    ("Uninstall from {agent}", "Удалить из {agent}"),
    (
        "This removes exactly three things, and nothing else",
        "Удаляются ровно три вещи, и больше ничего",
    ),
    (
        "Records, the queue and the settings stay on disk. Installing again brings capture back",
        "Записи, очередь и настройки остаются на диске. Повторная установка вернёт захват",
    ),
    // Memory
    ("Language of the records", "Язык записей"),
    (
        "One language per space. Records already written stay as they are",
        "Один язык на пространство. Уже написанные записи остаются как есть",
    ),
    ("Second opinion", "Второе мнение"),
    (
        "Another model reads each new record and doubts the weak ones. A doubted record is kept, ranked lower, and left out of session start",
        "Другая модель читает каждую новую запись и ставит под сомнение слабые. Сомнительная запись сохраняется, ранжируется ниже и не попадает в начало сессии",
    ),
    (
        "A work space never sends a record's text to a service: no second opinion here",
        "Рабочее пространство никогда не отправляет текст записи сервису: второго мнения здесь нет",
    ),
    ("Kind", "Тип"),
    ("Model", "Модель"),
    ("Threshold", "Порог"),
    (
        "From 0 to 1. A record whose score is under it is doubted",
        "От 0 до 1. Запись с оценкой ниже порога считается сомнительной",
    ),
    (
        "Read {judged} records in the last day and doubted {doubted}",
        "Прочитано записей за последние сутки: {judged}, под сомнением: {doubted}",
    ),
    (
        "No record read in the last day",
        "За последние сутки ни одна запись не прочитана",
    ),
    ("not built yet", "ещё не сделано"),
    ("Probe", "Проверить"),
    (
        "Type a model, then switch it on",
        "Введите модель, затем включите",
    ),
    (
        "The key for {service} is missing. Add it on Models and cost",
        "Нет ключа для {service}. Добавьте его в разделе «Модели и стоимость»",
    ),
    ("Models and cost →", "Модели и стоимость →"),
    // Kept out
    ("Type a pattern first", "Сначала введите шаблон"),
    (
        "Not added. A pattern is a host and a path, like github.com/acme/*. No https://, no user name, no spaces",
        "Не добавлено. Шаблон состоит из хоста и пути, например github.com/acme/*. Без https://, без имени пользователя, без пробелов",
    ),
    (
        "Not added. After the host comes a path, like github.com/acme/* for everything of one owner",
        "Не добавлено. После хоста должен идти путь, например github.com/acme/* для всего, что принадлежит одному владельцу",
    ),
    (
        "Not added. This pattern is already in the list",
        "Не добавлено. Этот шаблон уже есть в списке",
    ),
    (
        "Added. Sessions in {pattern} are no longer captured",
        "Добавлено. Сессии в {pattern} больше не захватываются",
    ),
    ("Type an address", "Введите адрес"),
    ("Not a repository address", "Это не адрес репозитория"),
    (
        "{key} is refused, it matches {pattern}. Nothing from it is captured",
        "{key} отклонён: совпадает с {pattern}. Ничего из него не захватывается",
    ),
    (
        "{key} is allowed in this space",
        "{key} разрешён в этом пространстве",
    ),
    ("Press Enter to add", "Нажмите Enter, чтобы добавить"),
    (
        "{n} pattern. Press Enter to add|{n} patterns. Press Enter to add",
        "{n} шаблон. Нажмите Enter, чтобы добавить|{n} шаблона. Нажмите Enter, чтобы добавить|{n} шаблонов. Нажмите Enter, чтобы добавить",
    ),
    (
        "[ KEPT OUT OF THIS MEMORY ]",
        "[ ИСКЛЮЧЕНО ИЗ ЭТОЙ ПАМЯТИ ]",
    ),
    (
        "A session in one of these repositories is not captured at all. A star stands for anything",
        "Сессия в любом из этих репозиториев не захватывается совсем. Звёздочка заменяет что угодно",
    ),
    ("Test an address →", "Проверить адрес →"),
    ("Nothing is kept out", "Ничего не исключено"),
    (
        "Every repository you open with an agent is remembered here. Add the ones that belong to another space, such as your employer’s",
        "Каждый репозиторий, который вы открываете с агентом, запоминается здесь. Добавьте те, что относятся к другому пространству, например рабочие",
    ),
    ("Remove {pattern}", "Убрать {pattern}"),
    (
        "Removed. Sessions in {pattern} are captured again from now on",
        "Убрано. Сессии в {pattern} снова захватываются",
    ),
    ("Remove", "Убрать"),
    (
        "Add a pattern, like github.com/acme/*",
        "Добавьте шаблон, например github.com/acme/*",
    ),
    (
        "A repository pattern to keep out",
        "Шаблон репозитория, который нужно исключить",
    ),
    ("Keep out", "Исключить"),
    (
        "An address to test, like github.com/acme/api",
        "Адрес для проверки, например github.com/acme/api",
    ),
    (
        "A repository address to test",
        "Адрес репозитория для проверки",
    ),
    // This page
    ("Interface language", "Язык интерфейса"),
    (
        "Records keep the language they were written in",
        "Записи остаются на том языке, на котором были написаны",
    ),
    ("Theme", "Тема"),
    (
        "System follows your computer",
        "«Системная» следует за вашим компьютером",
    ),
    ("System", "Системная"),
    ("Dark", "Тёмная"),
    ("Light", "Светлая"),
    // Quality
    ("Hook, ms", "Хук, мс"),
    (
        "Recall, {n} question|Recall, {n} questions",
        "Поиск, {n} вопрос|Поиск, {n} вопроса|Поиск, {n} вопросов",
    ),
    ("Correct", "Верно"),
    ("Partial", "Частично"),
    ("Wrong", "Неверно"),
    ("Not found", "Не найдено"),
    (
        "Record audit, {n} record|Record audit, {n} records",
        "Аудит записей, {n} запись|Аудит записей, {n} записи|Аудит записей, {n} записей",
    ),
    ("Useful", "Полезные"),
    ("Noise", "Шум"),
    ("Duplicate", "Дубли"),
    ("Taken {taken}. {source}", "Снято {taken}. {source}"),
    // About
    ("[ ABOUT ]", "[ О ПРОГРАММЕ ]"),
    ("Version ", "Версия "),
    ("Data ", "Данные "),
    ("This machine ", "Эта машина "),
    (
        "This window closes itself after {n} minute unused|This window closes itself after {n} minutes unused",
        "Это окно закроется само, если не пользоваться им {n} минуту|Это окно закроется само, если не пользоваться им {n} минуты|Это окно закроется само, если не пользоваться им {n} минут",
    ),
    // The failure sentences (api.rs)
    ("Quipu is not answering", "Quipu не отвечает"),
    (
        "This window has no key. Open the address that quipu ui printed",
        "У этого окна нет ключа. Откройте адрес, который напечатал quipu ui",
    ),
];
