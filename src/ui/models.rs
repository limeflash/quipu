//! The chain of models from the page: what it is, trying a model, switching
//! one off, and changing the list.
//!
//! The page may only put in what it can name: a kind (`ollama`,
//! `ollama-local`, `opencode`, `claude`, `codex`), a model, one plain option, an
//! hourly limit and, for a local model, the seconds a request may take. A line with
//! anything else in it, but for the `api=responses` the program itself adds
//! to an OpenCode model that speaks that format (`url=`, `program=`, `config_dir=`, the `command`
//! kind: all of which send text or start a program elsewhere) can be kept,
//! moved or removed as it is, never written from the page.

use super::store::bad;
use super::*;
use crate::chain;

/// The option of a chain line for a model that speaks the responses format.
const RESPONSES: &str = "api=responses";

const KINDS: [&str; 5] = ["ollama", chain::local::KIND, "opencode", "claude", "codex"];

fn model_name(text: &str) -> bool {
    // A leading `-` would reach the model's program as an option of its own.
    (1..=80).contains(&text.len())
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
}

fn plain_option(text: &str) -> bool {
    text.len() <= 8 && text.bytes().all(|b| b.is_ascii_lowercase())
}

/// Kind and model of a config line, as the chain names it.
fn name_of(line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    Some(format!("{}:{}", words.next()?, words.next()?))
}

/// Models a person can pick for each kind when the program cannot ask.
const CLAUDE_MODELS: [&str; 4] = [
    "claude-fable-5-2",
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-haiku-5-5",
];
const CODEX_MODELS: [&str; 3] = ["gpt-6.1-terra", "gpt-6-luna", "gpt-6.1-sol"];
const OLLAMA_FALLBACK: [&str; 2] = ["deepseek-v4.1-flash", "glm-5.3-flash"];

const OPENCODE_FALLBACK: [&str; 3] = ["deepseek-v4.1-flash", "glm-5.3-flash", "kimi-k3"];

/// A provider's public list of models, or `None`.
fn listed(url: &str) -> Option<Value> {
    let mut curl = std::process::Command::new("curl");
    curl.args(["-q", "-sS", "--proto", "=https", "--max-time", "8", url]);
    let (code, out, _) = chain::run(curl, b"", std::time::Duration::from_secs(12)).ok()?;
    if code != Some(0) {
        return None;
    }
    json::parse(&out).ok()
}

/// The names Ollama Cloud lists (its list is public), or `None`.
fn ollama_models() -> Option<Vec<String>> {
    let list: Vec<String> = listed("https://ollama.com/api/tags")?
        .get("models")?
        .as_array()?
        .iter()
        .filter_map(|m| m.str_at("name").map(str::to_string))
        .filter(|n| model_name(n))
        .collect();
    (!list.is_empty()).then_some(list)
}

/// The models of OpenCode Go the chain can call, or `None`: each with
/// whether it speaks the responses format.
fn opencode_models() -> Option<Vec<(String, bool)>> {
    let list = opencode_callable(&listed("https://opencode.ai/inference/go/v1/models")?);
    (!list.is_empty()).then_some(list)
}

/// Whether a model speaks the responses format: by the provider's list, else,
/// for one that is not in it or when it could not be read, by the line the
/// config had for it.
fn speaks_responses(model: &str, listed: &[(String, bool)], old: &[String]) -> bool {
    if let Some((_, responses)) = listed.iter().find(|(name, _)| name == model) {
        return *responses;
    }
    old.iter().any(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.starts_with(&["opencode", model]) && words.contains(&RESPONSES)
    })
}

/// Of a list of OpenCode Go, the models the chain can speak to: those with
/// the chat-completions format, or else the responses one (`true`). A model
/// whose provider trains on what it is sent is left out: a session's text
/// is not ours to give away. Its name can still be typed.
fn opencode_callable(list: &Value) -> Vec<(String, bool)> {
    list.get("data")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter(|m| m.get("go").and_then(|g| g.get("training")) != Some(&Value::Bool(true)))
        .filter_map(|m| {
            let api = m.get("api")?;
            let responses = api.get("chat-completions").is_none();
            (!responses || api.get("responses").is_some())
                .then(|| m.str_at("id").map(|id| (id.to_string(), responses)))?
        })
        .filter(|(n, _)| model_name(n))
        .collect()
}

impl Server {
    /// `GET /api/models/available`: models to pick from for each kind, and
    /// the efforts each kind knows. Ollama's and OpenCode's lists are asked
    /// of them (`live`); the others are fixed lists, a person can still type
    /// any name.
    pub(super) fn models_available(&self) -> Answer {
        let live = ollama_models();
        let opencode = opencode_models();
        let here = chain::local::models();
        let strs = |items: &[&str]| Value::Arr(items.iter().map(|m| s(m)).collect());
        let ollama: Vec<Value> = live.as_ref().map_or_else(
            || OLLAMA_FALLBACK.iter().map(|m| s(m)).collect(),
            |l| l.iter().map(|m| s(m)).collect(),
        );
        Ok(obj(vec![
            (
                "ollama",
                obj(vec![
                    ("models", Value::Arr(ollama)),
                    ("live", Value::Bool(live.is_some())),
                ]),
            ),
            (
                chain::local::KIND,
                obj(vec![
                    (
                        "models",
                        strs(
                            &here
                                .iter()
                                .flatten()
                                .map(String::as_str)
                                .collect::<Vec<_>>(),
                        ),
                    ),
                    ("live", Value::Bool(here.is_some())),
                    ("note", s(chain::local::LESS_EXACT)),
                ]),
            ),
            (
                "opencode",
                obj(vec![
                    (
                        "models",
                        opencode.as_ref().map_or_else(
                            || strs(&OPENCODE_FALLBACK),
                            |l| Value::Arr(l.iter().map(|(m, _)| s(m)).collect()),
                        ),
                    ),
                    ("live", Value::Bool(opencode.is_some())),
                ]),
            ),
            ("claude", obj(vec![("models", strs(&CLAUDE_MODELS))])),
            ("codex", obj(vec![("models", strs(&CODEX_MODELS))])),
            (
                "efforts",
                obj(vec![
                    ("ollama", strs(&["think"])),
                    (chain::local::KIND, strs(&["think"])),
                    ("opencode", strs(&["none", "low", "high"])),
                    ("claude", strs(&["low", "medium", "high", "xhigh", "max"])),
                    ("codex", strs(&["low", "medium", "high"])),
                ]),
            ),
        ]))
    }

    /// `GET /api/models/chain`: the config's model lines, in order.
    pub(super) fn models_chain(&self) -> Answer {
        let lines = space::read_config(&self.dir)?.backends;
        let items = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let words: Vec<&str> = line.split_whitespace().collect();
                let kind = words.first().copied().unwrap_or("");
                let custom = words.iter().skip(2).any(|w| {
                    w.contains('=')
                        && !crate::pace::is_limit(w)
                        && *w != RESPONSES
                        && !(kind == chain::local::KIND && w.starts_with("timeout="))
                });
                obj(vec![
                    ("index", n(i)),
                    ("text", s(line)),
                    ("kind", s(kind)),
                    ("model", s(words.get(1).copied().unwrap_or(""))),
                    ("name", s(&name_of(line).unwrap_or_default())),
                    ("custom", Value::Bool(custom || !KINDS.contains(&kind))),
                ])
            })
            .collect();
        Ok(obj(vec![
            ("token", s(&self.token)),
            ("lines", Value::Arr(items)),
        ]))
    }

    /// `POST /api/models/probe`: one real request to a model of the chain
    /// (`model`, as `kind:name`) or to every one.
    pub(super) fn models_probe(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let config = space::read_config(&self.dir)?;
        let lines = config.backends;
        let wanted = body.str_at("model").map(str::to_string);
        // The second opinion is tried with one real question about a sample record.
        if wanted.as_deref() == Some("second-opinion") {
            let started = std::time::Instant::now();
            let sample = crate::record::Version {
                kind: "config".into(),
                title: "The staging server listens on port 8443".into(),
                what: "It was moved there when the proxy changed, and the deploy script now reads the port from the environment.".into(),
                ..crate::record::Version::default()
            };
            let result = match crate::worth::from_config(&config.second_opinion, &self.dir) {
                Err(why) => obj(vec![
                    ("model", s("second-opinion")),
                    ("ok", Value::Bool(false)),
                    ("said", s(&why)),
                ]),
                Ok(None) => obj(vec![
                    ("model", s("second-opinion")),
                    ("ok", Value::Bool(false)),
                    ("said", s("the second opinion is not set up")),
                ]),
                Ok(Some(judge)) => match judge.try_doubts(&sample) {
                    Ok((_, opinion)) => obj(vec![
                        ("model", s("second-opinion")),
                        ("ok", Value::Bool(true)),
                        ("ms", n(started.elapsed().as_millis() as usize)),
                        ("input", n(opinion.input_tokens as usize)),
                        ("output", n(0)),
                    ]),
                    Err(why) => obj(vec![
                        ("model", s("second-opinion")),
                        ("ok", Value::Bool(false)),
                        ("said", s(&why)),
                    ]),
                },
            };
            return Ok(obj(vec![("results", Value::Arr(vec![result]))]));
        }
        if let Some(name) = &wanted
            && !lines.iter().any(|l| name_of(l).as_deref() == Some(name))
        {
            return Err(bad("no model of this space has that name"));
        }
        let (chain, _) = chain::from_config(&lines, &self.dir);
        let cuts: Vec<String> = ["OLLAMA_API_KEY", "OPENCODE_API_KEY"]
            .iter()
            .filter_map(|name| chain::secret(&self.dir, name))
            .collect();
        let results = chain
            .probe(&|reply| crate::prompt::parse(reply, false, 0).map(|_| ()))
            .into_iter()
            .filter(|(name, _)| wanted.as_ref().is_none_or(|w| w == name))
            .map(|(name, result)| match result {
                Ok(call) => obj(vec![
                    ("model", s(&name)),
                    ("ok", Value::Bool(true)),
                    ("ms", n(call.ms as usize)),
                    ("input", n(call.input_tokens as usize)),
                    ("output", n(call.output_tokens as usize)),
                ]),
                Err(why) => obj(vec![
                    ("model", s(&name)),
                    ("ok", Value::Bool(false)),
                    (
                        "said",
                        s(&cuts.iter().fold(why, |why, cut| why.replace(cut, "[key]"))),
                    ),
                ]),
            })
            .collect();
        Ok(obj(vec![("results", Value::Arr(results))]))
    }

    /// `POST /api/models/switch`: `model` and `on`.
    pub(super) fn models_switch(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let lines = space::read_config(&self.dir)?.backends;
        let name = body.str_at("model").unwrap_or("");
        if !lines.iter().any(|l| name_of(l).as_deref() == Some(name)) {
            return Err(bad("no model of this space has that name"));
        }
        let on = body.get("on") == Some(&Value::Bool(true));
        let (chain, _) = chain::from_config_with(&lines, &self.dir, &|_| Some("-".into()));
        chain.switch(name, on);
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/models/chain`: `items`, the whole new list in order. An
    /// item is `{"keep": n}` (the n-th line as it is now) or a new model:
    /// `{"kind", "model", "effort", "hourly", "daily"}`, and `timeout` for a
    /// local one.
    pub(super) fn models_set_chain(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let old = space::read_config(&self.dir)?.backends;
        let items = body
            .get("items")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("the new list is missing"))?;
        if items.len() > 12 {
            return Err(bad("at most twelve models"));
        }
        let mut lines: Vec<String> = Vec::new();
        let mut opencode: Option<Vec<(String, bool)>> = None;
        for item in items {
            if let Some(at) = item.num_at("keep") {
                let line = old
                    .get(at as usize)
                    .ok_or_else(|| bad("a kept line is not in the config"))?;
                lines.push(line.clone());
                continue;
            }
            let kind = item.str_at("kind").unwrap_or("");
            let model = item.str_at("model").unwrap_or("").trim();
            let effort = item.str_at("effort").unwrap_or("").trim();
            let hourly = item.num_at("hourly").unwrap_or(0);
            let daily = item.num_at("daily").unwrap_or(0);
            if !KINDS.contains(&kind) {
                return Err(bad(
                    "a model is ollama, ollama-local, opencode, claude or codex",
                ));
            }
            if !model_name(model) {
                return Err(bad(
                    "a model name is letters, digits and . _ - : / , up to 80 characters",
                ));
            }
            if !effort.is_empty() && !plain_option(effort) {
                return Err(bad("the effort is one lower-case word, like low or think"));
            }
            if hourly > 10_000 {
                return Err(bad("an hourly limit up to 10 000"));
            }
            if daily > 100_000 {
                return Err(bad("a daily limit up to 100 000"));
            }
            let mut line = format!("{kind} {model}");
            if !effort.is_empty() {
                line.push_str(&format!(" {effort}"));
            }
            if hourly > 0 {
                line.push_str(&format!(" hourly={hourly}"));
            }
            if daily > 0 {
                line.push_str(&format!(" daily={daily}"));
            }
            if kind == chain::local::KIND
                && let Some(seconds) = item.num_at("timeout")
            {
                line.push_str(&format!(" timeout={seconds}"));
            }
            // Which format the model speaks is the provider's to say.
            if kind == "opencode"
                && speaks_responses(
                    model,
                    opencode.get_or_insert_with(|| opencode_models().unwrap_or_default()),
                    &old,
                )
            {
                line.push_str(&format!(" {RESPONSES}"));
            }
            lines.push(line);
        }
        // What the chain itself cannot use is refused here, not at the next drain.
        let (_, problems) = chain::from_config_with(&lines, &self.dir, &|_| Some("-".into()));
        if let Some(problem) = problems.first() {
            return Err(bad(problem.clone()));
        }
        space::set_backends(&self.dir, &lines)?;
        Ok(obj(vec![
            ("ok", Value::Bool(true)),
            ("count", n(lines.len())),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "fedcba9876543210fedcba9876543210";

    fn server(name: &str, lines: &str) -> Server {
        let dir = space::init_in(&crate::newfile::scratch(name), "personal").unwrap();
        let mut config = fs::read_to_string(dir.join(space::CONFIG_FILE)).unwrap();
        config.push_str(lines);
        fs::write(dir.join(space::CONFIG_FILE), config).unwrap();
        Server {
            phone: crate::ui::telegram::stand_in(),
            space: "personal".into(),
            dir,
            key: KEY.into(),
            port: 4780,
            assets: None,
            token: TOKEN.into(),
            changing: std::sync::Mutex::new(()),
            agents: crate::agents::Roots {
                home: crate::newfile::scratch("agents-home"),
                use_cli: false,
                claude_dir: None,
            },
        }
    }

    fn ask(server: &Server, method: &str, path: &str, body: &str) -> (u16, Value) {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut request = parse_head(&head).unwrap();
        request.body = body.into();
        let response = server.answer(&request);
        let text = String::from_utf8(response.body).unwrap();
        (response.status, json::parse(&text).unwrap_or(Value::Null))
    }

    fn post(server: &Server, path: &str, fields: &str) -> (u16, Value) {
        ask(
            server,
            "POST",
            path,
            &format!("{{\"token\":\"{TOKEN}\"{fields}}}"),
        )
    }

    fn lines(server: &Server) -> Vec<String> {
        space::read_config(&server.dir).unwrap().backends
    }

    #[test]
    fn the_format_of_a_model_stays_when_the_provider_does_not_tell() {
        let old = ["opencode gpt-x hourly=5 api=responses", "opencode qwen"].map(String::from);
        for (model, listed, want) in [
            ("gpt-x", vec![], true),
            ("qwen", vec![], false),
            ("gpt-x", vec![("qwen".to_string(), false)], true),
            ("gpt-x", vec![("gpt-x".to_string(), false)], false),
            ("qwen", vec![("qwen".to_string(), true)], true),
        ] {
            assert_eq!(speaks_responses(model, &listed, &old), want, "{model}");
        }
    }

    #[test]
    fn the_chain_is_listed_reordered_extended_and_never_given_a_line_the_page_may_not_write() {
        let server = server(
            "ui-models",
            "second_opinion = none\nbackend = ollama deepseek-v4.1-flash\nbackend = command /bin/echo hi\nbackend = ollama glm-5.3-flash think url=https://example.com/api/chat\n",
        );
        let (status, listed) = ask(&server, "GET", "/api/models/chain", "");
        assert_eq!(status, 200);
        let items = listed.get("lines").and_then(Value::as_array).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].get("custom"), Some(&Value::Bool(false)));
        assert_eq!(
            items[1].get("custom"),
            Some(&Value::Bool(true)),
            "a command"
        );
        assert_eq!(items[2].get("custom"), Some(&Value::Bool(true)), "a url");

        let local = |more: &str| {
            let item = format!(
                ",\"items\":[{{\"keep\":0}},{{\"kind\":\"ollama-local\",\"model\":\"acme:8b\"{more}}},{{\"keep\":1}},{{\"keep\":2}}]"
            );
            post(&server, "/api/models/chain", &item).0
        };
        assert_eq!(local(",\"timeout\":601"), 400);
        assert_eq!(local(",\"timeout\":600"), 200);
        assert_eq!(lines(&server)[1], "ollama-local acme:8b timeout=600");
        let without = ",\"items\":[{\"keep\":0},{\"keep\":2},{\"keep\":3}]";
        assert_eq!(post(&server, "/api/models/chain", without).0, 200);

        // Reorder, drop one, add one: kept lines come back as they were.
        let (status, _) = post(
            &server,
            "/api/models/chain",
            ",\"items\":[{\"keep\":2},{\"keep\":0},{\"kind\":\"claude\",\"model\":\"claude-sonnet-5-5\",\"effort\":\"high\",\"hourly\":20,\"daily\":90}]",
        );
        assert_eq!(status, 200);
        assert_eq!(
            lines(&server),
            [
                "ollama glm-5.3-flash think url=https://example.com/api/chat",
                "ollama deepseek-v4.1-flash",
                "claude claude-sonnet-5-5 high hourly=20 daily=90"
            ]
        );
        let config = fs::read_to_string(server.dir.join(space::CONFIG_FILE)).unwrap();
        assert!(config.contains("second_opinion = none"), "other lines stay");

        // What the page may not write.
        let before = lines(&server);
        for fields in [
            ",\"items\":[{\"kind\":\"command\",\"model\":\"/bin/sh\"}]",
            ",\"items\":[{\"kind\":\"ollama\",\"model\":\"x url=https://evil.example\"}]",
            ",\"items\":[{\"kind\":\"ollama\",\"model\":\"x\",\"effort\":\"a=b\"}]",
            ",\"items\":[{\"kind\":\"ollama\",\"model\":\"x\\ny\"}]",
            ",\"items\":[{\"keep\":9}]",
            ",\"items\":[{\"kind\":\"codex\",\"model\":\"m\",\"hourly\":99999}]",
        ] {
            assert_eq!(
                post(&server, "/api/models/chain", fields).0,
                400,
                "{fields}"
            );
        }
        assert_eq!(lines(&server), before, "nothing changed");
        assert_eq!(
            ask(&server, "POST", "/api/models/chain", "{\"items\":[]}").0,
            403,
            "no token"
        );
    }

    #[test]
    fn a_model_is_switched_off_by_hand_and_on_again_and_only_a_model_of_the_chain() {
        let server = server("ui-models-switch", "backend = command /bin/echo hi\n");
        assert_eq!(
            post(
                &server,
                "/api/models/switch",
                ",\"model\":\"nobody\",\"on\":false"
            )
            .0,
            400
        );
        let state = |server: &Server| {
            let (_, status) = ask(server, "GET", "/api/status", "");
            status
                .get("models")
                .and_then(Value::as_array)
                .and_then(|m| m.first())
                .and_then(|m| m.str_at("state").map(str::to_string))
                .unwrap()
        };
        assert_eq!(state(&server), "ready");
        let off = ",\"model\":\"command:/bin/echo\",\"on\":false";
        let on = ",\"model\":\"command:/bin/echo\",\"on\":true";
        assert_eq!(post(&server, "/api/models/switch", off).0, 200);
        assert_eq!(state(&server), "switched_off");
        assert_eq!(post(&server, "/api/models/switch", on).0, 200);
        assert_eq!(state(&server), "ready");
    }

    #[test]
    fn the_models_to_pick_from_are_listed_for_each_kind_with_their_efforts() {
        let server = server("ui-models-available", "");
        let (status, list) = ask(&server, "GET", "/api/models/available", "");
        assert_eq!(status, 200);
        let has = |kind: &str, name: &str| {
            list.get(kind)
                .and_then(|k| k.get("models"))
                .and_then(Value::as_array)
                .is_some_and(|m| m.iter().any(|x| x.as_str() == Some(name)))
        };
        assert!(has("claude", "claude-sonnet-5-5") && has("codex", "gpt-6.1-terra"));
        assert!(
            list.get("ollama")
                .and_then(|k| k.get("models"))
                .and_then(Value::as_array)
                .is_some_and(|m| !m.is_empty()),
            "a list from Ollama, or the fixed one when it cannot be asked"
        );
        assert!(
            list.get("opencode")
                .and_then(|k| k.get("models"))
                .and_then(Value::as_array)
                .is_some_and(|m| !m.is_empty())
        );
        let go = json::parse(
            r#"{"data":[{"id":"a","api":{"chat-completions":{}}},{"id":"b","api":{"messages":{}}},
                {"id":"c d","api":{"chat-completions":{}}},{"id":"e","api":{"responses":{},"chat-completions":{}}},
                {"id":"f","api":{"responses":{}},"go":{"training":false}},
                {"id":"g","api":{"chat-completions":{}},"go":{"training":true}}]}"#,
        )
        .unwrap();
        assert_eq!(
            opencode_callable(&go),
            [
                ("a".to_string(), false),
                ("e".to_string(), false),
                ("f".to_string(), true)
            ]
        );
        let efforts = list
            .get("efforts")
            .and_then(|e| e.get("claude"))
            .and_then(Value::as_array);
        assert_eq!(efforts.map(<[Value]>::len), Some(5));
    }
}
