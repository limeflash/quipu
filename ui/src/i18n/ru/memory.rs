//! Russian for the memory screens: records, a record, sessions, a session,
//! about you, projects, a project card. `(English text, Russian text)`; a
//! text that is not here shows in English. Keep the `{name}` parts of a text
//! as they are.

pub const TABLE: &[(&str, &str)] = &[
    // Shared by several of these screens.
    ("All", "Все"),
    ("Close", "Закрыть"),
    ("Project", "Проект"),
    ("Show more", "Показать ещё"),
    ("Not available yet", "Пока недоступно"),
    (
        "A second opinion doubted this is worth keeping. It is still found, but ranked lower",
        "Второе мнение усомнилось, что это стоит хранить. Запись по-прежнему находится, но стоит ниже",
    ),
    ("About you", "О вас"),
    // Records
    ("{shown} shown of {total}", "показано {shown} из {total}"),
    ("{n} found", "найдено: {n}"),
    ("Filter by kind", "Фильтр по виду"),
    ("Every project", "Все проекты"),
    ("Show out of date", "Показать устаревшие"),
    (
        "0 match every word. {n} match only some and rank lower",
        "Ни одна запись не содержит все слова. Совпадает только часть слов у {n}, они ниже в списке",
    ),
    ("doubted", "под сомнением"),
    ("by hand", "вручную"),
    (
        "Nothing matches. Try fewer words",
        "Ничего не найдено. Попробуйте меньше слов",
    ),
    (
        "No records yet. They appear after the first session is captured and compressed",
        "Записей пока нет. Они появятся, когда первая сессия будет захвачена и сжата",
    ),
    (
        "No records match these filters",
        "Нет записей по этим фильтрам",
    ),
    ("Search every project", "Искать во всех проектах"),
    ("Clear the search", "Очистить поиск"),
    // Record
    ("Goal", "Цель"),
    ("Discoveries", "Находки"),
    ("Accomplished", "Сделано"),
    ("Next steps", "Следующие шаги"),
    ("Files", "Файлы"),
    ("Why", "Почему"),
    ("Where", "Где"),
    ("Learned", "Вывод"),
    ("Replaced by #{id}", "Заменена записью #{id}"),
    (
        "Same fact recorded again, {n} time|Same fact recorded again, {n} times",
        "Тот же факт записан снова: {n} раз|Тот же факт записан снова: {n} раза|Тот же факт записан снова: {n} раз",
    ),
    (
        "Written by hand with quipu add",
        "Записано вручную командой quipu add",
    ),
    ("Captured from session {id}", "Захвачена из сессии {id}"),
    ("Replaced #{id}", "Заменила #{id}"),
    ("[ HISTORY ]", "[ ИСТОРИЯ ]"),
    ("[ IN MEMORY ]", "[ В ПАМЯТИ ]"),
    ("One of {n} in {project}", "Одна из {n} в проекте {project}"),
    ("See on the map →", "Показать на карте →"),
    (
        "Left out of the session-start block because it was replaced",
        "Не попадает в блок начала сессии: запись заменена",
    ),
    (
        "Left out of the session-start block because it is doubted",
        "Не попадает в блок начала сессии: запись под сомнением",
    ),
    (
        "Listed first in the session-start block of every project, as a title",
        "Стоит первой в блоке начала сессии каждого проекта, как заголовок",
    ),
    (
        "No session-start block lists it: it belongs to no repository",
        "Ни один блок начала сессии её не включает: запись не относится ни к одному репозиторию",
    ),
    (
        "Can be listed in the session-start block of {project}, as a title, while it is among the newest",
        "Может попасть в блок начала сессии проекта {project}, как заголовок, пока она среди новейших",
    ),
    ("Record", "Запись"),
    ("Previous record", "Предыдущая запись"),
    ("Next record", "Следующая запись"),
    ("{at} of {of}", "{at} из {of}"),
    ("Out of date. Replaced by", "Устарела. Заменена записью"),
    (
        "[ MEMORY TEXT, SHOWN AS WRITTEN ]",
        "[ ТЕКСТ ПАМЯТИ, КАК ЗАПИСАН ]",
    ),
    ("words", "слова"),
    ("seen ×{n}", "встречалась ×{n}"),
    (
        "rests on {n} event|rests on {n} events",
        "опирается на {n} событие|опирается на {n} события|опирается на {n} событий",
    ),
    ("replaces #{id}", "заменяет #{id}"),
    ("Edit", "Изменить"),
    ("Mark replaced", "Отметить заменённой"),
    ("Copy id", "Копировать id"),
    ("Delete", "Удалить"),
    ("Deleted: gone from search and, after the next sync, from your other machines", "Удалено: запись пропала из поиска, а после следующей синхронизации и с других машин"),
    ("Undo", "Вернуть"),
    // Sessions
    ("Today", "Сегодня"),
    ("Sun", "Вс"),
    ("Mon", "Пн"),
    ("Tue", "Вт"),
    ("Wed", "Ср"),
    ("Thu", "Чт"),
    ("Fri", "Пт"),
    ("Sat", "Сб"),
    ("running", "идёт"),
    ("waiting", "ожидает"),
    ("turn not ended", "ход не завершён"),
    (
        "The last turn has not ended. What still waits is recorded as it is, a day after its last event.",
        "Последний ход не закончен. То, что ещё ждёт, будет записано как есть через сутки после последнего события.",
    ),
    ("done", "готова"),
    ("parked", "отложена"),
    (
        "Last 7 days. One square is one hour",
        "Последние 7 дней. Один квадрат — один час",
    ),
    ("this machine", "эта машина"),
    ("another machine", "другая машина"),
    ("{n} h", "{n} ч"),
    (
        "{name}, {count} hours of sessions",
        "{name}, часов с сессиями: {count}",
    ),
    ("night", "ночь"),
    ("morning", "утро"),
    ("day", "день"),
    ("evening", "вечер"),
    ("[ NEWEST FIRST ]", "[ СНАЧАЛА НОВЫЕ ]"),
    ("Machine", "Машина"),
    ("State", "Состояние"),
    (
        "No sessions yet. Install the hooks into an agent and start one",
        "Сессий пока нет. Установите хуки в агента и запустите сессию",
    ),
    (
        "No sessions match these filters",
        "Нет сессий по этим фильтрам",
    ),
    ("Show all days", "Показать все дни"),
    ("{n} rec", "{n} зап."),
    // Session
    ("Session", "Сессия"),
    (
        "Still running. It is summarised after the turn ends and the batch is compressed.",
        "Ещё идёт. Итог подводится после окончания хода, когда пачка будет сжата.",
    ),
    (
        "Captured. It is waiting for a model to turn it into records.",
        "Захвачена. Ждёт, пока модель превратит её в записи.",
    ),
    (
        "Failed three times and was set aside.",
        "Три неудачи подряд, сессия отложена.",
    ),
    (
        "The event timeline stays on this machine for 14 days. Viewing it is not built yet.",
        "Лента событий хранится на этой машине 14 дней. Просмотр пока не сделан.",
    ),
    ("[ RECORDS FROM THIS SESSION ]", "[ ЗАПИСИ ЭТОЙ СЕССИИ ]"),
    // About you
    (
        "Agents get these in every project. Rules come first",
        "Агенты получают их в каждом проекте. Сначала правила",
    ),
    (
        "Nothing yet. Rules and facts about you are collected from what you tell agents",
        "Пока ничего. Правила и факты о вас собираются из того, что вы говорите агентам",
    ),
    ("[ RULES ]", "[ ПРАВИЛА ]"),
    ("[ FACTS ]", "[ ФАКТЫ ]"),
    // Projects
    (
        "{n} with records. They sync to this space's other machines",
        "С записями: {n}. Они синхронизируются с другими машинами этого пространства",
    ),
    (
        "{n} with records. None leave this machine, because no store is connected",
        "С записями: {n}. Ни один не покидает эту машину: хранилище не подключено",
    ),
    ("Last written", "Последняя запись"),
    ("Machines", "Машины"),
    ("Sharing", "Общий доступ"),
    ("No projects yet", "Проектов пока нет"),
    // Project card
    ("sessions outside any repository", "сессии вне репозиториев"),
    ("[ CARD ]", "[ КАРТОЧКА ]"),
    (
        "The card is built from the events of the last 14 days. It is not built yet",
        "Карточка строится из событий за последние 14 дней. Пока не сделана",
    ),
    ("{n} of {max} characters", "{n} из {max} символов"),
    (
        "Nothing: this project has no records and nothing is known about you yet",
        "Ничего: в проекте нет записей, и о вас пока ничего не известно",
    ),
    (
        "[ WHAT AN AGENT GETS AT SESSION START ]",
        "[ ЧТО АГЕНТ ПОЛУЧАЕТ В НАЧАЛЕ СЕССИИ ]",
    ),
    ("Open records", "Открыть записи"),
    ("Keep on this machine only", "Хранить только на этой машине"),
    ("Merge with another key", "Объединить с другим ключом"),
    // Projects: search, order, pins and the archive
    (
        "{n} with records · {active} active, {archived} in the archive. They sync to this space's other machines",
        "С записями: {n} · активных {active}, в архиве {archived}. Они синхронизируются с другими машинами этого пространства",
    ),
    (
        "{n} with records · {active} active, {archived} in the archive. None leave this machine, because no store is connected",
        "С записями: {n} · активных {active}, в архиве {archived}. Ничего не покидает эту машину, потому что хранилище не подключено",
    ),
    (
        "Clear",
        "Очистить",
    ),
    (
        "Name",
        "Имя",
    ),
    (
        "pinned",
        "закреплён",
    ),
    (
        "Unpin",
        "Открепить",
    ),
    (
        "Pin to the map",
        "Закрепить на карте",
    ),
    (
        "Archive · {n} · nothing new for over 30 days",
        "Архив · {n} · ничего нового больше 30 дней",
    ),
    (
        "Archive · {n} found · nothing new for over 30 days",
        "Архив · найдено {n} · ничего нового больше 30 дней",
    ),
    (
        "No project has that in its name",
        "Нет проекта с таким названием",
    ),
    (
        "Nothing new since {date}. On the map it sits in the archive block",
        "Ничего нового с {date}. На карте он в блоке архива",
    ),
    (
        ", but it is pinned, so it keeps its colour",
        ", но он закреплён и сохраняет свой цвет",
    ),
    (
        "Pinned. It keeps its colour on the map whatever the order",
        "Закреплён. Он сохраняет свой цвет на карте при любом порядке",
    ),
    // Overview: agents using the memory
    ("Agents used the memory", "Агенты пользовались памятью"),
    ("[ USED BY AGENTS · LAST 7 DAYS ]", "[ ИСПОЛЬЗУЕТСЯ АГЕНТАМИ · 7 ДНЕЙ ]"),
    ("found, not opened", "найдено, не открыто"),
    ("{day} · {found} found, {opened} opened", "{day} · найдено {found}, открыто {opened}"),
    ("No agent has searched the memory this week", "За неделю ни один агент не искал в памяти"),
    (
        "Agents were reminded {n} time. A search shows here once it finds something|Agents were reminded {n} times. A search shows here once it finds something",
        "Агентам напомнили {n} раз. Поиск появится здесь, когда что-то найдёт|Агентам напомнили {n} раза. Поиск появится здесь, когда что-то найдёт|Агентам напомнили {n} раз. Поиск появится здесь, когда что-то найдёт",
    ),
    ("Searches are counted once agents start asking the memory", "Поиски начнут считаться, когда агенты станут обращаться к памяти"),
    // A record: move to project
    ("Move to project…", "Перенести в проект…"),
    ("Move to project", "Перенести в проект"),
    ("Moving…", "Переношу…"),
    ("Find a project", "Найти проект"),
    ("current", "текущий"),
    ("No project has that in its name", "Ни в одном названии проекта этого нет"),
    ("Moves at once. You can undo it right after", "Переносится сразу. Сразу после этого можно отменить"),
    ("Moved to {project}", "Перенесено в {project}"),
    ("Moved back to {project}", "Возвращено в {project}"),
    ("Not moved. {why}", "Не перенесено. {why}"),
    // A record: branch and holds-until
    ("Learnt on this branch. It may not hold on the default branch", "Выучено на этой ветке. На основной ветке может быть неверно"),
    ("True for a while. After this date it is kept but no longer given to agents", "Верно на время. После этой даты хранится, но агентам больше не выдаётся"),
    ("Kept for history. Agents are no longer given it at session start", "Хранится для истории. В начале сессии агентам больше не выдаётся"),
    ("Holds until {day}", "Действует до {day}"),
    ("Ended {day}", "Истекло {day}"),
    (" · holds until {day}", " · действует до {day}"),
    (" · ended {day}", " · истекло {day}"),
    (
        "Left out of the session-start block because it ended on {day}. It stays here for history",
        "Не попадает в блок начала сессии: истекло {day}. Остаётся здесь для истории",
    ),
    // A record: temporary
    ("Temporary, until: {event}", "Временно, пока не наступит: {event}"),
    ("temporary", "временная"),
    (
        "A temporary stand-in. Agents are given it with a note to check first whether this has happened. Last confirmed {day}",
        "Временная замена. Агентам выдаётся с просьбой сначала проверить, не наступило ли это событие. Последний раз подтверждена {day}",
    ),
    (
        "It was a temporary stand-in. Kept for history. Last confirmed {day}",
        "Была временной заменой. Хранится для истории. Последний раз подтверждена {day}",
    ),
    (
        "Left out of the session-start block because it was deleted",
        "Не попадает в блок начала сессии: запись удалена",
    ),
    (
        "Can be listed in the session-start block of {project}, as a title with its event, while it is among the newest. If long unconfirmed, it goes after the others",
        "Может попасть в блок начала сессии {project} заголовком вместе с событием, пока входит в число самых новых. Если давно не подтверждалась, идёт после остальных",
    ),
    // Overview: agents using the memory, a column of bricks for each day
    (
        "search that found something led to the agent opening a record|searches that found something led to the agent opening a record",
        "поиска с результатом: агент открыл запись|поисков с результатом: агент открыл запись|поисков с результатом: агент открыл запись",
    ),
    (
        "search today led to the agent opening a record|searches today led to the agent opening a record",
        "поиска за сегодня: агент открыл запись|поисков за сегодня: агент открыл запись|поисков за сегодня: агент открыл запись",
    ),
    (
        "search on {day} led to the agent opening a record|searches on {day} led to the agent opening a record",
        "поиска за {day}: агент открыл запись|поисков за {day}: агент открыл запись|поисков за {day}: агент открыл запись",
    ),
    (
        "opened by the agent",
        "агент открыл",
    ),
    (
        "One brick is {n} searches",
        "Один кирпичик — {n} поисков",
    ),
    (
        "Agents were reminded to search {n} time|Agents were reminded to search {n} times",
        "Агентам напомнили поискать {n} раз|Агентам напомнили поискать {n} раза|Агентам напомнили поискать {n} раз",
    ),
];
