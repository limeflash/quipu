//! Russian for Models and Machines: the chain of models with its rows and the
//! form that adds one, the keys the models need, and the machines of the space.

pub const TABLE: &[(&str, &str)] = &[
    // Models: the note above the chain
    (
        "No model can be reached. {n} captured events are waiting, and nothing is lost",
        "Ни одна модель не отвечает. Ждут захваченные события: {n}. Ничего не потеряно",
    ),
    (
        "There is no backup. If this model stops answering, sessions wait until it is back",
        "Резервной модели нет. Если эта модель перестанет отвечать, сессии будут ждать её возвращения",
    ),
    // Models: a row
    ("off", "выкл."),
    ("main", "основная"),
    ("backup {n}", "резерв {n}"),
    ("Writing the records now", "Пишет записи"),
    ("Ready", "Готова"),
    (
        "Not answering, next try {time}",
        "Не отвечает, следующая попытка в {time}",
    ),
    ("Not answering", "Не отвечает"),
    (
        "Switched off, next try {time}",
        "Выключена, следующая попытка в {time}",
    ),
    ("Switched off", "Выключена"),
    ("Use {model}", "Использовать {model}"),
    (
        "{used} of {limit} calls this hour",
        "{used} из {limit} вызовов за этот час",
    ),
    (
        "{n} call this hour, no limit|{n} calls this hour, no limit",
        "{n} вызов за этот час, без лимита|{n} вызова за этот час, без лимита|{n} вызовов за этот час, без лимита",
    ),
    ("Trying…", "Проверка…"),
    (
        "Has options set by hand, kept as they are",
        "Параметры заданы вручную, оставлены как есть",
    ),
    ("Make main", "Сделать основной"),
    ("Probe", "Проба"),
    ("Move up", "Вверх"),
    ("Move down", "Вниз"),
    ("Remove", "Убрать"),
    // Models: the screen
    ("Models and cost", "Модели и стоимость"),
    ("Probing", "Проверка"),
    ("Probe all", "Проверить все"),
    ("No model yet", "Моделей пока нет"),
    (
        "Sessions are captured but not turned into records. Add the first model below",
        "Сессии захватываются, но не превращаются в записи. Добавьте первую модель ниже",
    ),
    ("if it does not answer", "если не отвечает"),
    ("second opinion", "второе мнение"),
    ("[ SECOND OPINION ]", "[ ВТОРОЕ МНЕНИЕ ]"),
    ("This hour", "Этот час"),
    ("of {limit}", "из {limit}"),
    (
        "Not part of the chain. It reads each record after it is written",
        "Не входит в цепочку. Читает каждую запись после того, как она написана",
    ),
    ("No second opinion", "Нет второго мнения"),
    (
        "Every record is kept as the chain wrote it. A second model can doubt the weak ones and keep them out of session start",
        "Каждая запись остаётся такой, как её написала цепочка. Вторая модель может усомниться в слабых и не пускать их в начало сессии",
    ),
    ("Add one", "Добавить"),
    ("Change", "Изменить"),
    ("Ready · {service}", "Готово · {service}"),
    (
        "Switched off by hand. Records are kept without a second look",
        "Выключено вручную. Записи сохраняются без второго взгляда",
    ),
    ("Doubted, 24 h", "Под сомнением, 24 ч"),
    ("{doubted} of {judged}", "{doubted} из {judged}"),
    (
        "Nothing judged while off",
        "Пока выключено, ничего не оценивается",
    ),
    (
        "{judged} judged, {doubted} doubted in the last 24 hours",
        "за последние 24 часа оценено: {judged}, под сомнением: {doubted}",
    ),
    ("[ CALLS PER DAY, 30 DAYS ]", "[ ВЫЗОВЫ В ДЕНЬ, 30 ДНЕЙ ]"),
    ("backups", "резервные"),
    ("one square is {n} calls", "один квадрат — {n} вызовов"),
    ("today", "сегодня"),
    ("Provider", "Провайдер"),
    ("Calls", "Вызовы"),
    ("Tokens in", "Токены, вход"),
    ("From cache", "Из кэша"),
    ("Tokens out", "Токены, выход"),
    ("Share", "Доля"),
    ("not reported", "нет данных"),
    // Model operations and the add form
    (
        "Answered in {ms} ms ({input} tokens in, {output} out)",
        "Ответила за {ms} мс ({input} токенов на входе, {output} на выходе)",
    ),
    ("did not answer", "не ответила"),
    ("Switched on", "Включена"),
    (
        "Switched off. It stays off until you switch it on",
        "Выключена. Остаётся выключенной, пока вы её не включите",
    ),
    (
        "Order changed. {model} is the main model now",
        "Порядок изменён. Теперь основная модель — {model}",
    ),
    ("Order changed", "Порядок изменён"),
    ("Removed", "Убрана"),
    (
        "Added at the end of the chain. Try it with Probe",
        "Добавлена в конец цепочки. Проверьте её кнопкой «Проба»",
    ),
    ("Type a model name first", "Сначала введите название модели"),
    (
        "Not added. A model name is letters, digits and . _ - : /",
        "Не добавлено. Название модели — буквы, цифры и . _ - : /",
    ),
    (
        "Not added. Effort is one short word, like think or high",
        "Не добавлено. Усилие — одно короткое слово, например think или high",
    ),
    (
        "Not added. Calls per hour is a number, or empty for no limit",
        "Не добавлено. Вызовов в час — число, или пусто, если лимита нет",
    ),
    (
        "Not added. This model is already in the chain",
        "Не добавлено. Эта модель уже в цепочке",
    ),
    ("Writing", "Запись"),
    (
        "The first model you add becomes the main one",
        "Первая добавленная модель становится основной",
    ),
    (
        "A new model goes to the end of the chain",
        "Новая модель попадает в конец цепочки",
    ),
    ("Kind", "Тип"),
    ("Model", "Модель"),
    ("Effort", "Усилие"),
    ("Calls per hour", "Вызовов в час"),
    ("no limit", "без лимита"),
    ("Add a model", "Добавить модель"),
    // Changing a model where it stands
    ("Change the model", "Изменить модель"),
    ("Its options were set by hand in the config file. Change it there", "Её параметры заданы вручную в файле настроек. Меняйте её там"),
    ("Save", "Сохранить"),
    ("Not saved. A model name is letters, digits and . _ - : /", "Не сохранено. Название модели — буквы, цифры и . _ - : /"),
    ("Not saved. Effort is one short word, like think or high", "Не сохранено. Усилие — одно короткое слово, например think или high"),
    ("Not saved. Calls per hour is a number, or empty for no limit", "Не сохранено. Вызовов в час — число, или пусто, если лимита нет"),
    ("Not saved. This model is already in the chain", "Не сохранено. Эта модель уже в цепочке"),
    // Keys
    (
        "Saved. A hook started by an agent can use it",
        "Сохранён. Хук, запущенный агентом, может его использовать",
    ),
    (
        "Only in the environment of this page\u{2019}s program. A hook started by an agent does not see that: save it here too",
        "Только в окружении программы этой страницы. Хук, запущенный агентом, его не видит: сохраните ключ и здесь",
    ),
    (
        "Missing. Events wait in the queue and no records are written from them",
        "Ключа нет. События ждут в очереди, записи из них не создаются",
    ),
    (
        "Paste a new key to replace it",
        "Вставьте новый ключ, чтобы заменить",
    ),
    ("Paste the key", "Вставьте ключ"),
    ("{label} key", "Ключ {label}"),
    (
        "The provider took it ({ms} ms). Saved",
        "Провайдер принял ключ ({ms} мс). Сохранён",
    ),
    ("the provider did not take it", "провайдер не принял ключ"),
    ("Not saved. {why}", "Не сохранён. {why}"),
    ("Hide", "Скрыть"),
    ("Show", "Показать"),
    ("Trying it\u{2026}", "Проверка\u{2026}"),
    ("Save and test", "Сохранить и проверить"),
    ("[ KEYS ]", "[ КЛЮЧИ ]"),
    (
        "The models above need these to answer",
        "Они нужны моделям выше, чтобы отвечать",
    ),
    (
        "A key is tried with one real request first and kept only if the provider takes it. It is stored in a file only you can read and is never shown again",
        "Ключ сначала проверяется одним настоящим запросом и сохраняется, только если провайдер его принял. Он лежит в файле, который можете читать только вы, и больше не показывается",
    ),
    // Machines
    ("Only this one so far", "Пока только эта"),
    (
        "Two have written into this space",
        "Две машины писали в это пространство",
    ),
    ("Three are paired", "Сопряжены три"),
    ("{n} are paired", "Сопряжено: {n}"),
    (
        "A second machine continues the sessions started here. It is added with one string, shown once",
        "Вторая машина продолжает сессии, начатые здесь. Она добавляется одной строкой, которая показывается один раз",
    ),
    (
        "Removing a machine makes a new key for the space. Every other machine has to be paired again, and what the removed machine already holds cannot be taken back",
        "При удалении машины создаётся новый ключ пространства. Все остальные машины нужно сопрячь заново, а то, что уже есть у удалённой машины, вернуть нельзя",
    ),
    ("No other machine yet", "Других машин пока нет"),
    (
        "Add one to pick up on it what a session did here",
        "Добавьте машину, чтобы продолжить на ней то, что сессия сделала здесь",
    ),
    (
        "The store is connected, so pairing takes one string",
        "Хранилище подключено, поэтому для сопряжения нужна одна строка",
    ),
    (
        "It needs a connected store first",
        "Сначала нужно подключить хранилище",
    ),
    ("Add a machine", "Добавить машину"),
    ("Machines", "Машины"),
    ("Close", "Закрыть"),
    (
        "This string is the key to the whole space. Anyone who has it can read this memory. Move it through your password manager, not a chat",
        "Эта строка — ключ ко всему пространству. Любой, у кого она есть, может читать эту память. Передавайте её через менеджер паролей, а не через чат",
    ),
    ("Reveal", "Показать"),
    ("Reveal the string first", "Сначала покажите строку"),
    ("Copied", "Скопировано"),
    ("Copy", "Копировать"),
    ("Hidden again in {n} s", "Скроется снова через {n} с"),
    (
        "Hidden. It is shown for {n} seconds at a time",
        "Скрыта. Показывается на {n} секунд за раз",
    ),
    ("[ ON THE NEW MACHINE ]", "[ НА НОВОЙ МАШИНЕ ]"),
    ("Run", "Выполните"),
    (
        ", paste the string, and wait for the first sync",
        ", вставьте строку и дождитесь первой синхронизации",
    ),
    (
        "Pairing needs a connected store. This space has none yet, so there is no string to show",
        "Для сопряжения нужно подключённое хранилище. У этого пространства его пока нет, поэтому показывать нечего",
    ),
    ("This machine", "Эта машина"),
    ("Machine {id}", "Машина {id}"),
    (
        "{n} record written here|{n} records written here",
        "{n} запись записана здесь|{n} записи записаны здесь|{n} записей записано здесь",
    ),
    ("Nothing written there yet", "Там пока ничего не записано"),
    (
        "{n} record written there|{n} records written there",
        "{n} запись записана там|{n} записи записаны там|{n} записей записано там",
    ),
    ("Last record written {time}", "Последняя запись: {time}"),
    (
        "{n} pack received from it|{n} packs received from it",
        "{n} пакет получен от неё|{n} пакета получено от неё|{n} пакетов получено от неё",
    ),
    ("Rename", "Переименовать"),
    (
        "Every machine reports its own resources. They arrive with sync",
        "Каждая машина сообщает о своих ресурсах. Они приходят с синхронизацией",
    ),
    ("not built yet", "ещё не сделано"),
    (
        "Never synced, no store is connected",
        "Синхронизации не было, хранилище не подключено",
    ),
    ("Synced {when}", "Синхронизировано {when}"),
    ("Not synced yet", "Ещё не синхронизировано"),
    ("under 0.1 MB", "менее 0.1 MB"),
    (
        "Up for {n} day. It should close after 30 minutes unused|Up for {n} days. It should close after 30 minutes unused",
        "Работает {n} день. Должна закрыться через 30 минут без использования|Работает {n} дня. Должна закрыться через 30 минут без использования|Работает {n} дней. Должна закрыться через 30 минут без использования",
    ),
    (
        "Up for {n} hour. It should close after 30 minutes unused|Up for {n} hours. It should close after 30 minutes unused",
        "Работает {n} час. Должна закрыться через 30 минут без использования|Работает {n} часа. Должна закрыться через 30 минут без использования|Работает {n} часов. Должна закрыться через 30 минут без использования",
    ),
    (
        "Up for {n} minute. It should close after 30 minutes unused|Up for {n} minutes. It should close after 30 minutes unused",
        "Работает {n} минуту. Должна закрыться через 30 минут без использования|Работает {n} минуты. Должна закрыться через 30 минут без использования|Работает {n} минут. Должна закрыться через 30 минут без использования",
    ),
    (
        "Closes itself after 30 minutes unused",
        "Закрывается сама через 30 минут без использования",
    ),
    ("No agent session is open", "Нет открытых сессий агентов"),
    ("about {n} MB", "около {n} MB"),
    ("under 1 MB", "менее 1 MB"),
    ("{a} to {b} MB", "от {a} до {b} MB"),
    ("{n} open, {size} each", "открыто: {n}, по {size} каждая"),
    (
        "Not running. A few seconds at a time",
        "Не запущена. По несколько секунд за раз",
    ),
    ("Compressing a session right now", "Сейчас сжимает сессию"),
    ("This page", "Эта страница"),
    ("Agent sessions", "Сессии агентов"),
    ("Background work", "Фоновая работа"),
    ("Search index", "Поисковый индекс"),
    ("Log of records", "Журнал записей"),
    ("State", "Состояние"),
    ("Queue of events", "Очередь событий"),
    (
        "{in} tokens in, {out} out",
        "{in} токенов на входе, {out} на выходе",
    ),
    ("Memory now", "Память сейчас"),
    ("On disk", "На диске"),
    (
        "The program itself is {size}",
        "Сама программа занимает {size}",
    ),
    ("Records today", "Записей сегодня"),
    ("Model calls", "Вызовы моделей"),
    ("Models and cost →", "Модели и стоимость →"),
    (
        "The search index is far larger than the log it covers. Rebuilding it brings it back to about one and a half times the log",
        "Поисковый индекс намного больше журнала, который он покрывает. После перестройки он снова станет примерно в полтора раза больше журнала",
    ),
    ("Rebuilding…", "Перестройка…"),
    ("Rebuild the index", "Перестроить индекс"),
    (
        "Capture runs as a hook for about 10 ms per event, so it never shows in memory",
        "Захват работает как хук примерно по 10 мс на событие, поэтому в памяти его не видно",
    ),
    // Models: a model that is not signed in or whose key was refused
    (
        "Sign-in needed",
        "Нужен вход",
    ),
    (
        "Key rejected",
        "Ключ не подошёл",
    ),
    (
        "The Claude Code token Quipu uses was refused, so this model won’t answer. Make a new one in a terminal and paste it below",
        "Токен Claude Code, с которым работает Quipu, отклонён, поэтому модель не ответит. Создайте новый в терминале и вставьте его ниже",
    ),
    (
        "{agent} on this computer isn’t signed in, so this model won’t answer. Sign in from a terminal, then press Probe",
        "{agent} на этом компьютере не выполнил вход, поэтому модель не ответит. Войдите из терминала, затем нажмите «Проба»",
    ),
    (
        "{provider} rejected the key. Paste a new one and the model is checked again",
        "{provider} не принял ключ. Вставьте новый, и модель будет проверена заново",
    ),
    (
        "seen {time}",
        "замечено {time}",
    ),
    (
        "Replace key",
        "Заменить ключ",
    ),
    (
        "Opens the key field below. The old key is never shown",
        "Откроет поле ключа ниже. Старый ключ никогда не показывается",
    ),
    (
        "Until then, records are kept without a second look",
        "До тех пор записи сохраняются без второго взгляда",
    ),
    (
        "Refused, seen {time}. Models that use it don’t answer until you paste a new one",
        "Отклонён, замечено {time}. Модели, которые его используют, не ответят, пока вы не вставите новый",
    ),
    (
        "Rejected by {provider}, seen {time}. Models that use it don’t answer until you paste a new one",
        "{provider} отклонил ключ, замечено {time}. Модели, которые его используют, не ответят, пока вы не вставите новый",
    ),
    (
        "Paste the new key",
        "Вставьте новый ключ",
    ),
    (
        "the main model",
        "основная модель",
    ),
    (
        "Its Claude Code token was refused, so {which} won’t answer",
        "Её токен Claude Code отклонён, поэтому {which} не ответит",
    ),
    (
        "{agent} on this computer isn’t signed in, so {which} won’t answer",
        "{agent} на этом компьютере не выполнил вход, поэтому {which} не ответит",
    ),
    (
        "{provider} rejected the key, so {which} won’t answer",
        "{provider} не принял ключ, поэтому {which} не ответит",
    ),
    // Models: a spent limit and a failed call
    (
        "Weekly limit used up",
        "Недельный лимит исчерпан",
    ),
    (
        "Monthly limit used up",
        "Месячный лимит исчерпан",
    ),
    (
        "Daily limit used up",
        "Дневной лимит исчерпан",
    ),
    (
        "5-hour limit used up",
        "Пятичасовой лимит исчерпан",
    ),
    (
        "Usage limit used up",
        "Лимит исчерпан",
    ),
    (
        "Error {code}",
        "Ошибка {code}",
    ),
    (
        "Checked, still over the limit",
        "Проверено, лимит ещё исчерпан",
    ),
    (
        "Resets in",
        "Сброс через",
    ),
    (
        "{d} d {h} h",
        "{d} д {h} ч",
    ),
    (
        "{provider} takes requests again on {when}. Until then Quipu skips this model and goes to the next one",
        "{provider} снова начнёт принимать запросы: {when}. До этого Quipu пропускает эту модель и идёт к следующей",
    ),
    (
        "{provider} takes requests again on {when}. Until then Quipu skips this model",
        "{provider} снова начнёт принимать запросы: {when}. До этого Quipu пропускает эту модель",
    ),
    (
        "To use it sooner, let {provider} charge your balance, then press Probe",
        "Чтобы не ждать, разрешите {provider} списывать с баланса и нажмите «Проба»",
    ),
    (
        "{provider} did not say when its limit resets. Quipu tries this model again at {time}",
        "{provider} не говорит, когда сбросится лимит. Quipu снова попробует эту модель: {time}",
    ),
    (
        "{provider} answered with an error. Quipu tries this model again at {time}",
        "{provider} ответил ошибкой. Quipu снова попробует эту модель: {time}",
    ),
    (
        "No answer from {provider}. Quipu tries this model again at {time}",
        "{provider} не ответил. Quipu снова попробует эту модель: {time}",
    ),
    (
        "The check failed. This is what came back",
        "Проверка не прошла. Вот что пришло в ответ",
    ),
    (
        "Turn on Use balance",
        "Включить Use balance",
    ),
    (
        "Show the provider’s answer",
        "Показать ответ провайдера",
    ),
    (
        "Hide the provider’s answer",
        "Скрыть ответ провайдера",
    ),
];
