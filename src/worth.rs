//! A second opinion on a finished record (docs/DESIGN.md §12.9).
//!
//! The writer justifies whatever it wrote; a model asked only "is this worth
//! keeping" sees more. The opinion comes from a decision model: it is given
//! a text and a question with fixed options and returns a probability for
//! each, never text. A record it doubts is marked `weak`, not dropped: on
//! the frozen set the best of seven such models was right about two noise
//! records in five and wrong about one useful record in twenty, and one
//! question in ten is answered only by records it doubts.
//!
//! It is off unless the space's config names it, and it is one more place a
//! record's text is sent to. A work space leaves the line out.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::chain;
use crate::json::{self, Value};
use crate::record::Version;

/// One request must not hold a drain up: a record that gets no opinion in
/// this time is simply not marked.
const TIMEOUT: Duration = Duration::from_secs(30);
/// A record longer than this is cut; the models take far more, the price is
/// by the token.
const MAX_CHARS: usize = 6000;

/// The services that speak the decision schema (`state` and typed
/// `questions` in, a probability per option out): name, URL and the name of
/// the secret that holds the key.
const SERVICES: [(&str, &str, &str); 2] = [
    (
        "openrouter",
        "https://openrouter.ai/api/alpha/decisions",
        "OPENROUTER_API_KEY",
    ),
    (
        "liquid",
        "https://api.liquid.ai/decisions/v1/systemone",
        "LIQUID_API_KEY",
    ),
];

/// The wording measured in DESIGN.md §12.9: the audit's own rule, two
/// options.
const INSTRUCTIONS: &str = "You audit one record written by an automatic memory for a coding agent. Be strict; when unsure between useful and noise, choose noise.";
const USEFUL: &str = "A later session in this project would be helped by it: a decision with its reason, a bug's cause and fix, a configuration, build or deployment fact, a gotcha, a convention";
const NOISE: &str = "A status snapshot (tests pass, a count, a measurement, something still open), something obvious from the code, a trivial or causeless change, a retelling of a document that is in the repository anyway, a fact about another project, or a record that cannot be understood on its own";

/// What the model said about one record.
pub struct Opinion {
    /// The probability it gave to "useful".
    pub useful: f32,
    pub input_tokens: u64,
}

/// Asks about one text; why not, when no opinion could be had.
type Ask = Box<dyn Fn(&str) -> Result<Opinion, String>>;

pub struct Judge {
    pub name: String,
    /// A record is doubted when "useful" gets less than this.
    threshold: f32,
    ask: Ask,
}

impl Judge {
    /// Whether the record is doubted, with the opinion behind it; `None`
    /// when there is no opinion, which leaves the record as it is.
    pub fn doubts(&self, record: &Version) -> Option<(bool, Opinion)> {
        self.try_doubts(record).ok()
    }

    /// Like [`Judge::doubts`], saying why when there is no opinion: what the
    /// service answered (its own words) or what went wrong on the way.
    pub fn try_doubts(&self, record: &Version) -> Result<(bool, Opinion), String> {
        self.doubts_text(&text(record))
    }

    /// Whether the first option got less than the threshold for any text.
    pub fn doubts_text(&self, text: &str) -> Result<(bool, Opinion), String> {
        let text: String = text.chars().take(MAX_CHARS).collect();
        let opinion = (self.ask)(&text)?;
        Ok((opinion.useful < self.threshold, opinion))
    }

    #[cfg(test)]
    pub fn scripted(threshold: f32, ask: impl Fn(&str) -> Option<f32> + 'static) -> Judge {
        Judge {
            name: "scripted".into(),
            threshold,
            ask: Box::new(move |text| {
                ask(text)
                    .map(|useful| Opinion {
                        useful,
                        input_tokens: 10,
                    })
                    .ok_or_else(|| "no opinion".to_string())
            }),
        }
    }
}

/// A record as a model is shown it.
pub fn text(record: &Version) -> String {
    let mut out = format!("({}) {}\n{}", record.kind, record.title, record.what);
    for (label, text) in [
        ("Why", &record.why),
        ("Where", &record.place),
        ("Learned", &record.learned),
        ("Ends when", &record.ends_when),
    ] {
        if !text.is_empty() {
            out.push_str(&format!("\n{label}: {text}"));
        }
    }
    out
}

/// The judge a config line names: `second_opinion = <service> <model>
/// <threshold>`, e.g. `openrouter nace-ai/drex-max 0.48`. An empty line is no
/// judge; a line that cannot be used is an error to show, never a guess.
pub fn from_config(line: &str, space_dir: &Path) -> Result<Option<Judge>, String> {
    from_config_with(line, space_dir, &|name| chain::secret(space_dir, name))
}

/// The name of the secret a service needs.
pub fn service_secret(service: &str) -> Option<&'static str> {
    SERVICES
        .iter()
        .find(|(name, ..)| *name == service)
        .map(|(.., secret)| *secret)
}

/// The services a second opinion can come from.
pub fn service_names() -> Vec<&'static str> {
    SERVICES.iter().map(|(name, ..)| *name).collect()
}

/// Like [`from_config`], with the secrets looked up by `lookup`: how a key
/// that has not been saved yet is tried before it is.
pub fn from_config_with(
    line: &str,
    space_dir: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Judge>, String> {
    judge("second_opinion", &WORTH, line, space_dir, lookup)
}

/// The check on records about the user a config line names: `user_check =
/// <service> <model> <threshold>`, the same shape as `second_opinion`. A
/// record about the user is let in only if "rule" gets at least the
/// threshold. Measured on 98 unseen cases (eval said, 2026-12-04):
/// perplexity/pplx-decider-v1.3 ranks every clear rule above every clear
/// one-task request.
pub fn user_check_from_config(line: &str, space_dir: &Path) -> Result<Option<Judge>, String> {
    judge("user_check", &SAID, line, space_dir, &|name| {
        chain::secret(space_dir, name)
    })
}

fn judge(
    key_name: &str,
    question: &'static Question<'static>,
    line: &str,
    space_dir: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Judge>, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.is_empty() {
        return Ok(None);
    }
    let [service, model, threshold] = words[..] else {
        return Err(format!(
            "{key_name} needs a service, a model and a threshold, not {line:?}"
        ));
    };
    let Some((_, url, secret)) = SERVICES.iter().find(|(name, _, _)| *name == service) else {
        return Err(format!("{key_name}: unknown service {service:?}"));
    };
    let threshold: f32 = threshold
        .parse()
        .ok()
        .filter(|t| (0.0..=1.0).contains(t))
        .ok_or_else(|| format!("{key_name}: {threshold:?} is not a threshold from 0 to 1"))?;
    let key = lookup(secret).ok_or_else(|| format!("{key_name}: no {secret} for {service}"))?;
    let (url, model, scratch, space) = (
        (*url).to_string(),
        model.to_string(),
        space_dir.join("state/scratch"),
        space_dir.to_path_buf(),
    );
    // What the service says about the key is kept, so the page can say the
    // second opinion is paused and why (docs/DESIGN.md §9.4).
    let access_name = key_name.to_string();
    Ok(Some(Judge {
        name: format!("{service}:{model}"),
        threshold,
        ask: Box::new(move |text| {
            let answer = ask(&url, &key, &model, &scratch, text, question);
            match &answer {
                Ok(_) => crate::access::clear(&space, &access_name),
                Err(why) if crate::access::refused(why) => crate::access::record(
                    &space,
                    &access_name,
                    crate::access::Lock::Key,
                    why,
                    crate::access::Source::Call,
                    crate::time::now_secs(),
                ),
                Err(_) => {}
            }
            answer
        }),
    }))
}

/// One two-way question of the decision schema: its instructions, and each
/// option's name and meaning. The probability read back is the first's.
pub struct Question<'a> {
    pub instructions: &'a str,
    pub options: [(&'a str, &'a str); 2],
}

const WORTH: Question = Question {
    instructions: INSTRUCTIONS,
    options: [("useful", USEFUL), ("noise", NOISE)],
};

/// Whether a statement about the user belongs in every project's memory,
/// asked of the user's own words (`drain::checks::said_message`).
pub const SAID: Question = Question {
    instructions: "Below is what a user wrote to a coding agent, then one statement about that user. Decide whether the statement belongs in a memory that every coding agent of theirs reads in every project. Judge by the user's words, not by how the statement generalizes them. Be strict; when unsure, choose not.",
    options: [
        (
            "rule",
            "The user's own words state it, and it lasts beyond the task at hand: a standing rule for how they want work done (always, never, from now on, a tool or model chosen for a kind of work), or a fact they state about themselves that will still be true in a few months",
        ),
        (
            "not",
            "The user's words do not state it (it is only implied or plausible), or it is a request about this one task: build or fix this, use this branch, delete this, do this work carefully or check it for bugs",
        ),
    ],
};

fn request(model: &str, text: &str, question: &Question) -> Value {
    let s = |text: &str| Value::Str(text.to_string());
    Value::Obj(vec![
        ("model".into(), s(model)),
        ("state".into(), s(text)),
        (
            "questions".into(),
            Value::Obj(vec![(
                "worth".into(),
                Value::Obj(vec![
                    ("type".into(), s("choice")),
                    ("instructions".into(), s(question.instructions)),
                    (
                        "criteria".into(),
                        Value::Obj(
                            question
                                .options
                                .iter()
                                .map(|(name, meaning)| (name.to_string(), s(meaning)))
                                .collect(),
                        ),
                    ),
                ]),
            )]),
        ),
    ])
}

/// The probability of the question's first option in a reply, and what the
/// request cost.
fn opinion(reply: &str, first: &str) -> Option<Opinion> {
    let reply = json::parse(reply).ok()?;
    let useful = match reply
        .get("answers")?
        .get("worth")?
        .get("probabilities")?
        .get(first)?
    {
        Value::Num(p) if (0.0..=1.0).contains(p) => *p as f32,
        _ => return None,
    };
    Some(Opinion {
        useful,
        input_tokens: reply
            .get("usage")
            .and_then(|u| u.num_at("input_tokens"))
            .unwrap_or(0),
    })
}

/// Asks a decision model one question about `text` with the key a space
/// holds: the probability of the question's first option. For the eval
/// harness, which tries these models on other questions than the audit.
pub fn choose(
    service: &str,
    model: &str,
    space_dir: &Path,
    question: &Question,
    text: &str,
) -> Result<Opinion, String> {
    let Some((_, url, secret)) = SERVICES.iter().find(|(name, ..)| *name == service) else {
        return Err(format!("unknown decision service {service:?}"));
    };
    let key = chain::secret(space_dir, secret).ok_or_else(|| format!("no {secret}"))?;
    ask(
        url,
        &key,
        model,
        &space_dir.join("state/scratch"),
        text,
        question,
    )
}

fn ask(
    url: &str,
    key: &str,
    model: &str,
    scratch: &Path,
    text: &str,
    question: &Question,
) -> Result<Opinion, String> {
    // As for a model call: the body through a private file and the key
    // through stdin, so neither is in the process list.
    fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    let file: PathBuf = scratch.join(format!(
        "opinion-{}-{:x}.json",
        std::process::id(),
        crate::time::random_u64()
    ));
    crate::newfile::write_private(&file, &json::to_string(&request(model, text, question)))
        .map_err(|e| e.to_string())?;
    let mut curl = Command::new("curl");
    curl.args([
        "-q",
        "-sS",
        "--proto",
        "=https",
        "--max-time",
        &TIMEOUT.as_secs().to_string(),
        "-K",
        "-",
        "-H",
        "Content-Type: application/json",
        "--data-binary",
    ])
    .arg(format!("@{}", file.display()))
    .arg(url);
    let config = format!(
        "header = \"Authorization: Bearer {}\"\n",
        key.replace(['"', '\\', '\n'], "")
    );
    let result = chain::run(curl, config.as_bytes(), TIMEOUT + Duration::from_secs(5));
    let _ = fs::remove_file(&file);
    match result {
        Ok((Some(0), out, _)) => opinion(&out, question.options[0].0).ok_or_else(|| why_not(&out)),
        Ok((_, _, err)) => Err(format!(
            "curl: {}",
            err.trim().lines().last().unwrap_or("failed")
        )),
        Err(e) => Err(e.to_string()),
    }
}

/// What a service said when it gave no opinion: its error message and code
/// when it has them, else that the reply could not be read.
fn why_not(reply: &str) -> String {
    json::parse(reply)
        .ok()
        .and_then(|v| {
            let e = v.get("error")?;
            let message = e.str_at("message").or_else(|| e.as_str())?;
            Some(match e.num_at("code") {
                Some(code) => format!("{message} ({code})"),
                None => message.to_string(),
            })
        })
        .unwrap_or_else(|| "the reply could not be read".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_gives_the_probability_of_useful_and_anything_else_gives_none() {
        let reply = r#"{"model":"m","answers":{"worth":{"type":"choice","choice":"noise","probabilities":{"useful":0.25,"noise":0.75},"confidence":0.5}},"usage":{"input_tokens":636,"output_tokens":0}}"#;
        let got = opinion(reply, "useful").unwrap();
        assert_eq!((got.useful, got.input_tokens), (0.25, 636));
        for bad in [
            "",
            r#"{"error":{"message":"Model does not exist","code":400}}"#,
            r#"{"answers":{"worth":{"probabilities":{"useful":"high"}}}}"#,
            r#"{"answers":{"worth":{"probabilities":{"useful":7}}}}"#,
        ] {
            assert!(opinion(bad, "useful").is_none(), "{bad}");
        }
    }

    #[test]
    fn a_record_is_doubted_below_the_threshold_and_left_alone_without_an_opinion() {
        let record = Version {
            kind: "discovery".into(),
            title: "CPU at 17%".into(),
            what: "The router CPU stayed at 17% during a download.".into(),
            ..Version::default()
        };
        let low = Judge::scripted(0.5, |text| {
            assert!(text.starts_with("(discovery) CPU at 17%\n"));
            Some(0.2)
        });
        assert!(low.doubts(&record).unwrap().0);
        assert!(
            !Judge::scripted(0.5, |_| Some(0.9))
                .doubts(&record)
                .unwrap()
                .0
        );
        assert!(Judge::scripted(0.5, |_| None).doubts(&record).is_none());
    }

    #[test]
    fn a_config_line_that_cannot_be_used_is_an_error_and_an_empty_one_is_no_judge() {
        let nowhere = Path::new("/nowhere");
        assert!(from_config("", nowhere).unwrap().is_none());
        for bad in [
            "openrouter nace-ai/drex-max",
            "elsewhere some-model 0.5",
            "openrouter nace-ai/drex-max much",
            "openrouter nace-ai/drex-max 1.5",
        ] {
            assert!(from_config(bad, nowhere).is_err(), "{bad}");
        }
    }
}
