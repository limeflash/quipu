//! Simplified Chinese. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "概览"),
    ("Records", "记录"),
    ("Sessions", "会话"),
    ("Projects", "项目"),
    ("main", "主用"),
    ("backup {n}", "备用 {n}"),
    ("switched off by hand", "已手动关闭"),
    ("did not answer", "未响应"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "已保存。服务已接收密钥，但此刻无法响应：{why}",
    ),
    (
        "the service gave no answer (is its key saved?)",
        "服务没有响应（是否已保存它的密钥？）",
    ),
    (
        "the second opinion is not set up",
        "尚未设置复核",
    ),
    (
        "no model of this space has that name",
        "此空间中没有该名称的模型",
    ),
];
