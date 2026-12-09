//! Russian. `(English text, Russian text)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "Обзор"),
    ("Records", "Записи"),
    ("Sessions", "Сессии"),
    ("Projects", "Проекты"),
    ("main", "основная"),
    ("backup {n}", "запасная {n}"),
    ("switched off by hand", "отключена вручную"),
    ("did not answer", "не ответила"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "Сохранён. Сервис принял ключ, но сейчас не смог ответить: {why}",
    ),
    (
        "the service gave no answer (is its key saved?)",
        "сервис не ответил (сохранён ли его ключ?)",
    ),
    (
        "the second opinion is not set up",
        "второе мнение не настроено",
    ),
    (
        "no model of this space has that name",
        "в этом пространстве нет модели с таким именем",
    ),
];
