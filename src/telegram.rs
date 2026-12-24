//! The owner's bot: what it keeps, how a phone is connected to it and what
//! the page is told (docs/DESIGN.md §10.5). The queue and the message are in
//! `telegram/queue.rs`, what a button or a command does in
//! `telegram/press.rs`, the process in `telegram/process.rs`.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::json::{self, Value};
use crate::time;

mod press;
mod process;
mod queue;
#[cfg(test)]
pub(crate) mod tests;
mod texts;

pub(crate) use process::{run, start_if_connected};
pub(crate) use queue::{Reason, has_queue, queue, wanted};

/// How long a code is good, and after the right one, how long the click that
/// confirms its sender may wait.
const CODE_SECS: u64 = 600;
const WRONG_CODES: u64 = 20;
/// Telegram numbers updates anew after a week without one, and keeps none
/// longer than a day: an older offset is worth nothing and could hide all.
const OFFSET_SECS: u64 = 6 * 86_400;
const CALL_TIME: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default, PartialEq)]
struct Person {
    id: i64,
    name: String,
    username: String,
    language: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Pairing {
    code: String,
    expires: u64,
    wrong: u64,
    person: Option<Person>,
}

impl Pairing {
    /// Whether a code can still be sent, or its sender confirmed.
    fn alive(&self, now: u64) -> bool {
        now < self.expires && (self.person.is_some() || !self.code.is_empty())
    }
}

/// `telegram.json`. Never `Debug`: it holds the key.
#[derive(Clone, Default, PartialEq)]
struct State {
    key: String,
    bot: String,
    install: String,
    owner: Option<Person>,
    connected_at: u64,
    notify: bool,
    paused_until: u64,
    offset: i64,
    offset_at: u64,
    /// When other text of the owner's was last answered.
    helped_at: u64,
    pairing: Option<Pairing>,
}

impl State {
    /// Whether there is anything for the process to listen for.
    fn live(&self, now: u64) -> bool {
        self.owner.is_some() || self.pairing.as_ref().is_some_and(|p| p.alive(now))
    }
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn string(s: &str) -> Value {
    Value::Str(s.to_owned())
}
fn number(n: u64) -> Value {
    Value::Raw(n.to_string())
}
fn integer(n: i64) -> Value {
    Value::Raw(n.to_string())
}
fn num(v: &Value, k: &str) -> Option<u64> {
    match v.get(k)? {
        Value::Raw(s) => s.parse().ok(),
        Value::Num(n) if *n >= 0.0 && *n <= u64::MAX as f64 && n.fract() == 0.0 => Some(*n as u64),
        _ => None,
    }
}
fn signed(v: &Value, k: &str) -> Option<i64> {
    match v.get(k)? {
        Value::Raw(s) => s.parse().ok(),
        Value::Num(n) if *n >= i64::MIN as f64 && *n <= i64::MAX as f64 && n.fract() == 0.0 => {
            Some(*n as i64)
        }
        _ => None,
    }
}
fn flag(v: &Value, k: &str) -> Option<bool> {
    match v.get(k)? {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}
fn read_json(path: &Path) -> Option<Value> {
    json::parse_keeping_numbers(&fs::read_to_string(path).ok()?).ok()
}

fn person_value(p: &Person) -> Value {
    object(vec![
        ("id", integer(p.id)),
        ("name", string(&p.name)),
        ("username", string(&p.username)),
        ("language", string(&p.language)),
    ])
}
fn read_person(v: &Value) -> Option<Person> {
    Some(Person {
        id: signed(v, "id")?,
        name: v.str_at("name")?.into(),
        username: v.str_at("username")?.into(),
        language: v.str_at("language")?.into(),
    })
}
impl State {
    fn value(&self) -> Value {
        object(vec![
            ("key", string(&self.key)),
            ("bot", string(&self.bot)),
            ("install", string(&self.install)),
            (
                "owner",
                self.owner.as_ref().map_or(Value::Null, person_value),
            ),
            ("connected_at", number(self.connected_at)),
            ("notify", Value::Bool(self.notify)),
            ("paused_until", number(self.paused_until)),
            ("offset", integer(self.offset)),
            ("offset_at", number(self.offset_at)),
            ("helped_at", number(self.helped_at)),
            (
                "pairing",
                self.pairing.as_ref().map_or(Value::Null, |p| {
                    object(vec![
                        ("code", string(&p.code)),
                        ("expires", number(p.expires)),
                        ("wrong", number(p.wrong)),
                        (
                            "person",
                            p.person.as_ref().map_or(Value::Null, person_value),
                        ),
                    ])
                }),
            ),
        ])
    }
    fn parse(v: &Value) -> Option<Self> {
        let owner = match v.get("owner")? {
            Value::Null => None,
            p => Some(read_person(p)?),
        };
        let pairing = match v.get("pairing")? {
            Value::Null => None,
            p => Some(Pairing {
                code: p.str_at("code")?.into(),
                expires: num(p, "expires")?,
                wrong: num(p, "wrong")?,
                person: match p.get("person")? {
                    Value::Null => None,
                    person => Some(read_person(person)?),
                },
            }),
        };
        Some(Self {
            key: v.str_at("key")?.into(),
            bot: v.str_at("bot")?.into(),
            install: v.str_at("install")?.into(),
            owner,
            connected_at: num(v, "connected_at")?,
            notify: flag(v, "notify")?,
            paused_until: num(v, "paused_until")?,
            offset: signed(v, "offset")?,
            offset_at: num(v, "offset_at")?,
            helped_at: num(v, "helped_at")?,
            pairing,
        })
    }
}

/// The folder of what waits and what was answered.
fn folder(dir: &Path) -> PathBuf {
    dir.join("state").join("telegram")
}

/// A corrupt or unreadable file is "not connected".
fn load(dir: &Path) -> Option<State> {
    State::parse(&read_json(&dir.join("telegram.json"))?)
}

// All readers that also write hold this lock from their read through replacement.
fn lock(dir: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(dir.join("telegram.lock"))?;
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "telegram settings are busy",
                ));
            }
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// Changes `telegram.json` under its lock. `None` from `f` leaves the file as
/// it is: only [`disconnect`] removes it.
fn change<T>(
    dir: &Path,
    f: impl FnOnce(Option<State>) -> io::Result<(Option<State>, T)>,
) -> io::Result<T> {
    let _lock = lock(dir)?;
    let (state, result) = f(load(dir))?;
    if let Some(state) = state {
        save(dir, &state)?;
    }
    Ok(result)
}

fn save(dir: &Path, state: &State) -> io::Result<()> {
    crate::newfile::replace_private(&dir.join("telegram.json"), &json::to_string(&state.value()))
}

/// Replaces a file under `state/telegram`.
fn keep(dir: &Path, name: &str, value: &Value) -> io::Result<()> {
    let folder = folder(dir);
    fs::create_dir_all(&folder)?;
    crate::newfile::replace_private(&folder.join(name), &json::to_string(value))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Trouble {
    Network,
    Key,
    Used,
    RateLimit(u64),
    Other,
}

impl Trouble {
    /// The word the page is given.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Trouble::Key => "key",
            Trouble::Used => "used",
            Trouble::Network | Trouble::RateLimit(_) | Trouble::Other => "network",
        }
    }
}

pub(crate) trait Api {
    fn call(&mut self, method: &str, body: &Value, wait: Duration) -> Result<Value, Trouble>;
}

struct CurlApi {
    key: String,
}

/// The Bot API through the system's `curl`.
pub(crate) fn curl(key: String) -> Box<dyn Api + Send> {
    Box::new(CurlApi { key })
}

fn valid_key(key: &str) -> bool {
    let Some((id, secret)) = key.split_once(':') else {
        return false;
    };
    (8..=10).contains(&id.len())
        && id.bytes().all(|c| c.is_ascii_digit())
        && secret.len() == 35
        && secret
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn config_quote(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

impl Api for CurlApi {
    fn call(&mut self, method: &str, body: &Value, wait: Duration) -> Result<Value, Trouble> {
        if !valid_key(&self.key) {
            return Err(Trouble::Key);
        }
        if method.is_empty() || !method.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Trouble::Other);
        }
        let config = format!(
            "url = \"https://api.telegram.org/bot{}/{method}\"\nheader = \"Content-Type: application/json\"\ndata-binary = \"{}\"\n",
            self.key,
            config_quote(&json::to_string(body))
        );
        let mut command = std::process::Command::new("curl");
        command.args([
            "-q",
            "-sS",
            "--proto",
            "=https",
            "--max-time",
            &wait.as_secs().max(1).to_string(),
            "-K",
            "-",
            "-w",
            "\n%{http_code}",
        ]);
        // The process may be started from inside an agent: what it was given
        // to trust other certificates with could let it speak as Telegram.
        for name in [
            "CURL_CA_BUNDLE",
            "SSL_CERT_FILE",
            "SSL_CERT_DIR",
            "SSLKEYLOGFILE",
        ] {
            command.env_remove(name);
        }
        let (exit, output, _) =
            crate::chain::run(command, config.as_bytes(), wait + Duration::from_secs(2))
                .map_err(|_| Trouble::Network)?;
        if exit != Some(0) {
            return Err(Trouble::Network);
        }
        answer(&output.replace(&self.key, "[key]"))
    }
}

/// What `curl` printed: the body, then the status on a line of its own.
fn answer(output: &str) -> Result<Value, Trouble> {
    let (body, status) = output.rsplit_once('\n').ok_or(Trouble::Other)?;
    let parsed = json::parse_keeping_numbers(body).unwrap_or(Value::Null);
    match status.trim() {
        "401" | "404" => Err(Trouble::Key),
        "409" => Err(Trouble::Used),
        "429" => Err(Trouble::RateLimit(
            parsed
                .get("parameters")
                .and_then(|v| num(v, "retry_after"))
                .unwrap_or(1),
        )),
        "200" if flag(&parsed, "ok") == Some(true) => {
            parsed.get("result").cloned().ok_or(Trouble::Other)
        }
        _ => Err(Trouble::Other),
    }
}

fn request(api: &mut dyn Api, method: &str, body: Value) -> Result<Value, Trouble> {
    api.call(method, &body, CALL_TIME)
}

fn send_text(api: &mut dyn Api, chat: i64, text: &str) -> Result<Value, Trouble> {
    request(
        api,
        "sendMessage",
        object(vec![
            ("chat_id", integer(chat)),
            ("text", string(text)),
            ("parse_mode", string("HTML")),
        ]),
    )
}

fn random_bytes<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    crate::seal::random(&mut bytes)
        .map_err(|_| io::Error::other("random generator unavailable"))?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn pairing(now: u64) -> io::Result<Pairing> {
    // A 32-character alphabet makes every character equally likely.
    const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let bytes = random_bytes::<6>()?;
    let code = bytes
        .iter()
        .map(|b| ALPHABET[usize::from(b & 31)] as char)
        .collect();
    Ok(Pairing {
        code,
        expires: now.saturating_add(CODE_SECS),
        wrong: 0,
        person: None,
    })
}

/// The number this computer signs the bot it takes with: random, made once,
/// kept when the bot is disconnected.
fn install_mark(dir: &Path) -> io::Result<String> {
    use std::io::Write;
    let folder = folder(dir);
    fs::create_dir_all(&folder)?;
    let path = folder.join("install");
    let read = || {
        fs::read_to_string(&path)
            .ok()
            .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    if let Some(mark) = read() {
        return Ok(mark);
    }
    // One that is not a mark is of no use to anybody.
    let _ = fs::remove_file(&path);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mark = hex(&random_bytes::<4>()?);
    match options.open(&path) {
        Ok(mut file) => {
            file.write_all(mark.as_bytes())?;
            Ok(mark)
        }
        Err(e) => read().ok_or(e),
    }
}

/// Takes a bot by its key and waits for a person to send the code. The calls
/// are made without the lock, which the process needs meanwhile.
pub(crate) fn connect(dir: &Path, now: u64, key: &str, api: &mut dyn Api) -> Result<(), Trouble> {
    if !valid_key(key) {
        return Err(Trouble::Key);
    }
    if load(dir).is_some_and(|s| s.owner.is_some()) {
        return Err(Trouble::Used);
    }
    let me = request(api, "getMe", object(vec![]))?;
    // It goes into a link on the page.
    let bot = me
        .str_at("username")
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .ok_or(Trouble::Other)?
        .to_owned();
    let webhook = request(api, "getWebhookInfo", object(vec![]))?;
    if webhook.str_at("url").is_none_or(|url| !url.is_empty()) {
        return Err(Trouble::Used);
    }
    let install = install_mark(dir).map_err(|_| Trouble::Other)?;
    let ours = format!("Quipu {install}");
    let description = request(api, "getMyShortDescription", object(vec![]))?;
    if description
        .str_at("short_description")
        .is_none_or(|s| s.replace(&ours, "").contains("Quipu "))
    {
        return Err(Trouble::Used);
    }
    let pair = pairing(now).map_err(|_| Trouble::Other)?;
    let mark = |api: &mut dyn Api, text: &str| {
        request(
            api,
            "setMyShortDescription",
            object(vec![("short_description", string(text))]),
        )
    };
    mark(api, &ours)?;
    let saved = change(dir, |old| {
        if old.as_ref().is_some_and(|s| s.owner.is_some()) {
            return Err(io::Error::other("already connected"));
        }
        // Another try with the same bot goes on where this one stood.
        let (offset, offset_at) = old
            .filter(|s| s.key == key)
            .map_or((0, 0), |s| (s.offset, s.offset_at));
        let state = State {
            key: key.into(),
            bot,
            install,
            pairing: Some(pair),
            notify: true,
            offset,
            offset_at,
            ..State::default()
        };
        Ok((Some(state), ()))
    });
    if saved.is_err() {
        // Not off a bot that is connected after all.
        if load(dir).is_none_or(|s| s.key != key) {
            let _ = mark(api, "");
        }
        return Err(Trouble::Other);
    }
    Ok(())
}

/// The key, for the calls the page makes with it.
pub(crate) fn key(dir: &Path) -> Option<String> {
    load(dir).map(|s| s.key)
}

/// A new code in place of the old one. False: there is no bot to pair.
pub(crate) fn new_code(dir: &Path, now: u64) -> io::Result<bool> {
    let pair = pairing(now)?;
    change(dir, |state| match state {
        Some(mut state) if state.owner.is_none() => {
            state.pairing = Some(pair);
            Ok((Some(state), true))
        }
        _ => Ok((None, false)),
    })
}

/// The owner's word on who sent the code: the person on the page is them, or
/// is forgotten. False: nobody was waiting, or waited too long.
pub(crate) fn confirm(
    dir: &Path,
    now: u64,
    yes: bool,
    machine: &str,
    api: &mut dyn Api,
) -> io::Result<bool> {
    let next = if yes { None } else { Some(pairing(now)?) };
    let owner = change(dir, |state| {
        let Some(mut state) = state else {
            return Ok((None, None));
        };
        let Some(old) = state.pairing.take() else {
            return Ok((None, None));
        };
        if !yes {
            state.pairing = next;
            return Ok((Some(state), Some(None)));
        }
        let Some(person) = old.person.filter(|_| now < old.expires) else {
            return Ok((None, None));
        };
        state.owner = Some(person.clone());
        state.connected_at = now;
        state.paused_until = 0;
        state.helped_at = 0;
        Ok((Some(state), Some(Some(person))))
    })?;
    if let Some(Some(person)) = &owner {
        // What waited before this connection is not its to tell or to open.
        queue::clear(dir);
        let _ = fs::remove_file(folder(dir).join("questions"));
        let words = texts::of(&person.language);
        let text = texts::fill(words.connected, &[("pc", &texts::escape(machine))]);
        // The connection stands without it.
        let _ = send_text(api, person.id, &text);
    }
    Ok(owner.is_some())
}

pub(crate) fn notify(dir: &Path, on: bool) -> io::Result<bool> {
    let found = change(dir, |state| match state {
        Some(mut state) => {
            state.notify = on;
            Ok((Some(state), true))
        }
        None => Ok((None, false)),
    })?;
    if !on {
        queue::clear(dir);
    }
    Ok(found)
}

/// A message to see that the way works. `None`: nobody is connected.
pub(crate) fn test(dir: &Path, machine: &str, api: &mut dyn Api) -> Option<Result<(), Trouble>> {
    let owner = load(dir)?.owner?;
    let words = texts::of(&owner.language);
    let text = texts::fill(words.test, &[("pc", &texts::escape(machine))]);
    Some(send_text(api, owner.id, &text).map(|_| ()))
}

/// Forgets the key, the account and what waited for an answer; takes the
/// mark off the bot if it can be reached.
pub(crate) fn disconnect(dir: &Path, api: Option<&mut (dyn Api + '_)>) -> io::Result<()> {
    if let Some(api) = api {
        let _ = request(
            api,
            "setMyShortDescription",
            object(vec![("short_description", string(""))]),
        );
    }
    let _lock = lock(dir)?;
    let gone = |result: io::Result<()>| match result {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    gone(fs::remove_file(dir.join("telegram.json")))?;
    queue::clear(dir);
    for name in ["questions", "decisions", "seen"] {
        gone(fs::remove_file(folder(dir).join(name)))?;
    }
    Ok(())
}

fn telegram_person(from: &Value) -> Option<Person> {
    let id = signed(from, "id")?;
    if id <= 0 || flag(from, "is_bot") == Some(true) {
        return None;
    }
    let name = [
        from.str_at("first_name").unwrap_or(""),
        from.str_at("last_name").unwrap_or(""),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    Some(Person {
        id,
        name,
        username: from.str_at("username").unwrap_or("").to_owned(),
        language: from.str_at("language_code").unwrap_or("").to_owned(),
    })
}

/// The sender of a message or a press, if it came in their private chat with
/// the bot.
fn private_person(from: &Value, chat: &Value) -> Option<Person> {
    let person = telegram_person(from)?;
    if chat.str_at("type") != Some("private") || signed(chat, "id") != Some(person.id) {
        return None;
    }
    Some(person)
}

/// One update. Its number is saved before anything it asks for is done, so
/// that a crash cannot do it twice. All that is not the owner's own, or the
/// code while one is waited for, is dropped without a word.
fn handle_update(
    dir: &Path,
    now: u64,
    machine: &str,
    update: &Value,
    api: &mut dyn Api,
) -> io::Result<()> {
    let Some(id) = signed(update, "update_id") else {
        return Ok(());
    };
    let state = change(dir, |state| {
        let Some(mut state) = state else {
            return Ok((None, None));
        };
        if id < state.offset && now.saturating_sub(state.offset_at) < OFFSET_SECS {
            return Ok((None, None));
        }
        state.offset = id.saturating_add(1);
        state.offset_at = now;
        Ok((Some(state.clone()), Some(state)))
    })?;
    let Some(state) = state else {
        return Ok(());
    };
    if let Some(query) = update.get("callback_query") {
        let person = query
            .get("from")
            .zip(query.get("message").and_then(|m| m.get("chat")))
            .and_then(|(from, chat)| private_person(from, chat));
        return match person {
            Some(person) if state.owner.as_ref().is_some_and(|o| o.id == person.id) => {
                press::press(dir, now, machine, query, api)
            }
            _ => Ok(()),
        };
    }
    let Some(message) = update.get("message") else {
        return Ok(());
    };
    let person = message
        .get("from")
        .zip(message.get("chat"))
        .and_then(|(from, chat)| private_person(from, chat));
    let (Some(person), Some(text)) = (person, message.str_at("text")) else {
        return Ok(());
    };
    if let Some(owner) = &state.owner {
        if owner.id == person.id {
            press::command(dir, now, machine, text, api)?;
        }
        return Ok(());
    }
    pair(dir, now, &state.key, person, text)
}

/// A message while a code waits: the code, or one of the wrong ones it has
/// room for.
fn pair(dir: &Path, now: u64, key: &str, person: Person, text: &str) -> io::Result<()> {
    change(dir, |state| {
        let Some(mut state) = state else {
            return Ok((None, ()));
        };
        if state.key != key || state.owner.is_some() {
            return Ok((None, ()));
        }
        let Some(pair) = state
            .pairing
            .as_mut()
            .filter(|p| p.alive(now) && p.person.is_none() && p.wrong < WRONG_CODES)
        else {
            return Ok((None, ()));
        };
        let text = text.trim();
        // What Telegram makes a person send first.
        if text.eq_ignore_ascii_case("/start") {
            return Ok((None, ()));
        }
        let text = text.strip_prefix("/start ").unwrap_or(text);
        let received: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_uppercase)
            .collect();
        if received == pair.code {
            pair.person = Some(person);
            pair.expires = now.saturating_add(CODE_SECS);
            pair.code.clear();
        } else {
            pair.wrong += 1;
            if pair.wrong >= WRONG_CODES {
                pair.code.clear();
            }
        }
        Ok((Some(state), ()))
    })
}

/// When the process last reached Telegram, and what stopped it since.
fn seen(dir: &Path) -> (Option<u64>, Option<String>) {
    let value = read_json(&folder(dir).join("seen")).unwrap_or(Value::Null);
    (
        num(&value, "at"),
        value.str_at("trouble").map(str::to_owned),
    )
}

fn write_seen(dir: &Path, at: Option<u64>, trouble: Option<Trouble>) {
    let value = object(vec![
        ("at", at.map_or(Value::Null, number)),
        ("trouble", trouble.map_or(Value::Null, |t| string(t.word()))),
    ]);
    // What only the page shows is not worth stopping for.
    let _ = keep(dir, "seen", &value);
}

fn seen_ok(dir: &Path, now: u64) {
    write_seen(dir, Some(now), None);
}

fn seen_trouble(dir: &Path, trouble: Trouble) {
    write_seen(dir, seen(dir).0, Some(trouble));
}

/// What the owner calls this computer.
pub(crate) fn machine_name() -> String {
    let name = system_name().unwrap_or_default();
    let name: String = name
        .split('.')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if name.is_empty() {
        "computer".to_owned()
    } else {
        name
    }
}

#[cfg(windows)]
fn system_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(unix)]
fn system_name() -> Option<String> {
    unsafe extern "C" {
        fn gethostname(name: *mut u8, len: usize) -> i32;
    }
    let mut name = [0u8; 256];
    // SAFETY: the buffer is writable and its length is what is passed.
    if unsafe { gethostname(name.as_mut_ptr(), name.len()) } != 0 {
        return None;
    }
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    Some(String::from_utf8_lossy(&name[..end]).into_owned())
}

/// `GET /api/telegram`: never the key, never the account's number.
pub(crate) fn view(dir: &Path, now: u64) -> Value {
    let state = load(dir);
    let pairing = state.as_ref().and_then(|s| s.pairing.as_ref());
    let alive = pairing.filter(|p| p.alive(now));
    let sender = alive.and_then(|p| p.person.as_ref());
    let owner = state.as_ref().and_then(|s| s.owner.as_ref());
    let code = alive.filter(|p| p.person.is_none());
    let word = match &state {
        None => "off",
        Some(_) if owner.is_some() => "on",
        Some(_) if sender.is_some() => "confirm",
        Some(_) => "code",
    };
    // Who sent the code, and once confirmed, the owner's account.
    let person = owner.or(sender);
    let (last_seen, trouble) = if state.is_some() {
        seen(dir)
    } else {
        (None, None)
    };
    let text = |s: Option<&str>| s.map_or(Value::Null, string);
    object(vec![
        ("state", string(word)),
        ("bot", text(state.as_ref().map(|s| s.bot.as_str()))),
        ("code", text(code.map(|p| p.code.as_str()))),
        (
            "left",
            alive.map_or(Value::Null, |p| number(p.expires - now)),
        ),
        ("expired", Value::Bool(word == "code" && alive.is_none())),
        (
            "from",
            person.map_or(Value::Null, |p| {
                object(vec![
                    ("name", string(&p.name)),
                    ("username", string(&p.username)),
                ])
            }),
        ),
        ("machine", string(&machine_name())),
        (
            "last_seen",
            last_seen.map_or(Value::Null, |at| string(&time::iso_utc(at))),
        ),
        ("trouble", text(trouble.as_deref())),
        (
            "notify",
            Value::Bool(state.as_ref().is_some_and(|s| s.notify)),
        ),
        ("decisions", press::decisions_view(dir)),
    ])
}

/// The line of `quipu status`, when a bot is connected.
pub(crate) fn status_line(dir: &Path) -> Option<String> {
    let state = load(dir).filter(|s| s.owner.is_some())?;
    let (last_seen, trouble) = seen(dir);
    let mut line = format!("telegram: bot @{} connected", state.bot);
    match last_seen {
        Some(at) => line += &format!(", last contact {}", time::iso_local(at)),
        None => line += ", no contact yet",
    }
    line += match trouble.as_deref() {
        Some("key") => "; Telegram refuses the bot's key",
        Some("used") => "; another program reads this bot's messages",
        Some(_) => "; Telegram cannot be reached",
        None => "",
    };
    Some(line)
}
