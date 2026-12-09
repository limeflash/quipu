//! Japanese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "概要"),
    ("Records", "記録"),
    ("Sessions", "セッション"),
    ("Projects", "プロジェクト"),
    ("main", "メイン"),
    ("backup {n}", "予備 {n}"),
    ("switched off by hand", "手動でオフにしました"),
    ("did not answer", "応答なし"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "保存しました。サービスはキーを受け取りましたが、現在応答できません：{why}",
    ),
    (
        "the service gave no answer (is its key saved?)",
        "サービスから応答がありません（キーは保存されていますか？）",
    ),
    (
        "the second opinion is not set up",
        "セカンドオピニオンは未設定です",
    ),
    (
        "no model of this space has that name",
        "このスペースにその名前のモデルはありません",
    ),
];
