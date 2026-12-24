//! The bot against a stand-in for Telegram: no test reaches the network.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::process::{Backoff, listen};
use super::queue::{Outcome, questions, send_due};
use super::*;
use crate::hook;

const OWNER: i64 = 4_200_000_001;
const STRANGER: i64 = 4_200_000_999;
const PC: &str = "PC-1";
const ONE: &str = "aaaa1111-2222-3333-4444-555555555555";
const TWO: &str = "bbbb1111-2222-3333-4444-555555555555";

/// A key of the right shape, made while the test runs.
fn a_key(first: char) -> String {
    format!("{first}{}:{}", "1".repeat(8), "a".repeat(35))
}

#[derive(Default)]
struct Fake {
    calls: Vec<(String, Value)>,
    replies: VecDeque<Result<Value, Trouble>>,
    down: Option<Trouble>,
    sent: i64,
}

impl Fake {
    fn texts(&self, method: &str) -> Vec<String> {
        self.calls
            .iter()
            .filter(|(m, _)| m == method)
            .filter_map(|(_, body)| body.str_at("text").map(str::to_owned))
            .collect()
    }

    /// The buttons of the last message sent or edited: label and data.
    fn buttons(&self) -> Vec<(String, String)> {
        let body = self
            .calls
            .iter()
            .rev()
            .find(|(m, _)| m == "sendMessage" || m == "editMessageText")
            .map(|(_, body)| body.clone())
            .unwrap_or(Value::Null);
        body.get("reply_markup")
            .and_then(|m| m.get("inline_keyboard"))
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_array)
            .flatten()
            .map(|b| {
                (
                    b.str_at("text").unwrap().to_owned(),
                    b.str_at("callback_data").unwrap().to_owned(),
                )
            })
            .collect()
    }

    fn data(&self, label: &str) -> String {
        let found = self.buttons().into_iter().find(|(l, _)| l == label);
        found
            .unwrap_or_else(|| panic!("no button {label}: {:?}", self.buttons()))
            .1
    }

    fn last_text(&self) -> String {
        let shown = self.calls.iter().rev().find_map(|(_, b)| b.str_at("text"));
        shown.unwrap_or_default().to_owned()
    }
}

impl Api for Fake {
    fn call(&mut self, method: &str, body: &Value, _: Duration) -> Result<Value, Trouble> {
        self.calls.push((method.to_owned(), body.clone()));
        if let Some(reply) = self.replies.pop_front() {
            return reply;
        }
        if let Some(trouble) = self.down {
            return Err(trouble);
        }
        Ok(match method {
            "sendMessage" => {
                self.sent += 1;
                object(vec![("message_id", integer(self.sent))])
            }
            _ => Value::Bool(true),
        })
    }
}

/// The page's stand-in: the first digit of the key says how Telegram behaves.
pub(crate) fn page_api(key: String) -> Box<dyn Api + Send> {
    struct Page(String);
    impl Api for Page {
        fn call(&mut self, method: &str, _: &Value, _: Duration) -> Result<Value, Trouble> {
            match self.0.chars().next() {
                _ if !valid_key(&self.0) => Err(Trouble::Key),
                Some('4') => Err(Trouble::Key),
                Some('5') => Err(Trouble::Used),
                Some('6') => Err(Trouble::Network),
                _ => Ok(match method {
                    "getMe" => object(vec![("username", string("acme_bot"))]),
                    "getWebhookInfo" => object(vec![("url", string(""))]),
                    "getMyShortDescription" => object(vec![("short_description", string(""))]),
                    "sendMessage" => object(vec![("message_id", integer(1))]),
                    _ => Value::Bool(true),
                }),
            }
        }
    }
    Box::new(Page(key))
}

/// A space that refuses a folder and an organisation's repositories.
struct Space {
    dir: PathBuf,
    now: u64,
}

fn space(name: &str) -> Space {
    let root = crate::newfile::scratch(name);
    let dir = crate::space::init_in(&root, "personal").unwrap();
    let work = root.join("acmework");
    fs::create_dir_all(&work).unwrap();
    let config = format!(
        "deny_paths = {}\ndeny_remotes = github.com/acme/*\n",
        work.display()
    );
    fs::write(dir.join(crate::space::CONFIG_FILE), config).unwrap();
    // A minute ahead: whatever a test closes is older than `now`, however slow
    // the machine is.
    Space {
        dir,
        now: time::now_secs() + 60,
    }
}

/// Connects the owner to a space, some while ago.
pub(crate) fn connect_owner(dir: &Path, language: &str) {
    let state = State {
        key: a_key('1'),
        bot: "acme_bot".into(),
        install: "0a1b2c3d".into(),
        owner: Some(Person {
            id: OWNER,
            name: "Someone".into(),
            username: "someone".into(),
            language: language.into(),
        }),
        connected_at: time::now_secs() - 40_000,
        notify: true,
        ..State::default()
    };
    save(dir, &state).unwrap();
}

fn connected(name: &str) -> Space {
    let space = space(name);
    connect_owner(&space.dir, "ru");
    space
}

impl Space {
    /// Closes a session as the hook does, and leaves word of it.
    fn close(&self, session: &str) {
        assert!(hook::refuse(&self.dir, session, "deny_paths = /x/acmework"));
        assert!(queue(&self.dir, session, Reason::Folder, None));
    }

    /// Leaves a session closed until judged, `ago` seconds back.
    fn unchecked(&self, session: &str, ago: u64) -> String {
        let mark = hook::leave_unchecked(&self.dir, session, self.now - ago);
        assert!(queue(&self.dir, session, Reason::Unfinished, Some(&mark)));
        mark
    }

    fn closed(&self) -> Vec<String> {
        let mut all: Vec<String> = hook::closed(&self.dir)
            .into_iter()
            .map(|c| c.session)
            .collect();
        all.sort();
        all
    }

    fn send(&self, after: u64, api: &mut Fake) -> Option<u64> {
        send_due(&self.dir, self.now + after, PC, api).unwrap()
    }

    fn update(&self, after: u64, update: Value, api: &mut Fake) {
        handle_update(&self.dir, self.now + after, PC, &update, api).unwrap();
    }

    /// The owner presses the button that carries `data` under message `shown`.
    fn press(&self, after: u64, shown: i64, data: &str, api: &mut Fake) {
        let id = 1000 + api.calls.len() as i64 + after as i64 * 100;
        self.update(
            after,
            pressed(id, OWNER, "private", OWNER, shown, data),
            api,
        );
    }
}

fn sender(id: i64) -> Value {
    object(vec![
        ("id", integer(id)),
        ("first_name", string("Someone")),
        ("language_code", string("ru")),
    ])
}

fn chat(kind: &str, id: i64) -> Value {
    object(vec![("id", integer(id)), ("type", string(kind))])
}

fn said(update: i64, from: i64, kind: &str, chat_id: i64, text: &str) -> Value {
    object(vec![
        ("update_id", integer(update)),
        (
            "message",
            object(vec![
                ("from", sender(from)),
                ("chat", chat(kind, chat_id)),
                ("text", string(text)),
            ]),
        ),
    ])
}

fn pressed(update: i64, from: i64, kind: &str, chat_id: i64, shown: i64, data: &str) -> Value {
    object(vec![
        ("update_id", integer(update)),
        (
            "callback_query",
            object(vec![
                ("id", string("press")),
                ("from", sender(from)),
                (
                    "message",
                    object(vec![
                        ("message_id", integer(shown)),
                        ("chat", chat(kind, chat_id)),
                    ]),
                ),
                ("data", string(data)),
            ]),
        ),
    ])
}

fn pairing_state(name: &str) -> (PathBuf, String) {
    let dir = crate::newfile::scratch(name);
    let pair = pairing(100).unwrap();
    let code = pair.code.clone();
    let state = State {
        key: a_key('1'),
        pairing: Some(pair),
        ..State::default()
    };
    save(&dir, &state).unwrap();
    (dir, code)
}

fn person_waiting(dir: &Path) -> Option<i64> {
    load(dir).unwrap().pairing?.person.map(|p| p.id)
}

fn take(dir: &Path, now: u64, update: Value, api: &mut Fake) {
    handle_update(dir, now, PC, &update, api).unwrap();
}

#[test]
fn telegram_keys_and_answers_are_read_strictly() {
    let key = a_key('1');
    assert!(valid_key(&key));
    assert!(!valid_key(&format!("{key}\n")));
    assert!(!valid_key("123:abc"));
    assert_eq!(
        curl("bad".into()).call("getMe", &Value::Null, Duration::from_secs(1)),
        Err(Trouble::Key)
    );
    assert_eq!(
        answer("{\"ok\":true,\"result\":7}\n200"),
        Ok(Value::Raw("7".into()))
    );
    assert_eq!(answer("{}\n401"), Err(Trouble::Key));
    assert_eq!(answer("{}\n404"), Err(Trouble::Key));
    assert_eq!(answer("{}\n409"), Err(Trouble::Used));
    assert_eq!(
        answer("{\"parameters\":{\"retry_after\":31}}\n429"),
        Err(Trouble::RateLimit(31))
    );
    assert_eq!(answer("{\"ok\":false}\n200"), Err(Trouble::Other));
    assert_eq!(answer("nothing"), Err(Trouble::Other));
}

#[test]
fn telegram_the_code_is_taken_privately_once_and_no_forgets_the_person() {
    let (dir, code) = pairing_state("telegram-pair");
    let mut api = Fake::default();
    take(&dir, 101, said(1, 2, "group", 2, &code), &mut api);
    take(&dir, 101, said(2, 2, "private", 3, &code), &mut api);
    assert_eq!(person_waiting(&dir), None);
    // The first thing Telegram sends is not a wrong code.
    take(&dir, 101, said(3, 2, "private", 2, "/start"), &mut api);
    assert_eq!(load(&dir).unwrap().pairing.unwrap().wrong, 0);
    let spaced = format!("/start {} {}", &code[..3], code[3..].to_lowercase());
    take(&dir, 102, said(4, 2, "private", 2, &spaced), &mut api);
    take(&dir, 103, said(5, 3, "private", 3, &code), &mut api);
    assert_eq!(person_waiting(&dir), Some(2));
    assert!(confirm(&dir, 104, false, PC, &mut api).unwrap());
    let state = load(&dir).unwrap();
    assert!(state.owner.is_none());
    let pair = state.pairing.unwrap();
    assert!(pair.person.is_none() && !pair.code.is_empty() && pair.code != code);
    assert!(!confirm(&dir, 104, true, PC, &mut api).unwrap());
    assert!(api.calls.is_empty());
}

#[test]
fn telegram_a_code_expires_and_dies_after_twenty_wrong() {
    let (dir, code) = pairing_state("telegram-limit");
    let mut api = Fake::default();
    for n in 0..20 {
        take(&dir, 101, said(n, 2, "private", 2, "wrong"), &mut api);
    }
    take(&dir, 101, said(20, 2, "private", 2, &code), &mut api);
    assert_eq!(person_waiting(&dir), None);
    assert!(new_code(&dir, 100).unwrap());
    let code = load(&dir).unwrap().pairing.unwrap().code;
    take(&dir, 700, said(21, 2, "private", 2, &code), &mut api);
    assert_eq!(person_waiting(&dir), None);
    assert!(api.calls.is_empty());
}

#[test]
fn telegram_the_click_has_ten_minutes_from_the_code() {
    let (dir, code) = pairing_state("telegram-confirm");
    let mut api = Fake::default();
    take(&dir, 690, said(1, 2, "private", 2, &code), &mut api);
    assert!(!confirm(&dir, 1290, true, PC, &mut api).unwrap());
    assert!(api.calls.is_empty() && load(&dir).unwrap().owner.is_none());
    // A message that cannot be sent leaves the connection standing.
    api.down = Some(Trouble::Network);
    assert!(confirm(&dir, 1289, true, PC, &mut api).unwrap());
    let state = load(&dir).unwrap();
    assert_eq!((state.owner.unwrap().id, state.connected_at), (2, 1289));
    assert!(state.pairing.is_none());
    assert_eq!(
        api.texts("sendMessage"),
        ["Готово. Компьютер PC-1 подключён. Напишу, когда сессия закроется"]
    );
    assert!(!new_code(&dir, 1300).unwrap());
}

/// What `connect` hears: the bot's name, its webhook and its description.
fn bot_replies(webhook: &str, description: &str) -> VecDeque<Result<Value, Trouble>> {
    VecDeque::from([
        Ok(object(vec![("username", string("acme_bot"))])),
        Ok(object(vec![("url", string(webhook))])),
        Ok(object(vec![("short_description", string(description))])),
    ])
}

#[test]
fn telegram_a_bot_of_another_computer_is_refused_and_ours_is_taken_back() {
    let dir = crate::newfile::scratch("telegram-connect");
    let key = a_key('1');
    let try_with = |webhook: &str, description: &str| {
        let mut api = Fake {
            replies: bot_replies(webhook, description),
            ..Fake::default()
        };
        let got = connect(&dir, 100, &key, &mut api);
        (got, api)
    };
    assert_eq!(
        connect(&dir, 100, "nonsense", &mut Fake::default()),
        Err(Trouble::Key)
    );
    assert_eq!(try_with("https://x.test/hook", "").0, Err(Trouble::Used));
    assert_eq!(try_with("", "Quipu ffffffff").0, Err(Trouble::Used));
    assert!(load(&dir).is_none());
    let (got, api) = try_with("", "");
    assert_eq!(got, Ok(()));
    let mark = load(&dir).unwrap().install;
    let (method, body) = api.calls.last().unwrap();
    assert_eq!(method, "setMyShortDescription");
    let ours = format!("Quipu {mark}");
    assert_eq!(body.str_at("short_description"), Some(ours.as_str()));
    // A second try replaces the code that waits; both marks are not ours.
    let first = load(&dir).unwrap().pairing.unwrap().code;
    assert_eq!(try_with("", &ours).0, Ok(()));
    assert_ne!(load(&dir).unwrap().pairing.unwrap().code, first);
    assert_eq!(
        try_with("", &format!("{ours} Quipu ffffffff")).0,
        Err(Trouble::Used)
    );
    // Offline, the mark stays on the bot and the computer keeps its number.
    connect_owner(&dir, "en");
    let (got, api) = try_with("", "");
    assert_eq!(got, Err(Trouble::Used));
    assert!(api.calls.is_empty(), "refused while an owner is connected");
    let mut offline = Fake {
        down: Some(Trouble::Network),
        ..Fake::default()
    };
    for name in ["questions", "decisions", "seen"] {
        keep(&dir, name, &Value::Arr(Vec::new())).unwrap();
    }
    disconnect(&dir, Some(&mut offline)).unwrap();
    assert!(load(&dir).is_none() && !dir.join("telegram.json").exists());
    let left: Vec<_> = fs::read_dir(folder(&dir))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["install"]);
    assert_eq!(install_mark(&dir).unwrap(), mark);
    assert_eq!(try_with("", &ours).0, Ok(()));
    assert_eq!(load(&dir).unwrap().install, mark);
}

#[test]
fn telegram_the_state_reads_back_and_a_corrupt_one_is_not_connected() {
    let space = connected("telegram-state");
    let written = load(&space.dir).unwrap();
    save(&space.dir, &written).unwrap();
    assert!(load(&space.dir) == Some(written));
    space.close(ONE);
    fs::write(space.dir.join("telegram.json"), "{").unwrap();
    let mut api = Fake::default();
    assert!(load(&space.dir).is_none() && !wanted(&space.dir));
    assert_eq!(space.send(30, &mut api), None);
    space.update(30, said(1, OWNER, "private", OWNER, "/status"), &mut api);
    assert_eq!(view(&space.dir, space.now).str_at("state"), Some("off"));
    assert!(status_line(&space.dir).is_none() && api.calls.is_empty());
    // It is not removed by a reader: the page's next connect replaces it.
    assert!(space.dir.join("telegram.json").exists());
}

#[test]
fn telegram_writers_at_once_lose_no_change() {
    let space = connected("telegram-lock");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..10 {
                    change(&space.dir, |s| {
                        let mut s = s.unwrap();
                        s.offset += 1;
                        Ok((Some(s), ()))
                    })
                    .unwrap();
                }
            });
        }
    });
    assert_eq!(load(&space.dir).unwrap().offset, 40);
}

#[test]
fn telegram_nothing_is_queued_without_an_owner_or_with_notify_off() {
    let space = space("telegram-quiet");
    assert!(hook::refuse(&space.dir, ONE, "deny_paths = /x"));
    assert!(!queue(&space.dir, ONE, Reason::Folder, None));
    assert!(!has_queue(&space.dir) && !folder(&space.dir).exists());
    connect_owner(&space.dir, "ru");
    assert!(queue(&space.dir, ONE, Reason::Folder, None));
    assert!(notify(&space.dir, false).unwrap());
    assert!(!has_queue(&space.dir) && !queue(&space.dir, ONE, Reason::Folder, None));
    let mut api = Fake::default();
    assert_eq!(space.send(30, &mut api), None);
    assert!(api.calls.is_empty());
}

#[test]
fn telegram_a_stranger_and_a_group_change_nothing_and_get_no_answer() {
    let space = connected("telegram-strangers");
    space.close(ONE);
    let mut api = Fake::default();
    space.send(30, &mut api);
    let open = api.data("Открыть");
    let yes = open.replace(":o", ":y");
    // The owner has asked: one "Yes" would open it.
    space.press(40, 1, &open, &mut api);
    let before = fs::read_to_string(folder(&space.dir).join("questions")).unwrap();
    let asked = api.calls.len();
    let others = [
        pressed(1, STRANGER, "private", STRANGER, 1, &yes),
        pressed(2, OWNER, "group", OWNER, 1, &yes),
        pressed(3, OWNER, "private", STRANGER, 1, &yes),
        pressed(4, STRANGER, "private", OWNER, 1, &yes),
        said(5, STRANGER, "private", STRANGER, "/status"),
        said(6, STRANGER, "private", STRANGER, "/pause"),
        said(7, OWNER, "group", -5, "/pause"),
        said(8, OWNER, "supergroup", OWNER, "/status"),
    ];
    for (n, mut update) in others.into_iter().enumerate() {
        // Numbered after what has been taken already.
        if let Value::Obj(members) = &mut update {
            members[0].1 = integer(100_000 + n as i64);
        }
        space.update(50, update, &mut api);
    }
    assert_eq!(api.calls.len(), asked);
    assert_eq!(
        fs::read_to_string(folder(&space.dir).join("questions")).unwrap(),
        before
    );
    assert_eq!(space.closed(), [ONE]);
    assert_eq!(load(&space.dir).unwrap().paused_until, 0);
}

#[test]
fn telegram_open_asks_twice_and_opens_that_session_once() {
    let space = connected("telegram-open");
    space.close(ONE);
    let mut api = Fake::default();
    space.send(30, &mut api);
    let time = queue::clock(hook::marks(&space.dir, ONE)[0].at);
    assert_eq!(
        api.last_text(),
        format!(
            "<b>Сессия закрыта</b>\nКомпьютер: PC-1\nВремя: {time}\nСессия: aaaa1111\nПричина: задела закрытую папку"
        )
    );
    let labels: Vec<String> = api.buttons().into_iter().map(|b| b.0).collect();
    assert_eq!(labels, ["Открыть", "Оставить закрытой"]);
    let open = api.data("Открыть");
    // "Yes" before "Open" does nothing.
    space.press(35, 1, &open.replace(":o", ":y"), &mut api);
    assert_eq!(space.closed(), [ONE]);
    space.press(40, 1, &open, &mut api);
    assert_eq!(space.closed(), [ONE]);
    assert_eq!(
        api.texts("editMessageText").last().unwrap(),
        "Открыть сессию aaaa1111?\n\nОна снова будет читать память, и её дальнейшая работа будет записываться, включая то, что она помнит из закрытой папки"
    );
    let labels: Vec<String> = api.buttons().into_iter().map(|b| b.0).collect();
    assert_eq!(labels, ["Отмена", "Да, открыть"]);
    // Cancel goes back to the first message.
    space.press(41, 1, &api.data("Отмена"), &mut api);
    assert_eq!(api.buttons().len(), 2);
    space.press(42, 1, &open, &mut api);
    let yes = api.data("Да, открыть");
    // Closed meanwhile, it is not this question's.
    space.close(TWO);
    space.press(43, 1, &yes, &mut api);
    assert_eq!(space.closed(), [TWO]);
    let opened = format!(
        "Сессия: aaaa1111\nКомпьютер: PC-1\n\nОткрыта в {}",
        queue::clock(space.now + 43)
    );
    assert_eq!(api.texts("editMessageText").last().unwrap(), &opened);
    assert!(api.buttons().is_empty());
    // The same button again, with the session closed anew: spent.
    assert!(hook::refuse(&space.dir, ONE, "deny_paths = /x"));
    for data in [&yes, &open, &yes, &open.replace(":o", ":k")] {
        space.press(44, 1, data, &mut api);
    }
    assert_eq!(space.closed(), [ONE, TWO]);
    assert_eq!(api.texts("editMessageText").last().unwrap(), &opened);
    let decisions = press::decisions_view(&space.dir);
    let decisions = decisions.as_array().unwrap();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].str_at("session"), Some("aaaa1111"));
    assert_eq!(flag(&decisions[0], "opened"), Some(true));
}

#[test]
fn telegram_keep_closed_is_final() {
    let space = connected("telegram-keep");
    space.close(ONE);
    let mut api = Fake::default();
    space.send(30, &mut api);
    let open = api.data("Открыть");
    space.press(40, 1, &api.data("Оставить закрытой"), &mut api);
    assert!(api.last_text_of_edit().ends_with("Оставлена закрытой"));
    space.press(41, 1, &open, &mut api);
    space.press(42, 1, &open.replace(":o", ":y"), &mut api);
    assert_eq!(space.closed(), [ONE]);
    assert_eq!(questions(&space.dir)[0].lines[0].state, Outcome::Kept);
}

impl Fake {
    fn last_text_of_edit(&self) -> String {
        self.texts("editMessageText").pop().unwrap_or_default()
    }
}

#[test]
fn telegram_a_button_dies_after_twelve_hours_and_is_forgotten_after_a_day() {
    let space = connected("telegram-stale");
    space.close(ONE);
    let mut api = Fake::default();
    space.send(30, &mut api);
    let open = api.data("Открыть");
    space.press(40, 1, &open, &mut api);
    let yes = api.data("Да, открыть");
    space.press(30 + 12 * 3600, 1, &yes, &mut api);
    assert_eq!(space.closed(), [ONE]);
    let stale = "Запрос устарел. Откройте сессию в админке";
    assert!(api.last_text_of_edit().ends_with(stale));
    assert!(api.buttons().is_empty());
    space.send(30 + 24 * 3600, &mut api);
    assert!(questions(&space.dir).is_empty());
    space.press(30 + 24 * 3600 + 1, 1, &yes, &mut api);
    assert_eq!(api.last_text_of_edit(), stale);
    assert_eq!(space.closed(), [ONE]);
}

#[test]
fn telegram_an_old_button_opens_no_later_closing() {
    let space = connected("telegram-again");
    space.close(ONE);
    space.close(TWO);
    let mut api = Fake::default();
    space.send(30, &mut api);
    let first = api.data("Открыть aaaa1111");
    let second = api.data("Открыть bbbb1111");
    // One is opened on the computer, one is opened and closed again.
    hook::reopen(&space.dir, ONE).unwrap();
    hook::reopen(&space.dir, TWO).unwrap();
    assert!(hook::refuse(&space.dir, TWO, "deny_paths = /x/acmework"));
    space.press(40, 1, &first, &mut api);
    space.press(41, 1, &api.data("Да, открыть"), &mut api);
    assert!(
        api.last_text_of_edit()
            .contains("aaaa1111, уже открыта на компьютере")
    );
    space.press(42, 1, &second, &mut api);
    space.press(43, 1, &api.data("Да, открыть"), &mut api);
    assert!(api.last_text_of_edit().contains("bbbb1111, запрос устарел"));
    assert_eq!(space.closed(), [TWO]);
    assert!(
        press::decisions_view(&space.dir)
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn telegram_closings_go_together_and_each_keeps_its_button() {
    let space = connected("telegram-group");
    let ids: Vec<String> = (0..12)
        .map(|n| format!("s{n:02}00000-tail-of-the-id"))
        .collect();
    ids.iter().for_each(|id| space.close(id));
    let mut api = Fake::default();
    let youngest = ids
        .iter()
        .map(|id| hook::marks(&space.dir, id)[0].at)
        .max()
        .unwrap();
    let send = |at: u64, api: &mut Fake| send_due(&space.dir, at, PC, api).unwrap();
    assert_eq!(send(youngest + 5, &mut api), Some(youngest + 20));
    assert!(api.calls.is_empty());
    let more = send(youngest + 20, &mut api);
    assert_eq!((more, api.calls.len()), (Some(youngest + 20), 1));
    assert_eq!(api.buttons().len(), 10);
    assert!(
        api.last_text()
            .starts_with("<b>Закрыто 10 сессий на PC-1</b>\n\n")
    );
    let buttons = api.buttons();
    let (label, data) = buttons[0].clone();
    space.press(31, 1, &data, &mut api);
    assert_eq!(api.buttons().len(), 2, "one question at a time");
    space.press(32, 1, &api.data("Отмена"), &mut api);
    assert_eq!(api.buttons(), buttons);
    space.press(33, 1, &data, &mut api);
    space.press(34, 1, &api.data("Да, открыть"), &mut api);
    assert_eq!(api.buttons(), buttons[1..]);
    let id8 = label.strip_prefix("Открыть ").unwrap();
    let line = format!("{id8}, открыта в {}", queue::clock(space.now + 34));
    assert!(api.last_text_of_edit().contains(&line));
    assert_eq!(space.closed().len(), 11);
    // The other two, in a message of their own.
    assert_eq!(space.send(35, &mut api), None);
    assert!(
        api.last_text()
            .starts_with("<b>Закрыто 2 сессии на PC-1</b>")
    );
    assert!(!has_queue(&space.dir));
}

#[test]
fn telegram_a_message_waits_no_longer_than_a_minute_for_more() {
    let space = connected("telegram-gather");
    space.unchecked(ONE, 1000);
    space.unchecked(TWO, 950);
    let mut api = Fake::default();
    let base = space.now - 1000;
    let send = |at: u64, api: &mut Fake| send_due(&space.dir, at, PC, api).unwrap();
    assert_eq!(send(base + 55, &mut api), Some(base + 60));
    assert!(api.calls.is_empty());
    assert_eq!(send(base + 61, &mut api), None);
    assert_eq!(api.buttons().len(), 2);
}

#[test]
fn telegram_a_message_not_sent_stays_in_the_queue() {
    let space = connected("telegram-unsent");
    space.close(ONE);
    let mut api = Fake {
        down: Some(Trouble::Network),
        ..Fake::default()
    };
    assert_eq!(
        send_due(&space.dir, space.now + 30, PC, &mut api),
        Err(Trouble::Network)
    );
    assert!(has_queue(&space.dir) && questions(&space.dir).is_empty());
    api.down = None;
    space.send(40, &mut api);
    assert!(!has_queue(&space.dir));
    assert_eq!(questions(&space.dir).len(), 1);
    // Told once, whatever is left in the queue.
    assert!(queue(&space.dir, ONE, Reason::Folder, None));
    let calls = api.calls.len();
    assert_eq!(space.send(80, &mut api), None);
    assert_eq!(api.calls.len(), calls);
}

#[test]
fn telegram_an_unfinished_check_is_told_and_a_lifted_one_is_not() {
    let space = connected("telegram-unfinished");
    let mut api = Fake::default();
    // Still being checked: waited for.
    let mark = space.unchecked(ONE, 10);
    assert!(space.send(100, &mut api).is_some());
    assert!(api.calls.is_empty() && has_queue(&space.dir));
    // Lifted by the check that found it clean.
    fs::remove_file(space.dir.join("state/unchecked").join(&mark)).unwrap();
    space.send(100, &mut api);
    assert!(api.calls.is_empty() && !has_queue(&space.dir));
    // Ended without an answer.
    space.unchecked(TWO, 700);
    space.send(0, &mut api);
    assert!(api.last_text().ends_with("Причина: не удалось проверить"));
    let open = api.data("Открыть");
    // Another event of the same closing is no second message.
    space.unchecked(TWO, 690);
    space.send(100, &mut api);
    assert_eq!(api.texts("sendMessage").len(), 1);
    space.press(101, 1, &open, &mut api);
    space.press(102, 1, &api.data("Да, открыть"), &mut api);
    assert!(space.closed().is_empty());
}

#[test]
fn telegram_a_session_refused_since_is_not_opened_by_an_unfinished_question() {
    let space = connected("telegram-then-refused");
    space.unchecked(ONE, 700);
    let mut api = Fake::default();
    space.send(0, &mut api);
    space.press(1, 1, &api.data("Открыть"), &mut api);
    assert!(hook::refuse(&space.dir, ONE, "deny_paths = /x/acmework"));
    space.press(2, 1, &api.data("Да, открыть"), &mut api);
    assert_eq!(space.closed(), [ONE]);
    assert!(api.last_text_of_edit().contains("Запрос устарел"));
}

#[test]
fn telegram_old_closings_and_those_before_the_connection_are_not_told() {
    let space = connected("telegram-old");
    space.close(ONE);
    let mut api = Fake::default();
    assert_eq!(space.send(12 * 3600 + 5, &mut api), None);
    assert!(api.calls.is_empty() && !has_queue(&space.dir));
    space.unchecked(TWO, 50_000);
    assert_eq!(space.send(0, &mut api), None);
    assert!(api.calls.is_empty() && !has_queue(&space.dir));
}

#[test]
fn telegram_pause_holds_messages_and_commands_answer_the_owner() {
    let space = connected("telegram-commands");
    let mut api = Fake::default();
    let mut number = 0;
    let mut say = |after: u64, text: &str, api: &mut Fake| {
        number += 1;
        space.update(after, said(number, OWNER, "private", OWNER, text), api);
    };
    say(0, "/pause", &mut api);
    assert_eq!(api.last_text(), "Не пишу 8 часов");
    space.close(ONE);
    let until = space.now + 8 * 3600;
    assert_eq!(space.send(30, &mut api), Some(until));
    assert_eq!(api.calls.len(), 1);
    say(31, "/status@acme_bot", &mut api);
    assert_eq!(api.last_text(), "PC-1 на связи. Закрыто сессий: 1");
    say(100, "hello", &mut api);
    say(130, "hello again", &mut api);
    assert_eq!(api.calls.len(), 3, "help for other text, once a minute");
    say(131, "/help", &mut api);
    say(161, "hello", &mut api);
    assert_eq!(api.calls.len(), 5);
    assert!(api.last_text().contains("/pause"));
    // Told after the pause, being younger than twelve hours.
    space.send(8 * 3600, &mut api);
    assert!(api.last_text().contains("Сессия: aaaa1111"));
}

#[test]
fn telegram_an_update_is_done_once() {
    let space = connected("telegram-once");
    let mut api = Fake::default();
    let status = said(7, OWNER, "private", OWNER, "/status");
    space.update(0, status.clone(), &mut api);
    space.update(1, status.clone(), &mut api);
    space.update(2, said(6, OWNER, "private", OWNER, "/status"), &mut api);
    assert_eq!(api.calls.len(), 1);
    assert_eq!(load(&space.dir).unwrap().offset, 8);
    // After a week of silence Telegram numbers anew.
    space.update(
        8 * 86_400,
        said(3, OWNER, "private", OWNER, "/status"),
        &mut api,
    );
    assert_eq!(api.calls.len(), 2);
    assert_eq!(load(&space.dir).unwrap().offset, 4);
}

#[test]
fn telegram_no_message_holds_a_path_a_rule_a_project_or_a_whole_id() {
    for language in ["ru", "en", "fa", "zh-hans", "ja", "ko", "es", "tr", "de"] {
        let space = space("telegram-secrets");
        connect_owner(&space.dir, language);
        let session = "cccc1111-2222-3333-4444-555555555555";
        let rule = "deny_remotes = github.com/acme/secret-project";
        assert!(hook::refuse(&space.dir, session, rule));
        assert!(queue(&space.dir, session, Reason::Repository, None));
        space.close(ONE);
        space.close(TWO);
        let mut api = Fake::default();
        space.send(30, &mut api);
        space.press(31, 1, &api.buttons()[0].1.clone(), &mut api);
        let yes = api.buttons()[1].1.clone();
        space.press(32, 1, &yes, &mut api);
        for (n, text) in ["/status", "/help", "/pause"].iter().enumerate() {
            let number = 10_000 + n as i64;
            space.update(40, said(number, OWNER, "private", OWNER, text), &mut api);
        }
        test(&space.dir, PC, &mut api).unwrap().unwrap();
        let sent: String = api
            .calls
            .iter()
            .map(|(_, body)| json::to_string(body))
            .collect();
        let root = space.dir.parent().unwrap().file_name().unwrap();
        for hidden in [
            root.to_string_lossy().as_ref(),
            "acme",
            "secret-project",
            "deny_",
            "github",
            "cccc1111-2",
            "2222-3333",
            "1111-2222",
        ] {
            assert!(!sent.contains(hidden), "{language}: {hidden} in {sent}");
        }
        assert!(sent.contains("cccc1111"), "{language}");
    }
}

#[test]
fn telegram_the_computers_name_is_escaped() {
    let space = connected("telegram-escape");
    space.close(ONE);
    let mut api = Fake::default();
    send_due(&space.dir, space.now + 30, "<b>&{id}", &mut api).unwrap();
    assert!(api.last_text().contains("Компьютер: &lt;b&gt;&amp;{id}\n"));
}

#[test]
fn telegram_the_page_and_status_never_show_the_key_or_the_account() {
    let space = connected("telegram-view");
    seen_ok(&space.dir, 1_795_000_000);
    seen_trouble(&space.dir, Trouble::Used);
    let shown = view(&space.dir, space.now);
    assert_eq!(shown.str_at("state"), Some("on"));
    assert_eq!(shown.str_at("bot"), Some("acme_bot"));
    assert_eq!(shown.str_at("trouble"), Some("used"));
    let at = time::iso_utc(1_795_000_000);
    assert_eq!(shown.str_at("last_seen"), Some(at.as_str()));
    assert_eq!(shown.get("code"), Some(&Value::Null));
    let account = shown.get("from").unwrap();
    assert_eq!(account.str_at("username"), Some("someone"));
    let line = status_line(&space.dir).unwrap();
    assert!(line.starts_with("telegram: bot @acme_bot connected, last contact "));
    assert!(line.ends_with("another program reads this bot's messages"));
    let all = format!("{}{line}", json::to_string(&shown));
    for hidden in [a_key('1'), "a".repeat(35), OWNER.to_string()] {
        assert!(!all.contains(&hidden), "{all}");
    }
}

#[test]
fn telegram_the_page_is_told_each_stage_of_pairing() {
    let (dir, code) = pairing_state("telegram-stages");
    let mut api = Fake::default();
    let shown = |now: u64| view(&dir, now);
    let left = |v: &Value| num(v, "left");
    let v = shown(100);
    assert_eq!(v.str_at("state"), Some("code"));
    assert_eq!(v.str_at("code"), Some(code.as_str()));
    assert_eq!((left(&v), flag(&v, "expired")), (Some(600), Some(false)));
    let v = shown(700);
    assert_eq!((v.str_at("code"), flag(&v, "expired")), (None, Some(true)));
    take(&dir, 200, said(1, 2, "private", 2, &code), &mut api);
    let v = shown(200);
    assert_eq!(v.str_at("state"), Some("confirm"));
    assert_eq!(v.get("from").unwrap().str_at("name"), Some("Someone"));
    assert_eq!((v.str_at("code"), left(&v)), (None, Some(600)));
    let v = shown(800);
    assert_eq!(v.str_at("state"), Some("code"));
    assert_eq!(flag(&v, "expired"), Some(true));
    assert_eq!(v.get("from"), Some(&Value::Null));
}

#[test]
fn telegram_trouble_is_waited_out_longer_each_time() {
    let mut backoff = Backoff::default();
    let waits: Vec<u64> = (0..9).map(|_| backoff.fail(Trouble::Network)).collect();
    assert_eq!(waits, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
    backoff.clear();
    assert_eq!(backoff.fail(Trouble::Used), 5);
    assert_eq!(backoff.fail(Trouble::Key), 10);
    // No sooner than Telegram asks, and no longer than a day.
    assert_eq!(backoff.fail(Trouble::RateLimit(900)), 900);
    assert_eq!(backoff.fail(Trouble::RateLimit(1)), 40);
    assert_eq!(backoff.fail(Trouble::RateLimit(u64::MAX)), 86_400);
    assert_eq!(Trouble::RateLimit(1).word(), "network");
    assert_eq!(Trouble::Other.word(), "network");
}

/// Plays Telegram to the listener: one answer a long request, then the page
/// disconnects the bot.
struct Play {
    dir: PathBuf,
    updates: Mutex<VecDeque<Result<Value, Trouble>>>,
    calls: Mutex<Vec<(String, Value)>>,
}

struct Player(Arc<Play>);

impl Api for Player {
    fn call(&mut self, method: &str, body: &Value, _: Duration) -> Result<Value, Trouble> {
        let play = &self.0;
        play.calls
            .lock()
            .unwrap()
            .push((method.to_owned(), body.clone()));
        if method != "getUpdates" {
            return Ok(object(vec![("message_id", integer(1))]));
        }
        let next = play.updates.lock().unwrap().pop_front();
        next.unwrap_or_else(|| {
            disconnect(&play.dir, None).unwrap();
            Ok(Value::Arr(Vec::new()))
        })
    }
}

fn run_listener(space: &Space, updates: Vec<Result<Value, Trouble>>) -> Vec<(String, Value)> {
    let play = Arc::new(Play {
        dir: space.dir.clone(),
        updates: Mutex::new(updates.into()),
        calls: Mutex::default(),
    });
    let make = |_: String| -> Box<dyn Api + Send> { Box::new(Player(Arc::clone(&play))) };
    listen(&space.dir, PC, &make, &|| false, Duration::from_millis(5));
    play.calls.lock().unwrap().clone()
}

#[test]
fn telegram_the_listener_sends_answers_and_ends_when_disconnected() {
    let space = connected("telegram-listen");
    space.unchecked(ONE, 700);
    let status = said(1, OWNER, "private", OWNER, "/status");
    let calls = run_listener(&space, vec![Ok(Value::Arr(vec![status]))]);
    let texts: Vec<&str> = calls.iter().filter_map(|(_, b)| b.str_at("text")).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("Сессия: aaaa1111")));
    assert!(texts.iter().any(|t| t.ends_with("Закрыто сессий: 1")));
    let polls: Vec<&Value> = calls
        .iter()
        .filter(|(m, _)| m == "getUpdates")
        .map(|(_, b)| b)
        .collect();
    assert_eq!(polls.len(), 2);
    assert_eq!(num(polls[0], "timeout"), Some(50));
    assert_eq!(signed(polls[1], "offset"), Some(2));
    assert_eq!(
        json::to_string(polls[0].get("allowed_updates").unwrap()),
        "[\"message\",\"callback_query\"]"
    );
    assert!(load(&space.dir).is_none());
}

#[test]
fn telegram_the_listener_does_not_start_for_nothing() {
    let space = connected("telegram-idle");
    let mut state = load(&space.dir).unwrap();
    state.owner = None;
    state.pairing = Some(pairing(100).unwrap());
    save(&space.dir, &state).unwrap();
    assert!(run_listener(&space, Vec::new()).is_empty(), "a dead code");
    connect_owner(&space.dir, "ru");
    let make = |_: String| -> Box<dyn Api + Send> { panic!("replaced: nothing to do") };
    listen(&space.dir, PC, &make, &|| true, Duration::from_millis(5));
}

#[test]
fn telegram_words_are_filled_once() {
    let filled = texts::fill("{a} {b} {c} {", &[("a", "{b}"), ("b", "2")]);
    assert_eq!(filled, "{b} 2 {c} {");
    let ru = texts::of("ru");
    for (n, word) in [(2, "сессии"), (5, "сессий"), (11, "сессий"), (21, "сессия")]
    {
        assert!(ru.group(n).contains(word), "{n}");
    }
    assert!(texts::of("en-GB").group(1).contains("session closed"));
    assert!(texts::of("xx").group(2).contains("sessions closed"));
}
