//! The keys the models of a space need: which are saved, saving one.
//!
//! Like the store requests, saving changes this machine, so it carries the
//! page's token. A key goes in once, in a request's body; it is tried
//! against the provider before it is kept, written to the space's
//! credentials file (readable by its owner alone) and shown in no answer.

use super::store::bad;
use super::*;
use crate::chain;

/// The key a model line needs, what a person calls it, and what uses it.
/// The chain's models, and the second opinion's service.
fn needed(
    lines: &[String],
    second_opinion: &str,
    space_dir: &Path,
) -> Vec<(&'static str, &'static str, String)> {
    let mut out: Vec<(&'static str, &'static str, String)> = lines
        .iter()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            match (words.next(), words.next()) {
                (Some("ollama"), Some(model)) => {
                    Some(("OLLAMA_API_KEY", "Ollama Cloud", format!("ollama {model}")))
                }
                (Some("opencode"), Some(model)) => Some((
                    "OPENCODE_API_KEY",
                    "OpenCode Go",
                    format!("opencode {model}"),
                )),
                // Only when a token is in use: without one the agent's own
                // login is used, and it is signed in from a terminal.
                (Some("claude"), Some(model))
                    if chain::secret_source(space_dir, "QUIPU_CLAUDE_TOKEN").is_some() =>
                {
                    Some((
                        "QUIPU_CLAUDE_TOKEN",
                        "Claude Code token",
                        format!("claude {model}"),
                    ))
                }
                _ => None,
            }
        })
        .collect();
    let mut words = second_opinion.split_whitespace();
    if let (Some(service), Some(model)) = (words.next(), words.next())
        && let Some(secret) = crate::worth::service_secret(service)
    {
        let label = match service {
            "openrouter" => "OpenRouter",
            _ => "Decision service",
        };
        out.push((secret, label, format!("second opinion {model}")));
    }
    out
}

/// A key is one line of visible characters and nothing that could be read
/// as the end of its line in the file.
fn plain(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && value.bytes().all(|b| b.is_ascii_graphic())
}

impl Server {
    /// `GET /api/models/keys`: what each model of the chain needs and
    /// whether it is there. Never a value.
    pub(super) fn models_keys(&self) -> Answer {
        let config = space::read_config(&self.dir)?;
        let (lines, second) = (config.backends, config.second_opinion);
        let mut names: Vec<&str> = needed(&lines, &second, &self.dir)
            .iter()
            .map(|(n, ..)| *n)
            .collect();
        names.dedup();
        let keys = names
            .into_iter()
            .map(|name| {
                let label = needed(&lines, &second, &self.dir)
                    .iter()
                    .find(|(n, ..)| *n == name)
                    .map_or("", |(_, l, _)| *l);
                let models: Vec<Value> = needed(&lines, &second, &self.dir)
                    .iter()
                    .filter(|(n, ..)| *n == name)
                    .map(|(.., model)| s(model))
                    .collect();
                let source = chain::secret_source(&self.dir, name);
                // Refused by its provider on a real call: the first of its
                // models that was, since the key is shared.
                let refused = needed(&lines, &second, &self.dir)
                    .iter()
                    .filter(|(n, ..)| *n == name)
                    .filter_map(|(.., model)| {
                        let who = match model.strip_prefix("second opinion ") {
                            Some(_) => "second_opinion".to_string(),
                            None => model.replacen(' ', ":", 1),
                        };
                        crate::access::known(&self.dir, &who)
                    })
                    // A token is a key too, though its agent calls the refusal a sign-in.
                    .filter(|l| l.lock == crate::access::Lock::Key || name == "QUIPU_CLAUDE_TOKEN")
                    .map(|l| l.at)
                    .min();
                obj(vec![
                    ("name", s(name)),
                    ("label", s(label)),
                    ("models", Value::Arr(models)),
                    ("set", Value::Bool(source.is_some())),
                    ("source", source.map_or(Value::Null, s)),
                    ("rejected_at", refused.map_or(Value::Null, at)),
                    // What a hook started by an agent can find: it does not
                    // see the environment of a shell.
                    (
                        "in_file",
                        Value::Bool(chain::secret_in_file(&self.dir, name).is_some()),
                    ),
                ])
            })
            .collect();
        Ok(obj(vec![
            ("token", s(&self.token)),
            ("keys", Value::Arr(keys)),
            ("chain_empty", Value::Bool(lines.is_empty())),
        ]))
    }

    /// `POST /api/models/key`: `name` and `value`. The key is tried with a
    /// real request first and kept only if the provider takes it.
    pub(super) fn models_key(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let config = space::read_config(&self.dir)?;
        let (lines, second) = (config.backends, config.second_opinion);
        let name = body.str_at("name").unwrap_or("");
        let value = body.str_at("value").unwrap_or("").trim().to_string();
        let uses: Vec<String> = needed(&lines, &second, &self.dir)
            .into_iter()
            .filter(|(n, ..)| *n == name)
            .map(|(.., model)| model)
            .collect();
        if uses.is_empty() {
            return Err(bad("no model of this space needs that key"));
        }
        if !plain(&value) {
            return Err(bad(
                "a key is one line of letters, digits and signs, with no space in it",
            ));
        }
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        // Trying a candidate key leaves the saved key's standing as it was,
        // unless the candidate is taken and saved.
        let tried: Vec<String> = if matches!(
            name,
            "OLLAMA_API_KEY" | "OPENCODE_API_KEY" | "QUIPU_CLAUDE_TOKEN"
        ) {
            uses.iter().map(|u| u.replacen(' ', ":", 1)).collect()
        } else {
            vec!["second_opinion".to_string()]
        };
        let before: Vec<(String, Option<crate::access::Locked>)> = tried
            .iter()
            .map(|t| (t.clone(), crate::access::known(&self.dir, t)))
            .collect();
        let put_back = || {
            for (t, was) in &before {
                crate::access::restore(&self.dir, t, was.clone());
            }
        };
        if !matches!(
            name,
            "OLLAMA_API_KEY" | "OPENCODE_API_KEY" | "QUIPU_CLAUDE_TOKEN"
        ) {
            // The second opinion's key: tried with one real question.
            let lookup = |n: &str| {
                if n == name {
                    Some(value.clone())
                } else {
                    chain::secret(&self.dir, n)
                }
            };
            let judge = crate::worth::from_config_with(&second, &self.dir, &lookup)
                .map_err(bad)?
                .ok_or_else(|| bad("the second opinion is not set up"))?;
            let sample = record::Version {
                kind: "config".into(),
                title: "The staging server listens on port 8443".into(),
                what: "It was moved there when the proxy changed, and the deploy script now reads the port from the environment.".into(),
                ..record::Version::default()
            };
            let answered = judge.try_doubts(&sample);
            // A busy model (429) or a service error (5xx) says nothing against
            // the key: it was taken, the model just could not answer now.
            let accepted_but_busy = answered.as_ref().err().is_some_and(|why| {
                why.ends_with("(429)") || (500..600).any(|c| why.ends_with(&format!("({c})")))
            });
            let ok = answered.is_ok() || accepted_but_busy;
            if ok {
                chain::save_secret(&self.dir, name, &value)?;
                crate::access::clear(&self.dir, "second_opinion");
            } else {
                put_back();
            }
            let probes = vec![obj(vec![
                ("model", s(&judge.name)),
                ("ok", Value::Bool(ok)),
                ("ms", n(0)),
                (
                    "said",
                    answered
                        .err()
                        .map_or(Value::Null, |why| s(&why.replace(&value, "[key]"))),
                ),
            ])];
            return Ok(obj(vec![
                ("ok", Value::Bool(ok)),
                ("probes", Value::Arr(probes)),
            ]));
        }
        let (chain, _) = chain::from_config_with(&lines, &self.dir, &|n| {
            if n == name {
                Some(value.clone())
            } else {
                chain::secret(&self.dir, n)
            }
        });
        let results = chain.probe(&|reply| crate::prompt::parse(reply, false, 0).map(|_| ()));
        let mut ok = !results.is_empty();
        let probes: Vec<Value> = results
            .into_iter()
            .filter(|(backend, _)| uses.iter().any(|u| u.replace(' ', ":") == *backend))
            .map(|(backend, result)| match result {
                Ok(call) => obj(vec![
                    ("model", s(&backend)),
                    ("ok", Value::Bool(true)),
                    ("ms", n(call.ms as usize)),
                ]),
                Err(why) => {
                    ok = false;
                    obj(vec![
                        ("model", s(&backend)),
                        ("ok", Value::Bool(false)),
                        ("said", s(&why.replace(&value, "[key]"))),
                    ])
                }
            })
            .collect();
        if ok {
            chain::save_secret(&self.dir, name, &value)?;
        } else {
            put_back();
        }
        Ok(obj(vec![
            ("ok", Value::Bool(ok)),
            ("probes", Value::Arr(probes)),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "fedcba9876543210fedcba9876543210";

    fn server(name: &str, lines: &str) -> Server {
        let root = crate::newfile::scratch(name);
        let dir = space::init_in(&root, "personal").unwrap();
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

    fn ask(server: &Server, method: &str, path: &str, body: &str) -> (u16, Value, String) {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut request = parse_head(&head).unwrap();
        request.body = body.into();
        let response = server.answer(&request);
        let text = String::from_utf8(response.body).unwrap();
        (
            response.status,
            json::parse(&text).unwrap_or(Value::Null),
            text,
        )
    }

    #[test]
    fn the_keys_a_chain_needs_are_listed_without_a_value_and_a_key_is_refused_unless_a_model_uses_it()
     {
        let server = server(
            "ui-keys",
            "backend = ollama deepseek-v4.1-flash\nbackend = codex gpt-6.1-terra low\n",
        );
        // Whatever the environment holds, no answer carries a value.
        let (status, info, text) = ask(&server, "GET", "/api/models/keys", "");
        assert_eq!(status, 200);
        let keys = info.get("keys").and_then(Value::as_array).unwrap();
        assert_eq!(keys.len(), 1, "only the model that needs one");
        assert_eq!(keys[0].str_at("name"), Some("OLLAMA_API_KEY"));
        assert_eq!(keys[0].str_at("label"), Some("Ollama Cloud"));
        if let Ok(value) = std::env::var("OLLAMA_API_KEY") {
            assert!(!text.contains(&value));
        }

        let post = |fields: &str| {
            ask(
                &server,
                "POST",
                "/api/models/key",
                &format!("{{\"token\":\"{TOKEN}\"{fields}}}"),
            )
        };
        assert_eq!(
            ask(
                &server,
                "POST",
                "/api/models/key",
                "{\"name\":\"OLLAMA_API_KEY\",\"value\":\"x\"}"
            )
            .0,
            403,
            "no token"
        );
        assert_eq!(
            post(",\"name\":\"OTHER_KEY\",\"value\":\"abc\"").0,
            400,
            "no model uses it"
        );
        assert_eq!(
            post(",\"name\":\"OLLAMA_API_KEY\",\"value\":\"two words\"").0,
            400
        );
        assert_eq!(
            post(",\"name\":\"OLLAMA_API_KEY\",\"value\":\"a\\nb=c\"").0,
            400
        );
        assert!(
            !server.dir.join(chain::CREDENTIALS_FILE).exists(),
            "nothing was written"
        );
    }

    #[test]
    fn a_secret_is_saved_beside_the_others_and_for_its_owner_alone() {
        let dir = space::init_in(&crate::newfile::scratch("ui-keys-file"), "personal").unwrap();
        let file = dir.join(chain::CREDENTIALS_FILE);
        fs::write(&file, "# mine\nOTHER=1\nexport OLLAMA_API_KEY=old\n").unwrap();
        chain::save_secret(&dir, "OLLAMA_API_KEY", "new-value").unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text, "# mine\nOTHER=1\nOLLAMA_API_KEY=new-value\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(
            chain::secret_in_file(&dir, "OLLAMA_API_KEY").as_deref(),
            Some("new-value")
        );
    }
}
