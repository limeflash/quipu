//! Prototype of a page the host draws in the conversation (MCP Apps,
//! docs/DESIGN.md §10.1). Its records are made up: nothing here opens the
//! memory. The idea of a memory explorer is from
//! rahilp/second-brain-cloudflare; no code is taken from it.

use crate::json::{self, Value};

pub const TOOL_NAME: &str = "mem_explorer";
const EXTENSION: &str = "io.modelcontextprotocol/ui";
const MIME: &str = "text/html;profile=mcp-app";
const URI: &str = "ui://quipu/explorer";
const PAGE: &str = include_str!("data/explorer.html");

const TOOL: &str = r#"{"name":"mem_explorer","title":"Memory explorer (prototype)",
 "description":"Show the person a page with sample records to look through. Use it only when the person asks to see the memory explorer. Prototype: the records are made up.",
 "inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Show only records with this text"}}},
 "annotations":{"readOnlyHint":true},
 "_meta":{"ui":{"resourceUri":"ui://quipu/explorer","visibility":["model","app"]}}}"#;

/// (id, kind, project, day, title, text)
const SAMPLES: [[&str; 6]; 5] = [
    [
        "a1f0c2d4",
        "decision",
        "github.com/acme/billing-api",
        "2026-12-30",
        "Webhook handlers are idempotent by event id",
        "The payment provider retries for three days. Each event id is stored with a unique index, and a second delivery answers 200 without doing anything.",
    ],
    [
        "b27e9a10",
        "bugfix",
        "github.com/acme/storefront",
        "2026-12-29",
        "Cart lost its items after login",
        "The anonymous cart id was dropped when the session cookie was replaced. Login now merges the two carts line by line.",
    ],
    [
        "c3d85b77",
        "config",
        "gitlab.com/acme/infra",
        "2026-12-28",
        "Backups are restored into a scratch database every Sunday",
        "A backup that was never restored is a hope. The job restores the latest one and compares row counts.",
    ],
    [
        "d4410fe2",
        "learning",
        "github.com/acme/mobile-app",
        "2026-12-27",
        "Ask for notifications after the first order",
        "Asking on the first launch got 38 % yes, asking after the first order 71 %.",
    ],
    [
        "e5b6137c",
        "discovery",
        "github.com/acme/storefront",
        "2026-12-26",
        "Markup in a record stays text: <b>not bold</b> <img src=x onerror=alert(1)>",
        "If this line or the title is drawn as markup, the page is broken.",
    ],
];

/// Whether the client said in `initialize` that it draws such pages.
pub fn drawn_by(params: &Value) -> bool {
    params
        .get("capabilities")
        .and_then(|c| c.get("extensions")?.get(EXTENSION)?.get("mimeTypes"))
        .and_then(Value::as_array)
        .is_some_and(|types| types.iter().any(|t| t.as_str() == Some(MIME)))
}

fn obj<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Obj(members.map(|(k, v)| (k.to_string(), v)).into())
}

fn text(s: &str) -> Value {
    Value::Str(s.to_string())
}

pub fn tool() -> Value {
    json::parse(TOOL).expect("the explorer tool is valid JSON")
}

pub fn resources() -> Value {
    let page = obj([
        ("uri", text(URI)),
        ("name", text("quipu_explorer")),
        ("description", text("Read-only page over sample records")),
        ("mimeType", text(MIME)),
    ]);
    obj([("resources", Value::Arr(vec![page]))])
}

pub fn read(uri: &str) -> Option<Value> {
    let meta = r#"{"ui":{"csp":{},"prefersBorder":true}}"#;
    let page = obj([
        ("uri", text(URI)),
        ("mimeType", text(MIME)),
        ("text", text(PAGE)),
        ("_meta", json::parse(meta).expect("valid JSON")),
    ]);
    (uri == URI).then(|| obj([("contents", Value::Arr(vec![page]))]))
}

/// The answer to the tool: a short text for the model, the records for the
/// page.
pub fn answer(args: &Value) -> (String, Value) {
    let query = args.str_at("query").unwrap_or("").trim().to_lowercase();
    let records: Vec<Value> = SAMPLES
        .iter()
        .filter(|r| r.iter().any(|field| field.to_lowercase().contains(&query)))
        .map(|[id, kind, project, day, title, body]| {
            obj([
                ("id", text(id)),
                ("kind", text(kind)),
                ("project", text(project)),
                ("day", text(day)),
                ("title", text(title)),
                ("text", text(body)),
            ])
        })
        .collect();
    let said = format!(
        "The explorer has {} made-up record(s) for the person to look through.",
        records.len()
    );
    let data = obj([("space", text("sample")), ("records", Value::Arr(records))]);
    (said, data)
}
