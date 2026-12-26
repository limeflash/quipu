//! The prompt reminder: `quipu remind claude|codex --space <name>`, a
//! synchronous UserPromptSubmit hook (docs/gbrain.md §5).
//!
//! Agents rarely search the memory on their own: in the 7 days before
//! 2026-12-06, 5 of 177 Claude Code sessions on the Windows PC called
//! `mem_search` at all. gbrain claims a reminder on every turn fixes this.
//! Quipu tries a narrow one first: a two-sentence hint, only in a project
//! the space has records for, and only on a prompt that sounds like earlier
//! work (why, where, how it works, what broke, still broken, what is left).
//! Everything else gets nothing, so the agent is not trained to skip the
//! line.
//!
//! It is an experiment behind a flag: `remind = on` in the space's config,
//! and the hook entry is added by hand. Each reminder appends one line
//! (time, session) to `state/reminders`, so a later count of `mem_search`
//! calls in transcripts can be split by whether a reminder came first.
//!
//! Like the capture hook it never blocks the person: a hard deadline, every
//! failure silent, exit code 0, nothing printed when in doubt.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use crate::json::{self, Value};
use crate::project;
use crate::{index::Index, space};

const DEADLINE: Duration = Duration::from_secs(1);
const MAX_PAYLOAD: u64 = 1024 * 1024;
/// Where each reminder is logged, under the space.
pub(crate) const LOG: &str = "state/reminders";

pub const TEXT: &str = "Quipu memory has records for this project. If this touches earlier work (why something was decided, what broke, where something is), call mem_search with 2-4 specific keywords before reading files.";

/// Words of a prompt that point at earlier work or at something broken,
/// matched on [`words`]: a leading space is the start of a word, a
/// trailing space its end (" где " is not in "нигде"; " ошибк" is
/// "ошибка", "ошибки"). Chosen on 5,347 real prompts of the owner (30 days
/// to 2026-12-06): they fire on 12.5%. Left out on purpose: "баг" (mostly
/// "check for bugs", an order, not a memory question) and status questions
/// about the work at hand ("готово?", "что дальше?"), which the agent can
/// answer without the memory.
const EARLIER: &[&str] = &[
    // Why, where, which.
    " почему",
    " зачем",
    " где ",
    " откуда",
    " на каком ",
    " на какой ",
    " в каком ",
    " в какой ",
    " какой сервер",
    " какой порт",
    " какой адрес",
    " какая версия",
    " какой ключ",
    " why ",
    " where ",
    " which server",
    " which port",
    " which version",
    // How something works or is set up.
    " как работает",
    " как работают",
    " как устроен",
    " как сделан",
    " как настроен",
    " как подключ",
    " как запуска",
    " как собира",
    " как деплои",
    " как задеплоить",
    " как обнов",
    " как у нас",
    " как мы ",
    " как было",
    " как зайти",
    " как войти",
    " how does",
    " how do we",
    " how did",
    " how is it",
    " how was",
    // Still broken, broken.
    " все еще",
    " все также",
    " все так же",
    " до сих пор",
    " опять",
    " снова",
    " не работа",
    " не запуска",
    " не открыва",
    " не грузит",
    " не загружа",
    " не видит",
    " не находит",
    " не показыва",
    " не подключа",
    " не сохраня",
    " не отвеча",
    " перестал",
    " сломал",
    " сломан",
    " ошибк",
    " падает",
    " упал",
    " вылета",
    " крашит",
    " зависа",
    " лагает",
    " подлагива",
    " тормозит",
    " пропал",
    " пропада",
    " ничего не происходит",
    " нажал ничего",
    " still ",
    " again",
    " broke",
    " broken",
    " not working",
    " doesn't work",
    " does not work",
    " stopped working",
    " error",
    " fail",
    " crash",
    " regression",
    // Earlier work and where it stands.
    " помнишь",
    " вспомни",
    " раньше",
    " прошл",
    " вчера",
    " решили",
    " договорились",
    " мы же ",
    " мы уже",
    " у нас уже",
    " уже есть",
    " мы делали",
    " делали ли",
    " мы используем",
    " юзаем",
    " у нас там",
    " не менял",
    " менял ли",
    " что было",
    " что случилось",
    " что сделали",
    " что осталось",
    " что не доделано",
    " что еще не",
    " дальше по плану",
    " идеи наши",
    " наши идеи",
    " на чем остановились",
    " где остановились",
    " ход работ",
    " remember",
    " earlier",
    " last time",
    " previous",
    " decided",
    " decision",
    " what happened",
    " what did we",
    " left to do",
    " status of",
];

/// A prompt as [`EARLIER`] is matched on: lower case, `ё` as `е`, words of
/// letters, digits, `'`, `-` and `_` and every `?` as a word, one space
/// between them and one at each end.
fn words(prompt: &str) -> String {
    let mut out = String::from(" ");
    let mut in_word = false;
    for c in prompt.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'ё' => 'е',
            '\u{2019}' => '\'',
            c => c,
        };
        if c.is_alphanumeric() || matches!(c, '\'' | '-' | '_') {
            out.push(c);
            in_word = true;
        } else {
            if in_word {
                out.push(' ');
                in_word = false;
            }
            if c == '?' {
                out.push_str("? ");
            }
        }
    }
    if in_word {
        out.push(' ');
    }
    out
}

/// Whether a prompt sounds like it is about earlier work.
pub fn about_earlier(prompt: &str) -> bool {
    let text = words(prompt);
    EARLIER.iter().any(|w| text.contains(w))
}

pub fn run(args: &[String]) {
    std::thread::spawn(|| {
        std::thread::sleep(DEADLINE);
        std::process::exit(0);
    });
    if let Some(answer) = remind_once(args) {
        let _ = writeln!(std::io::stdout(), "{answer}");
    }
}

fn remind_once(args: &[String]) -> Option<String> {
    // The drain's own model calls are agents too: never remind them.
    if std::env::var_os(space::INTERNAL_ENV).is_some_and(|v| v == "1") {
        return None;
    }
    // Both read `hookSpecificOutput.additionalContext`; Codex shows a
    // top-level `systemMessage` to the person only (engram v3.8.0 #2549).
    if !matches!(args.first().map(String::as_str), Some("claude" | "codex")) {
        return None;
    }
    let name = match args.get(1).map(String::as_str) {
        Some("--space") => args.get(2)?,
        _ => return None,
    };
    let dir = space::open(name)?;
    let config = space::read_config(&dir).ok()?;
    if !config.remind {
        return None;
    }
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_PAYLOAD + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() as u64 > MAX_PAYLOAD {
        return None;
    }
    let payload = json::parse(json::text_of(&raw)?).ok()?;
    remind_for(&dir, &config, &payload)
}

fn remind_for(dir: &Path, config: &space::Config, payload: &Value) -> Option<String> {
    if !about_earlier(payload.str_at("prompt")?) {
        return None;
    }
    // A refused repository gets nothing from this space, not even a hint,
    // and neither does a session that has touched one.
    let cwd = Path::new(payload.str_at("cwd")?);
    let session = payload.str_at("session_id").unwrap_or("");
    if project::fenced(cwd, &config.deny_remotes, &config.deny_paths)
        || crate::hook::session_closed(dir, session, config)
    {
        return None;
    }
    let project = project::key_for(cwd).project(config.machine_id);
    if project.is_empty() {
        return None;
    }
    if Index::open(dir)
        .ok()?
        .ask(|index| index.by_project(&project, 1))
        .ok()?
        .is_empty()
    {
        return None;
    }
    log(dir, session);
    Some(answer())
}

fn answer() -> String {
    json::to_string(&Value::Obj(vec![(
        "hookSpecificOutput".to_string(),
        Value::Obj(vec![
            (
                "hookEventName".to_string(),
                Value::Str("UserPromptSubmit".to_string()),
            ),
            (
                "additionalContext".to_string(),
                Value::Str(TEXT.to_string()),
            ),
        ]),
    )]))
}

fn log(dir: &Path, session: &str) {
    let path = dir.join(LOG);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            file,
            "{}\t{}",
            crate::time::now_secs(),
            space::safe_name(session)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_prompts_about_earlier_work_are_reminded() {
        // Real prompts of the owner (shortened).
        for p in [
            "why does the drain skip this session?",
            "Где у нас лежит конфиг?",
            "где траст таннел",
            "а шаг 5 где",
            "на каком сервер стоит jackett?",
            "как работает",
            "бро все также )",
            "всё ещё немного подлагивает",
            "сайт не грузит",
            "нажал ничего",
            "а мы используем уже как память агентов везде?",
            "что там дальше по плану бро?",
            "что еще не доделано",
            "the build failed on Windows",
        ] {
            assert!(about_earlier(p), "{p}");
        }
        for p in [
            "да ок",
            "add a test for the parser",
            "сделай коммит",
            "нигде не нужно",
            "проверь на баги и уязвимости",
            "готово?",
        ] {
            assert!(!about_earlier(p), "{p}");
        }
    }

    #[test]
    fn a_marked_session_gets_no_hint() {
        let base = crate::newfile::scratch("remind-denied");
        let dir = space::init_in(&base.join("home"), "personal").unwrap();
        let repo = base.join("mine");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:me/mine.git\n",
        )
        .unwrap();
        let record = crate::record::Version {
            id: 1,
            hlc: 1,
            machine: 1,
            kind: "decision".into(),
            project: "github.com/me/mine".into(),
            title: "t".into(),
            ..Default::default()
        };
        crate::log::append(&dir, 1, &[record]).unwrap();
        let file = dir.join(space::CONFIG_FILE);
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str(&format!("deny_paths = {}\n", base.join("work").display()));
        std::fs::write(&file, text).unwrap();
        let config = space::read_config(&dir).unwrap();
        let payload = |session: &str| {
            Value::Obj(vec![
                ("session_id".into(), Value::Str(session.into())),
                (
                    "cwd".into(),
                    Value::Str(repo.to_string_lossy().into_owned()),
                ),
                ("prompt".into(), Value::Str("why did it break?".into())),
            ])
        };
        let denied = dir.join(crate::hook::DENIED_DIR);
        std::fs::create_dir_all(&denied).unwrap();
        std::fs::write(denied.join("marked"), "").unwrap();
        assert!(remind_for(&dir, &config, &payload("clean")).is_some());
        assert_eq!(remind_for(&dir, &config, &payload("marked")), None);
        // A damaged file of the index takes no hint away.
        for n in 2..=5 {
            let more = crate::record::Version {
                id: n,
                hlc: n as u64,
                ..Default::default()
            };
            crate::log::append(&dir, 1, &[more]).unwrap();
        }
        Index::open(&dir).unwrap().maintain().unwrap();
        assert_eq!(Index::open(&dir).unwrap().shape().0, 1, "there is a file");
        crate::index::damage_runs(&dir);
        assert!(remind_for(&dir, &config, &payload("clean")).is_some());
    }

    #[test]
    fn the_answer_is_additional_context_for_the_prompt() {
        let v = json::parse(&answer()).unwrap();
        let out = v.get("hookSpecificOutput").unwrap();
        assert_eq!(out.str_at("hookEventName"), Some("UserPromptSubmit"));
        assert_eq!(out.str_at("additionalContext"), Some(TEXT));
    }
}
