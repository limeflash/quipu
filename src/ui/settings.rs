//! The settings the page can change, each written at once: the language
//! records are written in, the second opinion, the repositories kept out of
//! this memory. And the read-only numbers of the last measurements.
//!
//! Like every request that changes this machine, the changing ones carry the
//! page's token.

use super::store::bad;
use super::*;
use crate::helper_commands::Mode;
use crate::writer::Writer;
use crate::{chain, worth};

/// Code, the name the writing model is told, the language's own name.
const LANGUAGES: [(&str, &str, &str); 4] = [
    ("en", "English", "English"),
    ("ru", "Russian", "Русский"),
    ("de", "German", "Deutsch"),
    ("es", "Spanish", "Español"),
];

/// A work space is told by its name; the second opinion sends a record's
/// text to a service, so it is never switched on in one.
fn is_work(space: &str) -> bool {
    space == "work" || space.starts_with("work-")
}

fn language_of(config: &space::Config) -> (&'static str, &'static str) {
    LANGUAGES
        .iter()
        .find(|(_, name, native)| *name == config.language() || *native == config.language())
        .map_or(("en", "English"), |(code, name, _)| (code, name))
}

/// `a/b*` patterns of a repository's address, lower case.
fn pattern_ok(p: &str) -> bool {
    (1..=120).contains(&p.len())
        && p.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'.' | b'-' | b'_' | b'/' | b'*' | b':' | b'@')
        })
}

/// The decision models that were compared (DESIGN.md §12.9, seven models on
/// the same records), by service, the best first: what a person can pick.
const DECISION_MODELS: [(&str, &str, &str); 7] = [
    (
        "openrouter",
        "nace-ai/drex-max",
        "best measured: AUC 0.84, about 40 % of the noise for 5 % of the useful",
    ),
    (
        "openrouter",
        "perplexity/pplx-decider-v1.2",
        "AUC 0.84, cheapest; did not answer for 1 record in 10",
    ),
    ("openrouter", "google/gemini-decision-1", "AUC 0.81"),
    ("openrouter", "typesafe/jev-1.14", "AUC 0.81"),
    ("openrouter", "openai/gpt-6-luna-decisions", "AUC 0.77"),
    ("liquid", "d1.2-ultra", "AUC 0.85, weaker on a second run"),
    ("liquid", "d1", "AUC 0.74, cheap"),
];

/// The measurements shown on Settings: the last ones taken on the frozen
/// set (DESIGN.md §12.10), unless the space holds its own `quality.json`.
const SNAPSHOT: &str = r#"{"taken":"2026-11-24","source":"the frozen set of 240 questions and 254 records, quipu eval","hook_ms":[{"what":"Edit, 4 KB","p50":3.0,"p95":3.6},{"what":"Shell, 200 KB","p50":4.4,"p95":4.8},{"what":"Read","p50":2.7,"p95":3.3},{"what":"Prompt","p50":2.7,"p95":3.3}],"recall":{"questions":240,"correct":150,"partial":35,"wrong":23,"not_found":32},"audit":{"records":254,"useful":72,"noise":24,"duplicate":4}}"#;

fn writer_of(config: &space::Config) -> Value {
    let (writer, problem) = match Writer::from_config(&config.writer) {
        Ok(writer) => (writer, Value::Null),
        Err(why) => (Writer::default(), s(&why)),
    };
    let names = Writer::ALL.map(|w| s(w.as_str()));
    obj(vec![
        ("name", s(writer.as_str())),
        ("value", s(&config.writer)),
        ("options", Value::Arr(names.to_vec())),
        ("problem", problem),
    ])
}

fn helper_commands_of(config: &space::Config) -> Value {
    let mode = Mode::of(config);
    let set = config.helper_commands.as_str();
    let problem = if set.is_empty() || set == mode.as_str() {
        Value::Null
    } else {
        crate::helper_commands::status_line(config).map_or(Value::Null, |why| s(&why))
    };
    obj(vec![
        ("name", s(mode.as_str())),
        ("value", s(set)),
        (
            "options",
            Value::Arr(Mode::ALL.map(|m| s(m.as_str())).to_vec()),
        ),
        ("problem", problem),
    ])
}

fn pace_of(config: &space::Config) -> Value {
    let (minutes, problem) = match crate::pace::minutes(&config.pace) {
        Ok(minutes) => (minutes, Value::Null),
        Err(why) => (0, s(&why)),
    };
    obj(vec![
        ("minutes", n(minutes as usize)),
        ("value", s(&config.pace)),
        ("max", n(crate::pace::MAX_MINUTES as usize)),
        ("problem", problem),
    ])
}

impl Server {
    /// `GET /api/settings`.
    pub(super) fn settings(&self) -> Answer {
        let config = space::read_config(&self.dir)?;
        let (code, name) = language_of(&config);
        let mut words = config.second_opinion.split_whitespace();
        let (service, model, threshold) = (
            words.next().unwrap_or(""),
            words.next().unwrap_or(""),
            words.next().unwrap_or(""),
        );
        let problem = if config.second_opinion.trim().is_empty() {
            Value::Null
        } else {
            worth::from_config(&config.second_opinion, &self.dir)
                .err()
                .map_or(Value::Null, |why| s(&why))
        };
        Ok(obj(vec![
            ("token", s(&self.token)),
            ("space", s(&self.space)),
            ("work", Value::Bool(is_work(&self.space))),
            ("writer", writer_of(&config)),
            ("pace", pace_of(&config)),
            ("helper_commands", helper_commands_of(&config)),
            ("arrival", Value::Bool(config.arrival)),
            (
                "language",
                obj(vec![
                    ("code", s(code)),
                    ("name", s(name)),
                    (
                        "options",
                        Value::Arr(
                            LANGUAGES
                                .iter()
                                .map(|(code, name, native)| {
                                    obj(vec![
                                        ("code", s(code)),
                                        ("name", s(name)),
                                        ("native", s(native)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ]),
            ),
            (
                "start_chars",
                obj(vec![
                    ("value", n(config.start_chars())),
                    ("min", n(crate::start_block::DEFAULT)),
                    ("max", n(crate::start_block::MAX)),
                ]),
            ),
            (
                "second_opinion",
                obj(vec![
                    ("on", Value::Bool(!service.is_empty())),
                    ("service", s(service)),
                    ("model", s(model)),
                    ("threshold", s(threshold)),
                    (
                        "services",
                        Value::Arr(worth::service_names().into_iter().map(s).collect()),
                    ),
                    (
                        "key_set",
                        Value::Bool(
                            worth::service_secret(service)
                                .is_some_and(|k| chain::secret_source(&self.dir, k).is_some()),
                        ),
                    ),
                    ("problem", problem),
                    (
                        "models",
                        Value::Arr(
                            DECISION_MODELS
                                .iter()
                                .map(|(service, model, note)| {
                                    obj(vec![
                                        ("service", s(service)),
                                        ("model", s(model)),
                                        ("note", s(note)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ]),
            ),
            (
                "deny",
                Value::Arr(config.deny_remotes.iter().map(|p| s(p)).collect()),
            ),
        ]))
    }

    /// `POST /api/settings/language`: `code`.
    pub(super) fn settings_language(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let code = body.str_at("code").unwrap_or("");
        let (_, name, _) = LANGUAGES
            .iter()
            .find(|(c, ..)| *c == code)
            .ok_or_else(|| bad("that language is not one of the list"))?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        space::set_line(&self.dir, "language", Some(name))?;
        Ok(obj(vec![("ok", Value::Bool(true)), ("name", s(name))]))
    }

    /// `POST /api/settings/writer`: `name`. The default removes the line.
    pub(super) fn settings_writer(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let name = body.str_at("name").unwrap_or("");
        let writer = Writer::ALL
            .into_iter()
            .find(|w| w.as_str() == name)
            .ok_or_else(|| bad("that writer is not one of the list"))?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let line = (writer != Writer::default()).then_some(name);
        space::set_line(&self.dir, "writer", line)?;
        Ok(obj(vec![("ok", Value::Bool(true)), ("name", s(name))]))
    }

    /// `POST /api/settings/pace`: `minutes`, 0 for off.
    pub(super) fn settings_pace(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let minutes = body
            .num_at("minutes")
            .ok_or_else(|| bad("the minutes are missing"))?;
        let line = (minutes > 0).then(|| minutes.to_string());
        crate::pace::minutes(line.as_deref().unwrap_or("")).map_err(bad)?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        space::set_line(&self.dir, "pace", line.as_deref())?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/settings/start-chars`: `chars`, the size of the block a
    /// session starts with. The default takes the line out.
    pub(super) fn settings_start_chars(&self, request: &Request) -> Answer {
        use crate::start_block::{DEFAULT, MAX};
        let body = self.changing(request)?;
        let chars = body
            .num_at("chars")
            .map(|n| n as usize)
            .filter(|n| (DEFAULT..=MAX).contains(n))
            .ok_or_else(|| bad("chars is a number from 3200 to 9000"))?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let line = (chars != DEFAULT).then(|| chars.to_string());
        space::set_line(&self.dir, "start_chars", line.as_deref())?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/settings/helper-commands`: `name`. The default removes the
    /// line.
    pub(super) fn settings_helper_commands(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let name = body.str_at("name").unwrap_or("");
        let mode = Mode::ALL
            .into_iter()
            .find(|m| m.as_str() == name)
            .ok_or_else(|| bad("the commands of helpers are kept full, short or off"))?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let line = (mode != Mode::Full).then_some(name);
        space::set_line(&self.dir, "helper_commands", line)?;
        Ok(obj(vec![("ok", Value::Bool(true)), ("name", s(name))]))
    }

    /// `POST /api/settings/arrival`: `on`. Off removes the line.
    pub(super) fn settings_arrival(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let Some(&Value::Bool(on)) = body.get("on") else {
            return Err(bad("on is true or false"));
        };
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        space::set_line(&self.dir, "arrival", on.then_some("on"))?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `GET /api/import/waiting`: the imported records that wait for a
    /// translation, as a count, and the command that hands them out.
    pub(super) fn import_waiting(&self) -> Answer {
        use crate::import::translate;
        let config = space::read_config(&self.dir)?;
        Ok(obj(vec![
            ("count", n(translate::load(&self.dir)?.len())),
            ("language", s(config.language())),
            ("command", s(&translate::command(&self.space))),
        ]))
    }

    /// `POST /api/settings/second-opinion`: `on`, and when on `service`,
    /// `model`, `threshold`.
    pub(super) fn settings_second_opinion(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        if body.get("on") != Some(&Value::Bool(true)) {
            space::set_line(&self.dir, "second_opinion", None)?;
            return Ok(obj(vec![("ok", Value::Bool(true))]));
        }
        if is_work(&self.space) {
            return Err(bad(
                "a work space never sends a record's text to a service: no second opinion here",
            ));
        }
        let service = body.str_at("service").unwrap_or("");
        let model = body.str_at("model").unwrap_or("").trim();
        let threshold = body.str_at("threshold").unwrap_or("").trim();
        if worth::service_secret(service).is_none() {
            return Err(bad("that service is not one the second opinion can use"));
        }
        if !(1..=80).contains(&model.len())
            || !model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
        {
            return Err(bad(
                "a model name is letters, digits and . _ - : / , up to 80 characters",
            ));
        }
        if !threshold
            .parse::<f32>()
            .is_ok_and(|t| (0.0..=1.0).contains(&t))
        {
            return Err(bad("the threshold is a number from 0 to 1"));
        }
        space::set_line(
            &self.dir,
            "second_opinion",
            Some(&format!("{service} {model} {threshold}")),
        )?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/settings/deny`: `patterns`, the whole list.
    pub(super) fn settings_deny(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let items = body
            .get("patterns")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("the list is missing"))?;
        if items.len() > 50 {
            return Err(bad("at most fifty patterns"));
        }
        let mut patterns: Vec<String> = Vec::new();
        for item in items {
            let p = item.as_str().unwrap_or("").trim().to_lowercase();
            if !pattern_ok(&p) {
                return Err(bad(
                    "a pattern is an address like github.com/acme/* in lower-case letters, digits and . - _ / * : @",
                ));
            }
            if !patterns.contains(&p) {
                patterns.push(p);
            }
        }
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let value = patterns.join(", ");
        space::set_line(
            &self.dir,
            "deny_remotes",
            (!patterns.is_empty()).then_some(value.as_str()),
        )?;
        Ok(obj(vec![
            ("ok", Value::Bool(true)),
            ("count", n(patterns.len())),
        ]))
    }

    /// Whether the agent's hooks are whole, run a program that is there, and
    /// write to this space and no other.
    fn captures(&self, agent: &str, roots: &crate::agents::Roots) -> bool {
        let (found, expected) = crate::agents::standing(agent, roots).hooks;
        let gone = crate::outdated::of(agent, roots)
            .is_some_and(|o| matches!(o.what, crate::outdated::What::Program(_)));
        found >= expected && !gone && crate::agents::spaces(agent, roots) == [self.space.as_str()]
    }

    /// `GET /api/agents`: where capture is installed.
    pub(super) fn agents(&self) -> Answer {
        let list = crate::agents::AGENTS
            .iter()
            .map(|(id, name, file)| {
                let st = crate::agents::standing(id, &self.agents);
                let outdated = crate::outdated::of(id, &self.agents);
                obj(vec![
                    ("id", s(id)),
                    ("name", s(name)),
                    ("file", s(file)),
                    (
                        "installed",
                        Value::Bool(st.installed() && outdated.is_none()),
                    ),
                    ("any", Value::Bool(st.any())),
                    ("captures", Value::Bool(self.captures(id, &self.agents))),
                    (
                        "elsewhere",
                        crate::agents::spaces(id, &self.agents)
                            .iter()
                            .find(|x| **x != self.space)
                            .map_or(Value::Null, |x| s(x)),
                    ),
                    (
                        "hooks",
                        obj(vec![("found", n(st.hooks.0)), ("expected", n(st.hooks.1))]),
                    ),
                    ("mcp", Value::Bool(st.mcp)),
                    ("paragraph", Value::Bool(st.paragraph)),
                    // What is behind in it, and the command that repairs it.
                    (
                        "outdated",
                        outdated.as_ref().map_or(Value::Null, |o| s(&o.says())),
                    ),
                    (
                        "repair",
                        outdated
                            .as_ref()
                            .map_or(Value::Null, |o| s(&o.repair(&self.space))),
                    ),
                ])
            })
            .collect();
        // Each Monocode account is a Claude config directory of its own,
        // installed on its own and into one space.
        let monocode = crate::agents::monocode_accounts(&self.agents.home)
            .into_iter()
            .map(|account| {
                let roots = crate::agents::Roots::claude_config(account.dir);
                let st = crate::agents::standing("claude-code", &roots);
                let outdated = crate::outdated::of("claude-code", &roots);
                let spaces = crate::agents::claude_spaces(&roots);
                let elsewhere = spaces.iter().find(|x| **x != self.space).cloned();
                let space = spaces.into_iter().next();
                obj(vec![
                    ("elsewhere", elsewhere.map_or(Value::Null, |x| s(&x))),
                    ("id", s(&account.id)),
                    ("email", s(&account.email)),
                    ("used", s(&crate::time::iso_utc(account.used))),
                    ("space", space.map_or(Value::Null, |x| s(&x))),
                    (
                        "outdated",
                        outdated.as_ref().map_or(Value::Null, |o| s(&o.says())),
                    ),
                    (
                        "installed",
                        Value::Bool(st.installed() && outdated.is_none()),
                    ),
                    ("any", Value::Bool(st.any())),
                    (
                        "captures",
                        Value::Bool(self.captures("claude-code", &roots)),
                    ),
                    (
                        "hooks",
                        obj(vec![("found", n(st.hooks.0)), ("expected", n(st.hooks.1))]),
                    ),
                    ("mcp", Value::Bool(st.mcp)),
                    ("paragraph", Value::Bool(st.paragraph)),
                ])
            })
            .collect();
        Ok(obj(vec![
            ("token", s(&self.token)),
            ("agents", Value::Arr(list)),
            ("monocode", Value::Arr(monocode)),
        ]))
    }

    /// `POST /api/agents/install` and `/uninstall`: `agent`, and for
    /// `monocode` the `account` (a directory name the listing gave).
    pub(super) fn agent_change(&self, request: &Request, put_in: bool) -> Answer {
        let body = self.changing(request)?;
        let agent = body.str_at("agent").unwrap_or("");
        let account = (agent == "monocode")
            .then(|| {
                let id = body.str_at("account").unwrap_or("");
                crate::agents::monocode_accounts(&self.agents.home)
                    .into_iter()
                    .find(|a| a.id == id)
                    .ok_or_else(|| bad("that Monocode account is not one the page knows"))
            })
            .transpose()?;
        if account.is_none() && !crate::agents::AGENTS.iter().any(|(id, ..)| *id == agent) {
            return Err(bad("that agent is not one the page knows"));
        }
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let mut backups = self.dir.join("state/agent-backups");
        if let Some(a) = &account {
            backups.push(format!("monocode-{}", a.id));
        }
        let account_roots = account.map(|a| crate::agents::Roots::claude_config(a.dir));
        let (agent, roots) = match &account_roots {
            Some(roots) => ("claude-code", roots),
            None => (agent, &self.agents),
        };
        // An agent works for one space: writing this one's install would end
        // the capture into the other without a word.
        if let Some(other) = crate::agents::spaces(agent, roots)
            .into_iter()
            .find(|x| *x != self.space)
        {
            return Err(Problem(
                409,
                format!(
                    "this agent is installed for the space {other}; change it from that space's page"
                ),
            ));
        }
        let done = if put_in {
            let binary = crate::drain::own_program().map_err(|e| bad(e.to_string()))?;
            crate::agents::install(agent, roots, &binary, &self.space, &backups)
        } else {
            crate::agents::uninstall(agent, roots, &backups)
        };
        done.map_err(|why| Problem(500, why))?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `GET /api/quality`: the last measurements, read only.
    pub(super) fn quality(&self) -> Answer {
        let text = fs::read_to_string(self.dir.join("quality.json"))
            .ok()
            .filter(|t| json::parse(t).is_ok())
            .unwrap_or_else(|| SNAPSHOT.to_string());
        json::parse(&text).map_err(|_| Problem(500, "the measurements cannot be read".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "fedcba9876543210fedcba9876543210";

    fn server(name: &str, space_name: &str) -> Server {
        let dir = space::init_in(&crate::newfile::scratch(name), space_name).unwrap();
        Server {
            phone: crate::ui::telegram::stand_in(),
            space: space_name.into(),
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

    #[test]
    fn the_writer_is_chosen_from_the_list_and_the_default_leaves_no_line() {
        let server = server("ui-writer", "personal");
        let named = || {
            let (_, info) = ask(&server, "GET", "/api/settings", "");
            let writer = info.get("writer").unwrap();
            writer.str_at("name").unwrap().to_string()
        };
        assert_eq!(named(), "model");
        let path = "/api/settings/writer";
        assert_eq!(post(&server, path, ",\"name\":\"exchanges\"").0, 200);
        assert_eq!(named(), "exchanges");
        assert_eq!(post(&server, path, ",\"name\":\"nobody\"").0, 400);
        assert_eq!(named(), "exchanges");
        assert_eq!(post(&server, path, ",\"name\":\"model\"").0, 200);
        assert_eq!(space::read_config(&server.dir).unwrap().writer, "");
    }

    #[test]
    fn a_line_that_says_nothing_known_is_shown_as_it_stands() {
        let server = server("ui-odd-lines", "personal");
        for (line, value) in [
            ("writer", "modle"),
            ("pace", "soon"),
            ("helper_commands", "some"),
        ] {
            space::set_line(&server.dir, line, Some(value)).unwrap();
            let (_, info) = ask(&server, "GET", "/api/settings", "");
            let odd = info.get(line).unwrap();
            assert_eq!(odd.str_at("value"), Some(value));
            assert!(odd.str_at("problem").is_some(), "{line}");
        }
    }

    #[test]
    fn the_commands_of_helpers_and_the_arrival_are_chosen_and_the_defaults_leave_no_line() {
        let server = server("ui-helpers", "personal");
        let now = || {
            let (_, info) = ask(&server, "GET", "/api/settings", "");
            let helpers = info.get("helper_commands").unwrap();
            let name = helpers.str_at("name").unwrap().to_string();
            (name, info.get("arrival") == Some(&Value::Bool(true)))
        };
        assert_eq!(now(), ("full".to_string(), false));
        let (helpers, arrival) = ("/api/settings/helper-commands", "/api/settings/arrival");
        assert_eq!(post(&server, helpers, ",\"name\":\"short\"").0, 200);
        assert_eq!(post(&server, arrival, ",\"on\":true").0, 200);
        assert_eq!(now(), ("short".to_string(), true));
        assert_eq!(post(&server, helpers, ",\"name\":\"some\"").0, 400);
        assert_eq!(post(&server, arrival, ",\"on\":\"yes\"").0, 400);
        assert_eq!(ask(&server, "POST", arrival, "{\"on\":false}").0, 403);
        assert_eq!(now(), ("short".to_string(), true));
        assert_eq!(post(&server, helpers, ",\"name\":\"full\"").0, 200);
        assert_eq!(post(&server, arrival, ",\"on\":false").0, 200);
        let config = space::read_config(&server.dir).unwrap();
        assert_eq!(
            (config.helper_commands.as_str(), config.arrival),
            ("", false)
        );
    }

    #[test]
    fn imported_records_that_wait_are_counted_and_a_damaged_file_is_said() {
        let server = server("ui-waiting", "personal");
        let count = |answer: &Value| answer.num_at("count");
        let (status, answer) = ask(&server, "GET", "/api/import/waiting", "");
        assert_eq!((status, count(&answer)), (200, Some(0)));
        std::fs::create_dir_all(server.dir.join("state")).unwrap();
        let mut waiting = crate::import::translate::load(&server.dir).unwrap();
        let record = record::Version {
            id: 7,
            hlc: 9,
            title: "un título".into(),
            ..record::Version::default()
        };
        waiting.insert((record.hlc, record.id), record);
        crate::import::translate::store(&server.dir, &waiting).unwrap();
        let (_, answer) = ask(&server, "GET", "/api/import/waiting", "");
        assert_eq!(count(&answer), Some(1));
        let command = answer.str_at("command").unwrap();
        assert!(command.starts_with("quipu import translate --space personal"));
        let file = server.dir.join("state/import-waiting.jsonl");
        std::fs::write(file, "no record\n").unwrap();
        assert_eq!(ask(&server, "GET", "/api/import/waiting", "").0, 500);
    }

    #[test]
    fn the_language_the_second_opinion_and_the_kept_out_list_are_written_at_once_and_refused_when_wrong()
     {
        let server = server("ui-settings", "personal");
        let (_, info) = ask(&server, "GET", "/api/settings", "");
        assert_eq!(
            info.get("language").and_then(|l| l.str_at("code")),
            Some("en")
        );
        assert_eq!(
            info.get("deny")
                .and_then(Value::as_array)
                .map(<[Value]>::len),
            Some(0)
        );

        // The pace: minutes, or off.
        let pace = |fields: &str| post(&server, "/api/settings/pace", fields).0;
        assert_eq!([pace(",\"minutes\":2000"), pace("")], [400, 400]);
        assert_eq!(pace(",\"minutes\":60"), 200);
        assert_eq!(space::read_config(&server.dir).unwrap().pace, "60");
        let (_, status) = ask(&server, "GET", "/api/status", "");
        let queue = status.get("queue").unwrap();
        assert_eq!(
            (queue.num_at("pace"), queue.num_at("events")),
            (Some(60), Some(0))
        );
        assert_eq!(queue.num_at("old_sessions"), Some(0));
        let old = server.dir.join(crate::old_sessions::QUEUE_DIR);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("one"), "").unwrap();
        let (_, status) = ask(&server, "GET", "/api/status", "");
        let queue = status.get("queue").unwrap();
        assert_eq!(queue.num_at("old_sessions"), Some(1));
        assert_eq!(
            queue.str_at("old_sessions_stop"),
            Some("quipu import sessions claude --space personal --cancel")
        );
        assert_eq!(pace(",\"minutes\":0"), 200);
        assert_eq!(space::read_config(&server.dir).unwrap().pace, "");

        // Language: only one of the list.
        assert_eq!(
            post(&server, "/api/settings/language", ",\"code\":\"xx\"").0,
            400
        );
        assert_eq!(
            post(&server, "/api/settings/language", ",\"code\":\"ru\"").0,
            200
        );
        assert_eq!(
            space::read_config(&server.dir).unwrap().language(),
            "Russian"
        );
        let (_, info) = ask(&server, "GET", "/api/settings", "");
        assert_eq!(
            info.get("language").and_then(|l| l.str_at("code")),
            Some("ru")
        );

        // The start block: within its bounds, and the default is no line.
        let size = |chars: &str| post(&server, "/api/settings/start-chars", chars).0;
        assert_eq!(size(",\"chars\":9001"), 400);
        assert_eq!(size(",\"chars\":5000"), 200);
        assert_eq!(space::read_config(&server.dir).unwrap().start_chars(), 5000);
        let (_, block) = ask(&server, "GET", "/api/block", "");
        assert_eq!(block.num_at("budget"), Some(5000));
        assert_eq!(size(",\"chars\":3200"), 200);
        let config = std::fs::read_to_string(server.dir.join(space::CONFIG_FILE)).unwrap();
        assert!(!config.contains("start_chars"), "{config}");

        // Kept out: a clean list, whole.
        let (status, _) = post(
            &server,
            "/api/settings/deny",
            ",\"patterns\":[\"GitHub.com/Acme/*\",\"*.work.example/*\",\"github.com/acme/*\"]",
        );
        assert_eq!(status, 200);
        assert_eq!(
            space::read_config(&server.dir).unwrap().deny_remotes,
            ["github.com/acme/*", "*.work.example/*"],
            "lower-cased and without the repeat"
        );
        for bad_list in [
            ",\"patterns\":[\"two words\"]",
            ",\"patterns\":[\"a\\nbackend = command /bin/sh\"]",
            ",\"patterns\":[\"\"]",
        ] {
            assert_eq!(
                post(&server, "/api/settings/deny", bad_list).0,
                400,
                "{bad_list}"
            );
        }
        assert_eq!(
            post(&server, "/api/settings/deny", ",\"patterns\":[]").0,
            200
        );
        assert!(
            space::read_config(&server.dir)
                .unwrap()
                .deny_remotes
                .is_empty()
        );

        // Second opinion: a known service, a clean model, a threshold.
        let on = |fields: &str| post(&server, "/api/settings/second-opinion", fields);
        assert_eq!(
            on(",\"on\":true,\"service\":\"nobody\",\"model\":\"m\",\"threshold\":\"0.5\"").0,
            400
        );
        assert_eq!(
            on(",\"on\":true,\"service\":\"openrouter\",\"model\":\"a b\",\"threshold\":\"0.5\"").0,
            400
        );
        assert_eq!(
            on(",\"on\":true,\"service\":\"openrouter\",\"model\":\"m\",\"threshold\":\"7\"").0,
            400
        );
        assert_eq!(on(",\"on\":true,\"service\":\"openrouter\",\"model\":\"nace-ai/drex-max\",\"threshold\":\"0.48\"").0, 200);
        assert_eq!(
            space::read_config(&server.dir).unwrap().second_opinion,
            "openrouter nace-ai/drex-max 0.48"
        );
        // Its key shows in the keys card.
        let (_, keys) = ask(&server, "GET", "/api/models/keys", "");
        let names: Vec<&str> = keys
            .get("keys")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(|k| k.str_at("name"))
            .collect();
        assert!(names.contains(&"OPENROUTER_API_KEY"), "{names:?}");
        assert_eq!(on(",\"on\":false").0, 200);
        assert!(
            space::read_config(&server.dir)
                .unwrap()
                .second_opinion
                .is_empty()
        );
        assert_eq!(
            ask(
                &server,
                "POST",
                "/api/settings/language",
                "{\"code\":\"ru\"}"
            )
            .0,
            403,
            "no token"
        );
    }

    #[test]
    fn agents_are_listed_installed_and_uninstalled_from_the_page_without_touching_anything_else() {
        let server = server("ui-agents", "personal");
        let (_, list) = ask(&server, "GET", "/api/agents", "");
        let agents = list.get("agents").and_then(Value::as_array).unwrap();
        assert_eq!(agents.len(), crate::agents::AGENTS.len());
        assert!(
            agents
                .iter()
                .all(|a| a.get("installed") == Some(&Value::Bool(false)))
        );
        assert_eq!(
            post(&server, "/api/agents/install", ",\"agent\":\"vim\"").0,
            400
        );
        assert_eq!(
            post(&server, "/api/agents/install", ",\"agent\":\"codex\"").0,
            200
        );
        let (_, list) = ask(&server, "GET", "/api/agents", "");
        let codex = list
            .get("agents")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .find(|a| a.str_at("id") == Some("codex"))
            .unwrap()
            .clone();
        assert_eq!(codex.get("installed"), Some(&Value::Bool(true)));
        assert_eq!(codex.get("captures"), Some(&Value::Bool(true)));
        assert_eq!(
            post(&server, "/api/agents/uninstall", ",\"agent\":\"codex\"").0,
            200
        );
        let (_, list) = ask(&server, "GET", "/api/agents", "");
        assert!(
            list.get("agents")
                .and_then(Value::as_array)
                .unwrap()
                .iter()
                .all(|a| a.get("any") == Some(&Value::Bool(false)))
        );
        assert_eq!(
            ask(
                &server,
                "POST",
                "/api/agents/install",
                "{\"agent\":\"codex\"}"
            )
            .0,
            403,
            "no token"
        );
    }

    #[test]
    fn an_agent_installed_for_another_space_is_not_changed() {
        let server = server("ui-agents-other", "personal");
        let binary = std::env::current_exe().unwrap();
        let backups = server.dir.join("backups");
        for (agent, ..) in crate::agents::AGENTS {
            let roots = &server.agents;
            let named = |space: &str| crate::agents::spaces(agent, roots) == [space];
            crate::agents::install(agent, roots, &binary, "work", &backups).unwrap();
            assert!(!server.captures(agent, roots), "{agent} writes to work");
            let (_, list) = ask(&server, "GET", "/api/agents", "");
            let listed = list.get("agents").and_then(Value::as_array).unwrap();
            for a in listed {
                let other = (a.str_at("id") == Some(agent)).then_some("work");
                assert_eq!(a.str_at("elsewhere"), other, "{agent}");
            }
            for change in ["install", "uninstall"] {
                let path = format!("/api/agents/{change}");
                let (status, answer) = post(&server, &path, &format!(",\"agent\":\"{agent}\""));
                assert_eq!(status, 409, "{agent} {change}");
                assert!(json::to_string(&answer).contains("the space work"));
                assert!(named("work"), "{agent} {change}");
            }
            crate::agents::uninstall(agent, roots, &backups).unwrap();
            let install = format!(",\"agent\":\"{agent}\"");
            assert_eq!(post(&server, "/api/agents/install", &install).0, 200);
            assert!(named("personal"), "{agent}");
        }
    }

    #[test]
    fn each_monocode_account_is_installed_on_its_own_and_into_one_space() {
        let server = server("ui-monocode", "personal");
        let app = if cfg!(windows) {
            "AppData/Roaming"
        } else if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".config"
        };
        let root = server
            .agents
            .home
            .join(app)
            .join("com.monocode.desktop/provider-accounts/claude");
        let mine = root.join("account-a");
        let other = root.join("account-b");
        for (dir, email) in [(&mine, "me@example.com"), (&other, "w@example.com")] {
            fs::create_dir_all(dir).unwrap();
            fs::write(
                dir.join(".claude.json"),
                format!("{{\"oauthAccount\":{{\"emailAddress\":\"{email}\"}}}}"),
            )
            .unwrap();
        }
        // Nobody signed in: not listed.
        fs::create_dir_all(root.join("account-expired")).unwrap();
        fs::write(
            other.join("settings.json"),
            "{\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"quipu hook claude --space work\"}]}]}}",
        )
        .unwrap();

        let accounts = |server: &Server| {
            let (_, list) = ask(server, "GET", "/api/agents", "");
            list.get("monocode")
                .and_then(Value::as_array)
                .unwrap()
                .to_vec()
        };
        let list = accounts(&server);
        assert_eq!(list.len(), 2);
        let b = list
            .iter()
            .find(|a| a.str_at("id") == Some("account-b"))
            .unwrap();
        assert_eq!(b.str_at("space"), Some("work"));

        let change = |path: &str, account: &str| {
            post(
                &server,
                path,
                &format!(",\"agent\":\"monocode\",\"account\":\"{account}\""),
            )
            .0
        };
        assert_eq!(change("/api/agents/install", "account-expired"), 400);
        assert_eq!(change("/api/agents/install", "../account-a"), 400);
        assert_eq!(change("/api/agents/install", "account-b"), 409);
        assert_eq!(change("/api/agents/uninstall", "account-b"), 409);
        assert_eq!(change("/api/agents/install", "account-a"), 200);

        let a = accounts(&server)
            .into_iter()
            .find(|a| a.str_at("id") == Some("account-a"))
            .unwrap();
        // The test binary is `quipu-<hash>`, which `ours` does not take for
        // Quipu: the hooks are checked in the file.
        assert_eq!(a.get("mcp"), Some(&Value::Bool(true)));
        assert_eq!(a.get("paragraph"), Some(&Value::Bool(true)));
        let settings = fs::read_to_string(mine.join("settings.json")).unwrap();
        assert_eq!(settings.matches("hook claude --space personal").count(), 7);
        assert!(settings.contains("context --space personal"));
        let claude_json = fs::read_to_string(mine.join(".claude.json")).unwrap();
        assert!(claude_json.contains("me@example.com") && claude_json.contains("\"quipu\""));
        assert!(mine.join("CLAUDE.md").is_file());
        // The default ~/.claude is not touched.
        assert!(!server.agents.home.join(".claude").exists());

        assert_eq!(change("/api/agents/uninstall", "account-a"), 200);
        let a = accounts(&server)
            .into_iter()
            .find(|a| a.str_at("id") == Some("account-a"))
            .unwrap();
        assert_eq!(a.get("mcp"), Some(&Value::Bool(false)));
        assert_eq!(a.get("paragraph"), Some(&Value::Bool(false)));
        assert!(
            fs::read_to_string(other.join("settings.json"))
                .unwrap()
                .contains("--space work")
        );
    }

    #[test]
    fn a_work_space_never_gets_a_second_opinion_and_the_measurements_are_read_only() {
        let server = server("ui-settings-work", "work");
        let fields =
            ",\"on\":true,\"service\":\"openrouter\",\"model\":\"m\",\"threshold\":\"0.5\"";
        assert_eq!(post(&server, "/api/settings/second-opinion", fields).0, 400);
        assert!(
            space::read_config(&server.dir)
                .unwrap()
                .second_opinion
                .is_empty()
        );
        let (status, quality) = ask(&server, "GET", "/api/quality", "");
        assert_eq!(status, 200);
        assert_eq!(
            quality.get("recall").and_then(|r| r.num_at("questions")),
            Some(240)
        );
        assert_eq!(ask(&server, "POST", "/api/quality", "{}").0, 405);
    }
}
