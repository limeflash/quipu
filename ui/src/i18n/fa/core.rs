//! Persian. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "نمای کلی"),
    ("Records", "رکورد‌ها"),
    ("Sessions", "نشست‌ها"),
    ("Projects", "پروژه‌ها"),
    ("main", "اصلی"),
    ("backup {n}", "پشتیبان {n}"),
    ("switched off by hand", "به‌صورت دستی خاموش شد"),
    ("did not answer", "پاسخ نداد"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "ذخیره شد. سرویس کلید را پذیرفت اما اکنون نتوانست پاسخ دهد: {why}",
    ),
    (
        "the service gave no answer (is its key saved?)",
        "سرویس پاسخی نداد (آیا کلید آن ذخیره شده است؟)",
    ),
    ("the second opinion is not set up", "نظر دوم تنظیم نشده است"),
    ("no model of this space has that name", "در این فضا مدلی با این نام وجود ندارد"),
];
