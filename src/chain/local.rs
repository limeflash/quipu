//! A model that Ollama runs on this machine: `backend = ollama-local <model>`.
//!
//! It is spoken to at one fixed address of this machine, without a key and
//! past any proxy, and never when Ollama would pass the text on to its
//! cloud. Room for the prompt (`num_ctx`) comes in a few sizes, because
//! Ollama loads the model again whenever the size changes, and a prompt
//! that does not fit is an error, never cut.

use super::*;

/// Where Ollama listens. In tests nobody does: they start a server of their
/// own.
const ADDRESS: &str = if cfg!(test) {
    "http://127.0.0.1:9"
} else {
    "http://127.0.0.1:11434"
};
pub const KIND: &str = "ollama-local";
/// The longest that a line may let one request take, in seconds.
const MAX_TIMEOUT: u64 = 600;
/// Questions about a model, which need no model to be loaded.
const ASK_TIMEOUT: Duration = Duration::from_secs(10);
/// The sizes of `num_ctx`, in tokens.
const SIZES: [u64; 3] = [8_192, 16_384, 32_768];
/// The longest answer, in tokens; its room is part of `num_ctx`.
const ANSWER: u64 = 4_096;
/// For the size to begin with, a token is taken to be this many bytes. Where
/// it is fewer, Ollama refuses the prompt and the next size is tried.
const BYTES_PER_TOKEN: u64 = 3;

/// What `quipu status` says beside a local model that writes full records.
pub const LESS_EXACT: &str = "a model on this machine writes the records: full records from local models were found less exact than those of larger ones";

pub struct Local {
    name: String,
    model: String,
    think: bool,
    timeout: Duration,
    address: String,
    scratch: PathBuf,
}

/// Whether Ollama runs a model of this name in its cloud.
fn cloud_name(model: &str) -> bool {
    model.ends_with("-cloud") || model.ends_with(":cloud")
}

/// Whether Ollama says of a model that another machine runs it. A copy of a
/// cloud model can have any name.
fn runs_elsewhere(about: &Value) -> bool {
    ["remote_host", "remote_model"]
        .iter()
        .any(|key| about.str_at(key).is_some_and(|v| !v.is_empty()))
}

impl Local {
    /// Reads the words of a config line after the model.
    pub(super) fn new(model: &str, options: &[&str], space_dir: &Path) -> Result<Local, String> {
        let name = format!("{KIND}:{model}");
        if cloud_name(model) {
            return Err(format!(
                "{name}: Ollama passes this model's text on to its cloud, backend skipped"
            ));
        }
        if options.iter().any(|w| w.starts_with("url=")) {
            return Err(format!(
                "{name}: it is asked at {ADDRESS} only, url= is not taken, backend skipped"
            ));
        }
        let timeout = match options.iter().find_map(|w| w.strip_prefix("timeout=")) {
            None => CALL_TIMEOUT,
            Some(n) => match n.parse() {
                Ok(n) if (1..=MAX_TIMEOUT).contains(&n) => Duration::from_secs(n),
                _ => {
                    return Err(format!(
                        "{name}: timeout= is 1 to {MAX_TIMEOUT} seconds, backend skipped"
                    ));
                }
            },
        };
        Ok(Local {
            name,
            model: model.to_string(),
            think: options.contains(&"think"),
            timeout,
            address: ADDRESS.to_string(),
            scratch: space_dir.join("state/scratch"),
        })
    }

    fn post(
        &self,
        path: &str,
        body: &Value,
        late: Class,
        wait: Duration,
    ) -> Result<Value, Failure> {
        let line = Line {
            // A proxy of the environment would carry the text elsewhere.
            args: &["--proto", "=http", "--noproxy", "*"],
            timeout: wait,
            late,
        };
        let url = format!("{}{path}", self.address);
        send(&line, &url, "", body, &self.scratch).map_err(|failure| match failure.class {
            // There is no key to be wrong here.
            Class::Auth => Failure {
                class: Class::Transient,
                ..failure
            },
            Class::Refused if failure.message.contains("context") => Failure {
                class: Class::TooMuch,
                ..failure
            },
            _ => failure,
        })
    }

    /// The most tokens the model can take at once. An error when the model
    /// is not run here, or when it is not Ollama that answers: then nothing
    /// of the session has been sent.
    fn room(&self) -> Result<u64, Failure> {
        let ask = Value::Obj(vec![("model".into(), Value::Str(self.model.clone()))]);
        let about = self.post("/api/show", &ask, Class::Transient, ASK_TIMEOUT)?;
        if runs_elsewhere(&about) {
            return Err(Failure::new(
                Class::Retired,
                "Ollama passes this model's text on to its cloud",
            ));
        }
        let Some(Value::Obj(facts)) = about.get("model_info") else {
            return Err(Failure::new(
                Class::Transient,
                format!("what answers at {} is not Ollama", self.address),
            ));
        };
        let own = facts.iter().find_map(|(key, value)| match value {
            Value::Num(n) if key.ends_with(".context_length") => Some(*n as u64),
            _ => None,
        });
        Ok(own.unwrap_or(u64::MAX))
    }

    /// One request with room for `size` tokens.
    fn chat(&self, system: &str, user: &str, size: u64) -> Result<Reply, Failure> {
        let body = Value::Obj(vec![
            ("model".into(), Value::Str(self.model.clone())),
            (
                "messages".into(),
                Value::Arr(vec![message("system", system), message("user", user)]),
            ),
            ("stream".into(), Value::Bool(false)),
            ("think".into(), Value::Bool(self.think)),
            // Neither the prompt nor its beginning is dropped for want of
            // room.
            ("truncate".into(), Value::Bool(false)),
            ("shift".into(), Value::Bool(false)),
            (
                "options".into(),
                Value::Obj(vec![
                    ("temperature".into(), Value::Num(0.2)),
                    ("num_predict".into(), Value::Num(ANSWER as f64)),
                    ("num_ctx".into(), Value::Num(size as f64)),
                ]),
            ),
        ]);
        let answer = self.post("/api/chat", &body, Class::TooMuch, self.timeout)?;
        let reply = ollama_reply(&answer)?;
        // An Ollama that does not know `truncate` cuts without a word, and
        // then the room is full.
        if reply.input_tokens + reply.output_tokens >= size {
            return Err(no_room(size));
        }
        Ok(reply)
    }
}

fn no_room(size: u64) -> Failure {
    Failure::new(
        Class::TooMuch,
        format!("the request does not fit into the context of {size} tokens"),
    )
}

impl Backend for Local {
    fn name(&self) -> &str {
        &self.name
    }

    fn provider(&self) -> &str {
        KIND
    }

    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure> {
        let most = self.room()?;
        let need = (system.len() + user.len()) as u64 / BYTES_PER_TOKEN + ANSWER;
        // A model with less room than the largest size gets all it has.
        let mut sizes: Vec<u64> = SIZES.iter().map(|size| (*size).min(most)).collect();
        sizes.dedup();
        let started = Instant::now();
        let mut last = no_room(sizes[sizes.len() - 1]);
        for size in sizes.into_iter().filter(|size| *size >= need) {
            match self.chat(system, user, size) {
                // A time-out is not cured by more room.
                Err(failure)
                    if failure.class == Class::TooMuch && started.elapsed() < self.timeout =>
                {
                    last = failure;
                }
                done => return done,
            }
        }
        Err(last)
    }
}

/// The models that Ollama holds on this machine and runs here, or `None`
/// when it does not answer.
pub fn models() -> Option<Vec<String>> {
    let mut curl = Command::new("curl");
    curl.args(["-q", "-sS", "--proto", "=http", "--noproxy", "*"])
        .args(["--max-time", "3"])
        .arg(format!("{ADDRESS}/api/tags"));
    let (code, out, _) = run(curl, b"", ASK_TIMEOUT).ok()?;
    (code == Some(0)).then(|| held_here(&json::parse(&out).ok()?))?
}

fn held_here(list: &Value) -> Option<Vec<String>> {
    let models = list.get("models")?.as_array()?;
    let here = models.iter().filter(|m| !runs_elsewhere(m));
    Some(
        here.filter_map(|m| m.str_at("name"))
            .filter(|name| !cloud_name(name))
            .map(str::to_string)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const HERE: &str = r#"{"model_info":{"acme.context_length":20000}}"#;

    type Requests = Arc<Mutex<Vec<(String, Value)>>>;

    /// A server that gives `answers` in order, and the requests it got: the
    /// path and the headers, then the body. An answer with no status is
    /// never given.
    fn ollama(answers: &[(&str, &str)]) -> (Local, Requests) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&got);
        let answers: Vec<(String, String)> = answers
            .iter()
            .map(|(status, body)| (status.to_string(), body.to_string()))
            .collect();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for (status, body) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    assert!(reader.read_line(&mut head).unwrap() > 0);
                }
                let length = head
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                // A long body is sent only once the server agrees to it.
                if head.contains("100-continue") {
                    let go_on = b"HTTP/1.1 100 Continue\r\n\r\n";
                    reader.get_mut().write_all(go_on).unwrap();
                }
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                let sent = json::parse(&String::from_utf8(sent).unwrap()).unwrap();
                seen.lock().unwrap().push((head, sent));
                if !status.is_empty() {
                    let reply = format!(
                        "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    reader.get_mut().write_all(reply.as_bytes()).unwrap();
                }
                held.push(reader);
            }
            // What was not answered stays open.
            std::mem::forget(held);
        });
        let space = crate::newfile::scratch("ollama-local");
        let mut local = Local::new("acme:8b", &["timeout=2"], &space).unwrap();
        local.address = address;
        (local, got)
    }

    fn answer(prompt: u64) -> String {
        format!(
            r#"{{"message":{{"content":"hello"}},"prompt_eval_count":{prompt},"eval_count":5}}"#
        )
    }

    fn sizes(got: &Mutex<Vec<(String, Value)>>) -> Vec<u64> {
        let got = got.lock().unwrap();
        got.iter()
            .filter_map(|(_, body)| body.get("options")?.num_at("num_ctx"))
            .collect()
    }

    #[test]
    fn a_local_model_is_asked_without_a_key_and_with_room_for_the_request() {
        let (local, got) = ollama(&[("200", HERE), ("200", &answer(50))]);
        let reply = local.call("s", "u").unwrap();
        assert_eq!((reply.text.as_str(), reply.input_tokens), ("hello", 50));
        assert_eq!(sizes(&got), [SIZES[0]]);
        let got = got.lock().unwrap();
        assert!(got[0].0.starts_with("POST /api/show ") && got[1].0.starts_with("POST /api/chat "));
        assert!(got.iter().all(|(head, _)| !head.contains("Authorization")));
        assert_eq!(got[1].1.get("truncate"), Some(&Value::Bool(false)));
        assert_eq!(got[0].1.str_at("model"), Some("acme:8b"));
    }

    #[test]
    fn a_request_that_does_not_fit_gets_more_room_and_is_never_cut() {
        // Refused, then cut without a word by an Ollama that fills the room.
        let (full, all) = (answer(SIZES[1]), answer(20_000));
        let refused = r#"{"error":"the input exceeds the context length"}"#;
        let answers = [
            ("200", HERE),
            ("400", refused),
            ("200", &full),
            ("200", &all),
        ];
        let (local, got) = ollama(&answers);
        let failure = local.call("s", "u").err().unwrap();
        // The last size is all that this model has.
        assert_eq!(sizes(&got), [SIZES[0], SIZES[1], 20_000]);
        assert_eq!(failure.class, Class::TooMuch, "{}", failure.message);

        let (local, got) = ollama(&[("200", HERE)]);
        let long = "acme ".repeat(20_000);
        let failure = local.call("s", &long).err().unwrap();
        assert_eq!(failure.class, Class::TooMuch, "{}", failure.message);
        assert_eq!(sizes(&got), [0; 0], "nothing was sent");
    }

    #[test]
    fn a_time_out_is_told_from_a_server_that_is_not_there() {
        let (local, got) = ollama(&[("200", HERE), ("", "")]);
        assert_eq!(local.call("s", "u").err().unwrap().class, Class::TooMuch);
        assert_eq!(sizes(&got).len(), 1);
        let (mut local, _) = ollama(&[]);
        local.address = ADDRESS.to_string();
        assert_eq!(local.call("s", "u").err().unwrap().class, Class::Transient);
    }

    #[test]
    fn nothing_is_sent_to_a_model_that_runs_elsewhere_or_to_another_program() {
        let cloud = r#"{"model_info":{},"remote_host":"https://ollama.com:443"}"#;
        for (about, class) in [(cloud, Class::Retired), ("{}", Class::Transient)] {
            let (local, got) = ollama(&[("200", about)]);
            assert_eq!(local.call("s", "u").err().unwrap().class, class);
            assert_eq!(got.lock().unwrap().len(), 1);
        }
        let list = r#"{"models":[{"name":"acme:8b"},{"name":"big:cloud"},{"name":"mine","remote_model":"big"}]}"#;
        let here = held_here(&json::parse(list).unwrap());
        assert_eq!(here, Some(vec!["acme:8b".to_string()]));
    }

    #[test]
    fn a_line_that_leaves_this_machine_or_waits_too_long_is_refused() {
        let space = Path::new("/nowhere");
        for (model, option) in [
            ("big:120b-cloud", "think"),
            ("big:cloud", "think"),
            ("acme", "url=http://127.0.0.1:11434"),
            ("acme", "timeout=601"),
            ("acme", "timeout=0"),
            ("acme", "timeout=long"),
        ] {
            let line = format!("{KIND} {model} {option}");
            let (chain, problems) = from_config(&[line], space);
            assert!(chain.is_empty() && problems.len() == 1, "{model} {option}");
        }
        let line = format!("{KIND} acme:8b timeout=600");
        let (chain, problems) = from_config(&[line], space);
        assert!(!chain.is_empty() && problems.is_empty(), "{problems:?}");
    }
}
