//! What the person decides, in Russian: who writes the records and how
//! often, limits, a model on this computer, permissions, erasing, and what
//! waits (writing, slider, model_ops, permissions, erase, waiting).

pub const TABLE: &[(&str, &str)] = &[
    ("[ WRITING ]", "[ ЗАПИСЬ ]"),
    (
        "What is recorded, how often, and what agents are given",
        "Что записывается, как часто и что получают агенты",
    ),
    ("default", "по умолчанию"),
    ("Who writes the records", "Кто пишет записи"),
    (
        "Holds from the next turn. Records already written stay",
        "Действует со следующего хода. Уже сделанные записи остаются",
    ),
    ("A model", "Модель"),
    (
        "Turns each piece of work into decisions, lessons, fixes and a summary.",
        "Превращает каждый кусок работы в решения, выводы, исправления и итог.",
    ),
    (
        "Costs calls to the models on Models and cost.",
        "Стоит вызовов моделей из раздела «Модели и стоимость».",
    ),
    ("Conversations, with search words", "Разговоры со словами для поиска"),
    (
        "Keeps what was asked and answered, failed commands and changed files. A model only adds search words.",
        "Хранит вопросы и ответы, неудавшиеся команды и изменённые файлы. Модель только добавляет слова для поиска.",
    ),
    (
        "Costs one short call for each exchange.",
        "Стоит одного короткого вызова на каждый обмен репликами.",
    ),
    ("Conversations, and the agent's own notes", "Разговоры и заметки самого агента"),
    (
        "Keeps the same, calls no model. The working agent writes down what matters itself. An experiment.",
        "Хранит то же самое, модель не вызывает. Работающий агент сам записывает важное. Это эксперимент.",
    ),
    (
        "Costs a little of the agent's own work. At most twelve notes per session, with Claude Code only. Start a new session for it to take effect.",
        "Стоит немного работы самого агента. Не больше двенадцати заметок за сессию, только в Claude Code. Чтобы это заработало, начните новую сессию.",
    ),
    ("Conversations only", "Только разговоры"),
    (
        "Keeps what was asked and answered, failed commands and changed files. Calls no model.",
        "Хранит вопросы и ответы, неудавшиеся команды и изменённые файлы. Модель не вызывает.",
    ),
    ("Costs nothing.", "Ничего не стоит."),
    (
        "Not kept: decisions, lessons and rules are not drawn from your work by themselves. What is recorded this way is not gone through again if you switch back.",
        "Не сохраняется: решения, выводы и правила сами из вашей работы не извлекаются. Если вернуться назад, записанное так заново не разбирается.",
    ),
    ("How often records are written", "Как часто делаются записи"),
    (
        "Rarer rounds read more turns at once. Records appear later. The end of a session and a compacted conversation do not wait.",
        "Чем реже, тем больше ходов читается за раз, но записи появляются позже. Конец сессии и сжатие разговора не ждут.",
    ),
    ("Off: after every turn", "Выкл.: после каждого хода"),
    ("Every minute|Every {n} minutes", "Раз в {n} минуту|Раз в {n} минуты|Раз в {n} минут"),
    ("Every hour|Every {n} hours", "Раз в {n} час|Раз в {n} часа|Раз в {n} часов"),
    ("minutes", "минут"),
    ("characters", "символов"),
    ("calls", "вызовов"),
    ("Size of the memory block", "Размер блока памяти"),
    (
        "What an agent is given when a session starts. A larger block has room for more of your rules (up to 4,000 characters); every new session pays for it in tokens.",
        "То, что агент получает в начале сессии. В большой блок входит больше ваших правил (до 4000 символов), но каждая новая сессия платит за него токенами.",
    ),
    ("{n} characters, about {tokens} tokens", "{n} символов, около {tokens} токенов"),
    ("Commands of helper agents that worked", "Удавшиеся команды помощников"),
    (
        "Failed commands, prompts, reports and changed files are always kept. Claude Code only",
        "Неудавшиеся команды, запросы, отчёты и изменённые файлы хранятся всегда. Только Claude Code",
    ),
    ("Full", "Полностью"),
    ("The command and what it printed.", "Команда и её вывод."),
    ("Short", "Коротко"),
    (
        "One line with the command. What it printed is not kept.",
        "Одна строка с командой. Её вывод не хранится.",
    ),
    ("Off", "Выкл."),
    ("On", "Вкл."),
    ("Nothing of it is kept.", "Ничего не хранится."),
    ("Memory on moving into a project", "Память при переходе в другой проект"),
    ("Claude Code only", "Только Claude Code"),
    (
        "An agent has the memory of the project its session began in.",
        "У агента есть память того проекта, в котором началась сессия.",
    ),
    (
        "When a session moves into another project, the agent is given that project's memory once, up to 1,600 characters. Each time costs tokens.",
        "Когда сессия переходит в другой проект, агент один раз получает его память, до 1600 символов. Каждый раз тратятся токены.",
    ),
    ("Not saved. A number from {min} to {max}", "Не сохранено. Нужно число от {min} до {max}"),
    ("Ollama on this computer", "Ollama на этом компьютере"),
    (
        "Nothing leaves this machine. Models that Ollama runs in its cloud are not accepted.",
        "Ничего не покидает эту машину. Модели, которые Ollama запускает в своём облаке, не принимаются.",
    ),
    (
        "Ollama does not answer on this computer (127.0.0.1:11434). Start it, or type a model's name.",
        "Ollama на этом компьютере не отвечает (127.0.0.1:11434). Запустите её или введите название модели.",
    ),
    (
        "Ollama has no model on this computer yet. Get one with: ollama pull <model>",
        "В Ollama на этом компьютере ещё нет моделей. Скачать: ollama pull <model>",
    ),
    (
        "Longest time for one request, in seconds (up to 600)",
        "Самое долгое время на один запрос, в секундах (до 600)",
    ),
    (
        "What does not finish in time is tried again, then in smaller parts, and set aside after the third time in a row.",
        "То, что не успело, повторяется, потом делится на части, а после третьей неудачи подряд откладывается.",
    ),
    (
        "Full records from local models were found less exact than those of larger ones.",
        "Полные записи от локальных моделей оказались менее точными, чем от больших.",
    ),
    (
        "On this computer a local model is better used for search words only.",
        "На этом компьютере локальную модель лучше использовать только для слов поиска.",
    ),
    ("Settings, Who writes the records →", "Настройки, Кто пишет записи →"),
    (
        "Not used now: this space records without a model.",
        "Сейчас не используются: это пространство ведёт записи без модели.",
    ),
    ("None used", "Не используются"),
    ("This space records without a model", "Это пространство ведёт записи без модели"),
    ("Most calls an hour", "Не больше вызовов в час"),
    ("Most calls in 24 hours", "Не больше вызовов за 24 часа"),
    (
        "Empty for no limit. What is over it waits and is worked off later.",
        "Пусто — без лимита. Что сверх него, ждёт и обрабатывается позже.",
    ),
    ("No limit", "Без лимита"),
    ("{n} call an hour|{n} calls an hour", "{n} вызов в час|{n} вызова в час|{n} вызовов в час"),
    (
        "{n} call in 24 hours|{n} calls in 24 hours",
        "{n} вызов за 24 часа|{n} вызова за 24 часа|{n} вызовов за 24 часа",
    ),
    ("Limit saved", "Лимит сохранён"),
    (
        "Not saved. A limit is a number, or empty for no limit",
        "Не сохранено. Лимит — это число, а пусто значит без лимита",
    ),
    (
        "Not saved. The longest time is 1 to 600 seconds, or empty for 180",
        "Не сохранено. Самое долгое время — от 1 до 600 секунд, пусто значит 180",
    ),
    ("Resting until {time}", "Отдыхает до {time}"),
    ("24 hours", "24 часа"),
    ("Waiting", "Ожидание"),
    ("[ WAITING ]", "[ ОЖИДАЕТ ]"),
    (
        "{n} captured event waits for the limit of your models. It goes on at {time}, while an agent is open.|{n} captured events wait for the limit of your models. It goes on at {time}, while an agent is open.",
        "{n} событие ждёт из-за лимита ваших моделей. Работа продолжится в {time}, если открыт агент.|{n} события ждут из-за лимита ваших моделей. Работа продолжится в {time}, если открыт агент.|{n} событий ждут из-за лимита ваших моделей. Работа продолжится в {time}, если открыт агент.",
    ),
    (
        "{n} captured event waits for the next round at {time}.|{n} captured events wait for the next round at {time}.",
        "{n} событие ждёт следующего прохода в {time}.|{n} события ждут следующего прохода в {time}.|{n} событий ждут следующего прохода в {time}.",
    ),
    ("The oldest waits since {time}.", "Самое старое ждёт с {time}."),
    ("What was asked and answered is recorded already.", "Вопросы и ответы уже записаны."),
    (
        "{n} imported record is not in this space's language and waits for a translation. Search does not find it yet.|{n} imported records are not in this space's language and wait for a translation. Search does not find them yet.",
        "{n} перенесённая запись не на языке этого пространства и ждёт перевода. Поиск её пока не находит.|{n} перенесённые записи не на языке этого пространства и ждут перевода. Поиск их пока не находит.|{n} перенесённых записей не на языке этого пространства и ждут перевода. Поиск их пока не находит.",
    ),
    (
        "Ask your agent to translate the waiting imported records. It uses this command:",
        "Попросите агента перевести ожидающие перенесённые записи. Он использует эту команду:",
    ),
    ("Update", "Обновить"),
    ("Permissions", "Разрешения"),
    (
        "Something you said reads like a lasting permission. It counts only if you say yes.",
        "Что-то из сказанного вами похоже на постоянное разрешение. Оно действует, только если вы скажете «да».",
    ),
    (
        "Not in force. Should every agent be allowed this, in every project, from now on?",
        "Не действует. Разрешить это каждому агенту, в каждом проекте, с этого момента?",
    ),
    (
        "In force. It was recorded without asking you. Keep it?",
        "Действует. Оно записано без вопроса к вам. Оставить?",
    ),
    (
        "You said no. It will not be suggested again.",
        "Вы сказали «нет». Больше предлагаться не будет.",
    ),
    ("Yes, always", "Да, всегда"),
    ("Keep", "Оставить"),
    ("Take out", "Убрать"),
    ("Allow after all", "Всё же разрешить"),
    ("A yes replaces: {titles}", "«Да» заменит: {titles}"),
    ("Open the session", "Открыть сессию"),
    ("Refused ({n})", "Отклонено ({n})"),
    (
        "{n} saved suggestion cannot be read (folder state/permissions).|{n} saved suggestions cannot be read (folder state/permissions).",
        "{n} сохранённое предложение не читается (папка state/permissions).|{n} сохранённых предложения не читаются (папка state/permissions).|{n} сохранённых предложений не читаются (папка state/permissions).",
    ),
    ("Erase for good…", "Стереть навсегда…"),
    ("Erase for good", "Стереть навсегда"),
    ("Erase this record for good", "Стереть эту запись навсегда"),
    (
        "Delete takes the record out of every answer and can be undone; its text stays in the history. Erase removes the text itself.",
        "«Удалить» убирает запись из всех ответов, и это можно отменить: текст остаётся в истории. «Стереть» убирает сам текст.",
    ),
    (
        "Erased here, in the shared store and on your other machines after their next sync:",
        "Будет стёрто здесь, в общем хранилище и на других ваших машинах после их следующей синхронизации:",
    ),
    (
        "{n} stored event|{n} stored events",
        "{n} сохранённое событие|{n} сохранённых события|{n} сохранённых событий",
    ),
    ("{n} version|{n} versions", "{n} версия|{n} версии|{n} версий"),
    ("Other files:", "Другие файлы:"),
    ("These hold the same text and stay:", "В этих тот же текст, и они остаются:"),
    (
        "Of the same session. They may say the same in other words, and stay:",
        "Из той же сессии. Могут говорить то же другими словами и остаются:",
    ),
    (
        "A word or phrase that must go wherever it is, such as a leaked password (optional)",
        "Слово или фраза, которую надо убрать отовсюду, например утёкший пароль (необязательно)",
    ),
    ("Look again", "Посмотреть заново"),
    ("Working…", "Работаю…"),
    (
        "This cannot be undone. Type the record's title to erase it:",
        "Это нельзя отменить. Чтобы стереть запись, введите её заголовок:",
    ),
    ("Erased:", "Стёрто:"),
    (
        "Out of reach: Time Machine and other backups, old versions a disk or a store's provider keeps, the agents' own transcripts, what was already sent to a model, files you made yourself, and a machine that does not sync again. A password that was in it has to be changed all the same.",
        "Недоступно: Time Machine и другие резервные копии, старые версии у диска или поставщика хранилища, собственные журналы агентов, уже отправленное модели, файлы, которые вы сделали сами, и машина, которая больше не синхронизируется. Пароль, который там был, всё равно надо сменить.",
    ),
    ("Noted by the agent while it worked", "Записано агентом во время работы"),
    ("agent's note", "заметка агента"),
    ("Outdated", "Устарело"),
    (
        "Needs an update: {outdated}. Run: {repair}",
        "Нужно обновить: {outdated}. Выполните: {repair}",
    ),
    ("Needs an update: {outdated}.", "Нужно обновить: {outdated}."),
    (
        "Then press Update for Claude Code above: its instructions change.",
        "Затем нажмите «Обновить» у Claude Code выше: его инструкции меняются.",
    ),
    (
        "Not in force. Should this stand as a record of {project}, where every agent reads it?",
        "Не действует. Оставить это записью проекта {project}, где её читает каждый агент?",
    ),
    ("from an import", "из импорта"),
    ("noted by the agent while it worked", "записано агентом во время работы"),
    ("from your export, written by hand", "из вашего экспорта, написано вручную"),
    ("Recording without a model", "Запись без модели"),
    ("[ RECORDS IN 24 H ]", "[ ЗАПИСИ ЗА 24 ЧАСА ]"),
    (
        "model calls: {calls}, tokens in: {input}, out: {output}",
        "вызовов модели: {calls}, токенов на входе: {input}, на выходе: {output}",
    ),
    (
        "{n} old session waits behind live work.|{n} old sessions wait behind live work.",
        "{n} старая сессия ждёт, пока идёт текущая работа.|{n} старые сессии ждут, пока идёт текущая работа.|{n} старых сессий ждут, пока идёт текущая работа.",
    ),
    ("To stop:", "Чтобы остановить:"),
    (
        "Old transcripts of these sessions will not be imported again.",
        "Старые журналы этих сессий больше не будут импортированы.",
    ),
];
