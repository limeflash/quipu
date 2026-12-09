//! Turkish. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "Genel bakış"),
    ("Records", "Kayıtlar"),
    ("Sessions", "Oturumlar"),
    ("Projects", "Projeler"),
    ("main", "ana"),
    ("backup {n}", "yedek {n}"),
    ("switched off by hand", "elle kapatıldı"),
    ("did not answer", "yanıt vermedi"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "Kaydedildi. Hizmet anahtarı kabul etti ama şu an yanıt veremedi: {why}",
    ),
    (
        "the service gave no answer (is its key saved?)",
        "hizmet yanıt vermedi (anahtarı kayıtlı mı?)",
    ),
    ("the second opinion is not set up", "ikinci görüş kurulu değil"),
    ("no model of this space has that name", "bu alanda bu ada sahip bir model yok"),
];
