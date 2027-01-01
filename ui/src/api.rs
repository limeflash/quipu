//! The requests of docs/UI.md part C, as types. The server is the
//! `quipu ui` that served this page, so every address is relative.

use serde::Deserialize;
use serde::de::DeserializeOwned;

/// Why a request gave nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// The server did not answer at all: it stopped, or was closed.
    NotAnswering,
    /// It answered that this browser does not hold the key.
    NoKey,
    /// It answered with a sentence a person can read.
    Said(String),
}

impl Failure {
    pub fn sentence(&self) -> String {
        match self {
            Failure::NotAnswering => crate::i18n::tr("Quipu is not answering").to_string(),
            Failure::NoKey => {
                crate::i18n::tr("This window has no key. Open the address that quipu ui printed")
                    .to_string()
            }
            Failure::Said(text) => text.clone(),
        }
    }
}

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
}

/// `GET path`, read as `T`.
pub async fn get<T: DeserializeOwned>(path: &str) -> Result<T, Failure> {
    let response = gloo_net::http::Request::get(path)
        .send()
        .await
        .map_err(|_| Failure::NotAnswering)?;
    if response.status() == 403 {
        return Err(Failure::NoKey);
    }
    if !response.ok() {
        return Err(Failure::Said(
            response.json::<ErrorBody>().await.map_or_else(
                |_| format!("the server answered {}", response.status()),
                |b| b.error,
            ),
        ));
    }
    response
        .json::<T>()
        .await
        .map_err(|e| Failure::Said(format!("an answer could not be read: {e}")))
}

/// A value made safe to put after `=` in an address.
pub fn enc(text: &str) -> String {
    js_sys::encode_uri_component(text).into()
}

/// A session summary, split into its sections. An empty section is absent.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub goal: Vec<String>,
    pub discoveries: Vec<String>,
    pub accomplished: Vec<String>,
    pub next_steps: Vec<String>,
    pub files: Vec<String>,
}

/// One record (UI.md C.3).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Record {
    pub id: String,
    pub short_id: String,
    pub kind: String,
    /// `captured`, `agent` for one written by hand, or `agent-note` for one
    /// the working agent wrote.
    pub origin: String,
    /// `project` or `user`.
    pub scope: String,
    /// `host/owner/repo`; empty for no project; `@user` for a user record.
    pub project: String,
    pub session: String,
    /// The branch it was learnt on, when not the default one; else empty.
    pub branch: String,
    /// The last day it holds, `YYYY-MM-DD`; empty for most records.
    pub until: String,
    /// The event that ends a temporary record; empty for a lasting one.
    pub ends_when: String,
    /// When a temporary record was last confirmed; absent for a lasting one.
    pub confirmed_at: Option<String>,
    pub written_at: String,
    pub machine: String,
    pub title: String,
    pub what: String,
    pub why: String,
    #[serde(rename = "where")]
    pub place: String,
    pub learned: String,
    pub keywords: Vec<String>,
    pub topic_key: String,
    pub sources: Vec<String>,
    pub recorded_again: u32,
    pub replaces: Vec<String>,
    /// Set: the record is out of date, and this is the one that replaced it.
    pub replaced_by: Option<String>,
    pub deleted: bool,
    /// A second opinion doubted that it is worth keeping.
    pub doubted: bool,
    /// `exact`, `all words`, `any word`, `fragments`; absent outside a search.
    pub found_by: Option<String>,
    pub summary: Option<Summary>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Search {
    pub query: String,
    pub project: Option<String>,
    pub count: usize,
    pub results: Vec<Record>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct KindCount {
    pub kind: String,
    pub count: usize,
}

/// `/api/records`: a page of records, newest first.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Records {
    /// Records on this page.
    pub count: usize,
    /// Records that match the filters, on every page.
    pub total: usize,
    /// How many of each kind match the other filters.
    pub kinds: Vec<KindCount>,
    pub results: Vec<Record>,
    /// Pass as `before` for the next page; absent on the last.
    pub next_before: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Project {
    /// Empty for records outside any repository.
    pub key: String,
    pub records: usize,
    pub sessions: usize,
    pub last_written_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Projects {
    pub projects: Vec<Project>,
}

/// One session (UI.md C.6).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub project: String,
    pub machine: Option<String>,
    pub first_at: Option<String>,
    pub last_at: Option<String>,
    /// `running`, `waiting`, `unfinished`, `done` or `parked`.
    pub state: String,
    pub records: usize,
    pub summary: Option<Summary>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Sessions {
    pub sessions: Vec<Session>,
    pub next_before: Option<String>,
}

/// `/api/sessions/<id>`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SessionDetail {
    pub session: Session,
    pub records: Vec<Record>,
}

/// `/api/user`: the records about the person, rules first.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct User {
    pub count: usize,
    pub results: Vec<Record>,
}

/// `/api/permissions`: what reads like a lasting permission.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Permissions {
    /// Waiting first, then in force, then refused.
    pub permissions: Vec<Permission>,
    /// Saved suggestions that cannot be read.
    pub damaged: u64,
}

impl Permissions {
    pub fn waiting(&self) -> u64 {
        let waiting = self.permissions.iter().filter(|p| p.state == "waiting");
        waiting.count() as u64
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Permission {
    pub id: String,
    /// `waiting`, `in_force` or `refused`.
    pub state: String,
    pub title: String,
    pub what: String,
    /// `@user`, or the key of the project it is a record of.
    pub project: String,
    /// `captured`, `imported`, `agent` or `agent-note`.
    pub origin: String,
    pub session: String,
    pub at: String,
    /// The titles of the rules a yes replaces.
    pub replaces: Vec<String>,
}

/// What erasing a record takes, or took (`POST /api/records/erase-plan`,
/// `/api/records/erase`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ErasePlan {
    /// What goes; the first is the one asked for.
    pub records: Vec<EraseItem>,
    /// What holds the same text and stays.
    pub beside: Vec<EraseItem>,
    pub session: Vec<EraseItem>,
    pub events: u64,
    pub files: Vec<String>,
    /// Names this plan when it is carried out.
    pub seen: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct EraseItem {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub project: String,
    pub versions: u64,
}

/// Imported records that wait for a translation (`GET /api/import/waiting`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ImportWaiting {
    pub count: u64,
    pub command: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Capture {
    pub waiting: usize,
    pub oldest_waiting_at: Option<String>,
    pub parked: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Day {
    pub records: u64,
    pub calls: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub failed_rounds: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SecondOpinion {
    pub name: String,
    pub judged: u64,
    pub doubted: u64,
    /// Its key was refused, when it was.
    pub access: Option<Access>,
}

/// Why a model cannot answer although nothing else is wrong with it: its
/// agent is not signed in on this computer, or its provider refused the key.
/// It stays until the model answers again.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Access {
    /// `signin` or `key`.
    pub kind: String,
    /// When it was last seen.
    pub seen: String,
    /// What the provider or the agent said.
    pub said: String,
    /// `Claude Code` or `Codex` for a model run by an agent; empty otherwise.
    pub agent: String,
    /// The command that signs the agent in or makes a new token, if any.
    pub command: String,
    /// The name of the key or token to replace on the keys box, if any.
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Compression {
    pub last_24h: Day,
    pub second_opinion: Option<SecondOpinion>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Model {
    pub name: String,
    /// `main`, `backup 1`, …
    pub role: String,
    /// `ready`, `waiting` or `switched_off`.
    pub state: String,
    /// When it is tried again; absent when ready.
    pub until: Option<String>,
    pub calls_this_hour: usize,
    pub hourly_limit: Option<usize>,
    pub calls_today: usize,
    pub daily_limit: Option<usize>,
    /// Waiting for a limit of its own to free up, which is no fault.
    pub resting: bool,
    pub detail: String,
    /// When the failure that keeps it waiting was seen.
    pub failed_at: Option<String>,
    /// The usage limit it waits for, when that is why.
    pub limit: Option<Limit>,
    /// Why it cannot answer: not signed in, or its key refused.
    pub access: Option<Access>,
}

/// A provider's usage limit that is spent.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Limit {
    /// `5-hour`, `daily`, `weekly`, `monthly`, or empty when not said.
    pub window: String,
    /// How long that limit lasts; 0 when not known.
    pub seconds: u64,
    pub resets_at: Option<String>,
    /// Where it can be lifted sooner; may be empty.
    pub link: String,
}

impl Status {
    /// How many models, the second opinion among them, cannot get in: not
    /// signed in, or their key refused. Each is a problem of its own.
    pub fn locked(&self) -> usize {
        self.models.iter().filter(|m| m.locked().is_some()).count()
            + usize::from(
                self.compression
                    .second_opinion
                    .as_ref()
                    .is_some_and(|o| o.access.is_some()),
            )
    }

    /// How many records there are. Where a model writes them, an exchange is
    /// only kept until it does; in the other spaces it is the record.
    pub fn kept(&self) -> u64 {
        let by_model = matches!(self.writer.as_str(), "" | "model");
        self.store.as_ref().map_or(0, |store| {
            store.records as u64 + if by_model { 0 } else { store.exchanges as u64 }
        })
    }

    /// No record yet.
    pub fn empty(&self) -> bool {
        self.store.is_some() && self.kept() == 0
    }

    /// The problems to show as such. In an empty space a model that is missing
    /// or silent is a step of the first screen, not a fault.
    pub fn faults(&self) -> impl Iterator<Item = &Problem> {
        let empty = self.empty();
        self.problems
            .iter()
            .filter(move |p| !(empty && p.action.as_deref() == Some("models")))
    }

    /// The space records without a model, so having none is no fault.
    pub fn modelless(&self) -> bool {
        matches!(self.writer.as_str(), "agent" | "exchanges")
    }

    /// Models are set up, and none of them can answer now.
    pub fn none_answers(&self) -> bool {
        !self.models.is_empty() && !self.models.iter().any(Model::usable)
    }
}

impl Model {
    /// Why this model cannot answer, when it is in use and something is in
    /// the way. A model switched off by hand is not asked, so nothing is.
    pub fn locked(&self) -> Option<&Access> {
        self.access.as_ref().filter(|_| self.state != "switched_off")
    }

    /// In use and in order: it can answer now, or rests until its own limit
    /// frees up.
    pub fn usable(&self) -> bool {
        (self.state == "ready" || self.resting) && self.locked().is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Store {
    pub records: usize,
    /// What was asked and answered, kept without a model.
    pub exchanges: usize,
    pub projects: usize,
    pub index_files: usize,
    pub segments_not_indexed: usize,
    pub damaged: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Problem {
    pub what: String,
    /// `security` (leads to that screen), `retry_parked`, `reindex`, or
    /// absent. The buttons of the last two exist, disabled.
    pub action: Option<String>,
}

/// The captured events that wait by plan: for a model's limit or for the
/// next round.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Queue {
    pub events: u64,
    /// When the oldest of them was captured.
    pub since: Option<String>,
    /// When it goes on; absent when nothing waits by plan.
    pub goes_on: Option<String>,
    /// It waits for a limit, not for the next round.
    pub limited: bool,
    /// Imported old sessions that wait until nothing live does, and the
    /// command that takes them out.
    pub old_sessions: u64,
    pub old_sessions_stop: String,
}

/// How sync stands for the space.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Sync {
    /// The kind of store: `folder`.
    pub store: String,
    /// This machine holds the space's key.
    pub paired: bool,
    /// The machines whose records this one has taken.
    pub other_machines: Vec<String>,
    /// When the store was last reached; absent before the first cycle.
    pub last_cycle_at: Option<String>,
}

/// Agents using the memory over the last seven days.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct AgentRecall {
    /// Oldest first, the last is today: `[searches that found something,
    /// followed by opening a record they found]`.
    pub days: Vec<(u64, u64)>,
    /// Prompt reminders to search sent in those days.
    pub reminders: u64,
}

/// `/api/status` (UI.md C.5).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Status {
    pub space: String,
    /// This machine's id in the space, 16 hex characters.
    pub machine: String,
    /// The platform of each machine known: id → `macos`, `windows`, `linux`.
    pub platforms: std::collections::BTreeMap<String, String>,
    pub capture: Capture,
    pub compression: Compression,
    pub recall: AgentRecall,
    pub models: Vec<Model>,
    /// Who writes the records: `model`, `labels`, `agent`, `exchanges`.
    pub writer: String,
    pub queue: Queue,
    /// Absent when the store cannot be read.
    pub store: Option<Store>,
    /// Absent for a space that stays on this machine.
    pub sync: Option<Sync>,
    pub problems: Vec<Problem>,
}

/// One record on the map: the places of its project, kind and machine in
/// the lists of [`Map`], when it was written (Unix seconds), its flags
/// (1: out of date, 2: doubted) and its short id.
pub type Dot = (usize, usize, usize, f64, u8, String);

/// `/api/map`: every live record as one short row, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Map {
    /// Project keys, the one written to most recently first.
    pub projects: Vec<String>,
    pub kinds: Vec<String>,
    pub machines: Vec<String>,
    pub dots: Vec<Dot>,
}

/// `POST path` with a text body, read as `T`.
async fn post<T: DeserializeOwned>(path: &str, body: &str) -> Result<T, Failure> {
    let response = gloo_net::http::Request::post(path)
        .header("Content-Type", "text/plain; charset=utf-8")
        .body(body.to_string())
        .map_err(|_| Failure::NotAnswering)?
        .send()
        .await
        .map_err(|_| Failure::NotAnswering)?;
    if response.status() == 403 {
        return Err(Failure::NoKey);
    }
    if !response.ok() {
        return Err(Failure::Said(format!(
            "the server answered {}",
            response.status()
        )));
    }
    response
        .json::<T>()
        .await
        .map_err(|e| Failure::Said(format!("an answer could not be read: {e}")))
}

#[derive(Deserialize)]
struct Redacted {
    text: String,
}

/// What would be stored of `text`: the same text with its secrets replaced
/// by `[SECRET:kind]`. Nothing is stored by asking.
pub async fn redact(text: &str) -> Result<String, Failure> {
    post::<Redacted>("/api/redact", text).await.map(|r| r.text)
}

/// `/api/block?project=<key>`: what an agent is given at the start of a
/// session in that project.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Block {
    pub project: String,
    /// Characters of the block, and the most it may have.
    pub chars: usize,
    pub budget: usize,
    /// Absent when there is nothing to give.
    pub block: Option<String>,
}

/// `/api/activity`: records written per hour and machine, last 8 days.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Activity {
    pub machines: Vec<String>,
    /// `(start of the hour in Unix seconds, place in machines, records)`.
    pub hours: Vec<(f64, usize, usize)>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DayCalls {
    /// `2026-11-24`, a UTC day.
    pub day: String,
    /// `ollama:deepseek-v4.1-flash`: provider, colon, model.
    pub backend: String,
    pub calls: u64,
    pub input_tokens: u64,
    /// The part of the input the provider served from its cache; always 0
    /// for a provider that does not say.
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

/// `/api/calls`: model calls per day and backend, last 30 days, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Calls {
    pub days: Vec<DayCalls>,
}

/// `/api/refused?address=<remote or key>`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Refused {
    /// The project key the address stands for; absent when it is not one.
    pub key: Option<String>,
    pub refused: bool,
    /// The pattern of the space's list that refuses it.
    pub pattern: Option<String>,
}

/// `/api/closed`: the sessions the fence has closed, newest first.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ClosedSessions {
    /// Folders and repositories the space refuses, as its config has them.
    pub deny_paths: Vec<String>,
    pub deny_remotes: Vec<String>,
    /// All of them; the list may be cut.
    pub count: u64,
    pub sessions: Vec<ClosedSession>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ClosedSession {
    pub id: String,
    pub closed_at: Option<String>,
    /// `refused`, `unknown`, `checking` or `unfinished`.
    pub why: String,
    /// The rule it broke, when that is known.
    pub rule: Option<String>,
    /// Of the last record the memory has of it.
    pub project: Option<String>,
    pub title: Option<String>,
    /// From the agent's own transcript, when it is still there: `claude` or
    /// `codex`, the folder, its name there and the first prompt.
    pub agent: Option<String>,
    pub folder: Option<String>,
    pub name: Option<String>,
    pub prompt: Option<String>,
    /// Nobody asked anything in it: a program started it.
    pub automatic: bool,
}

/// `/api/telegram`: the bot that tells of closed sessions.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Telegram {
    /// `off`, `code` (waiting for it), `confirm` (who sent it?) or `on`.
    pub state: String,
    /// The bot's username, without the `@`.
    pub bot: Option<String>,
    pub code: Option<String>,
    /// Seconds the code still works for.
    pub left: Option<u64>,
    pub expired: bool,
    /// Who sent the code, and later the owner's account.
    pub from: Option<TelegramPerson>,
    pub machine: String,
    pub last_seen: Option<String>,
    /// `network`, `used` or `key`.
    pub trouble: Option<String>,
    pub notify: bool,
    /// Newest first, five at most.
    pub decisions: Vec<TelegramDecision>,
}

/// As they call themselves: not to be trusted, only shown.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct TelegramPerson {
    pub name: Option<String>,
    pub username: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct TelegramDecision {
    /// The start of its id.
    pub session: String,
    pub opened: bool,
    pub at: String,
}

/// `/api/about`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct About {
    pub version: String,
    pub space: String,
    pub data_dir: String,
    pub machine: String,
    /// The language records are written in.
    pub language: String,
    /// Patterns of repositories this space never records.
    pub deny_remotes: Vec<String>,
    /// `service model threshold`, or empty when no second opinion is asked.
    pub second_opinion: String,
    pub event_retention_days: u32,
    pub idle_minutes: u32,
}

/// `GET /api/store`: the space, its store if it has one, and the token every
/// changing request carries.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StoreInfo {
    pub token: String,
    pub space: String,
    /// Any space not named `personal`.
    pub work: bool,
    /// Bytes of the space's log on this machine.
    pub space_bytes: f64,
    pub records: u64,
    pub store: Option<ConnectedStore>,
}

/// The store a space is connected to, and how sync stands.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ConnectedStore {
    /// `s3` or `folder`; `unknown` when the space's line cannot be read.
    pub kind: String,
    pub endpoint: Option<String>,
    pub bucket: Option<String>,
    pub region: Option<String>,
    pub prefix: Option<String>,
    /// The last four characters of the access key ID.
    pub access_key_tail: Option<String>,
    /// Set for a folder.
    pub path: Option<String>,
    pub paired: bool,
    pub other_machines: Vec<String>,
    /// Counted for a folder; absent for a bucket.
    pub used_bytes: Option<f64>,
    pub objects: Option<u64>,
    /// When the store was last reached; absent before the first cycle.
    pub last_cycle_at: Option<String>,
    /// Packs of this machine the store does not hold yet.
    pub pending_packs: u64,
    pub own_packs: u64,
    pub error: Option<StoreError>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StoreError {
    /// `keys`, `gone`, `network` or `other`.
    pub kind: String,
    pub text: String,
}

/// The answer of a check, and of connecting or replacing keys (then with
/// `ok`). It stops at the first failed line: later steps are absent.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Check {
    pub ok: Option<bool>,
    pub lines: Vec<CheckLine>,
    pub found: Option<Found>,
    /// `keys`, `gone`, `network` or `other` when a line failed.
    pub trouble: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct CheckLine {
    /// `reach`, `keys`, `write`, `read`, `list`, `delete` or `contents`.
    pub step: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Found {
    /// `empty`, `this`, `other` or `foreign`.
    pub kind: String,
    pub machines: u64,
    pub packs: u64,
}

/// `GET /api/machines`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Machines {
    pub this: String,
    pub paired: bool,
    /// The space has a store.
    pub store: bool,
    pub space: String,
    pub machines: Vec<Machine>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub id: String,
    pub this: bool,
    pub records: u64,
    /// When its newest record was written.
    pub last_at: Option<String>,
    /// Packs of it this machine has taken; absent for this machine.
    pub received_packs: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PairString {
    pub string: String,
}

/// `POST path` with a JSON body, read as `T`. The requests that change this
/// machine go through here; each body carries the page's token.
pub async fn post_json<T: DeserializeOwned>(
    path: &str,
    body: &serde_json::Value,
) -> Result<T, Failure> {
    let response = gloo_net::http::Request::post(path)
        .json(body)
        .map_err(|_| Failure::NotAnswering)?
        .send()
        .await
        .map_err(|_| Failure::NotAnswering)?;
    if !response.ok() {
        let status = response.status();
        // A refusal says why in a sentence; one without a sentence and with
        // 403 is the missing key of the window.
        return Err(match response.json::<ErrorBody>().await {
            Ok(body) => Failure::Said(body.error),
            Err(_) if status == 403 => Failure::NoKey,
            Err(_) => Failure::Said(format!("the server answered {status}")),
        });
    }
    response
        .json::<T>()
        .await
        .map_err(|e| Failure::Said(format!("an answer could not be read: {e}")))
}

/// The keys the models of a space need (`GET /api/models/keys`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ModelKeys {
    pub token: String,
    pub keys: Vec<ModelKey>,
    pub chain_empty: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ModelKey {
    pub name: String,
    pub label: String,
    pub models: Vec<String>,
    /// Found anywhere: the environment of this program, or the file.
    pub set: bool,
    /// Saved where a hook started by an agent finds it.
    pub in_file: bool,
    /// When a provider last refused it; absent when it was not.
    pub rejected_at: Option<String>,
}

/// The answer to saving one (`POST /api/models/key`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct KeyResult {
    pub ok: bool,
    pub probes: Vec<KeyProbe>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct KeyProbe {
    pub model: String,
    pub ok: bool,
    pub ms: Option<u64>,
    pub said: Option<String>,
}

/// The config's model lines (`GET /api/models/chain`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ChainInfo {
    pub token: String,
    pub lines: Vec<ChainLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ChainLine {
    pub index: usize,
    pub text: String,
    pub kind: String,
    pub model: String,
    /// `kind:model`, as the chain names it.
    pub name: String,
    /// Has options the page may not write (kept as they are).
    pub custom: bool,
}

/// The answer to trying models (`POST /api/models/probe`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProbeAnswer {
    pub results: Vec<ProbeResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProbeResult {
    pub model: String,
    pub ok: bool,
    pub ms: Option<u64>,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub said: Option<String>,
}

/// What Quipu takes on this machine (`GET /api/resources`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Resources {
    /// `macOS`, `Windows`, `Linux`.
    pub os: String,
    pub version: String,
    /// Always three, in this order: `ui`, `mcp`, `background`.
    pub processes: Vec<ProcessKind>,
    pub memory_bytes: f64,
    pub disk: DiskParts,
    /// Records written in each of the last 24 hours, the newest last.
    pub records_by_hour: Vec<usize>,
    /// Model calls and tokens in the last 24 hours.
    pub model_calls: f64,
    pub tokens_in: f64,
    pub tokens_out: f64,
    /// The search index is many times the size of the log it covers.
    pub index_bloated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProcessKind {
    /// `ui` (this page's server), `mcp` (an agent's session), `background`
    /// (a drain or a sync).
    pub kind: String,
    pub count: usize,
    pub rss_bytes: f64,
    pub longest_up_secs: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DiskParts {
    pub index: f64,
    pub log: f64,
    pub state: f64,
    pub queue: f64,
    /// The program's own file.
    pub program: f64,
}

/// The answer to rotating the key (`POST /api/store/rotate`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RotateDone {
    pub ok: bool,
    pub epoch: u32,
    pub packs_written: usize,
    pub versions: usize,
    pub old_deleted: usize,
}

/// The settings the page can change (`GET /api/settings`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SettingsInfo {
    pub token: String,
    pub space: String,
    /// A work space: no second opinion, ever.
    pub work: bool,
    pub language: LanguageInfo,
    /// Who writes the records: `model`, `labels`, `agent`, `exchanges`.
    pub writer: Choice,
    pub pace: Pace,
    pub start_chars: StartChars,
    /// What is kept of the commands of helpers: `full`, `short`, `off`.
    pub helper_commands: Choice,
    /// A session that moves into another project is given its memory.
    pub arrival: bool,
    pub second_opinion: SecondOpinionSetting,
    /// The patterns of the repositories kept out of this memory.
    pub deny: Vec<String>,
}

/// A setting with a few values, as the program reads it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub name: String,
    /// The line of the config as it stands there.
    pub value: String,
    /// Why the line of the config cannot be used, when it cannot.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pace {
    /// 0 is off: a round after every turn.
    pub minutes: u64,
    /// The line of the config as it stands there.
    pub value: String,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StartChars {
    pub value: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LanguageInfo {
    /// The language the records are written in: `en`, `ru`, `de`, `es`.
    pub code: String,
    pub name: String,
    pub options: Vec<LanguageOption>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LanguageOption {
    pub code: String,
    /// In English.
    pub name: String,
    /// In its own language.
    pub native: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SecondOpinionSetting {
    pub on: bool,
    pub service: String,
    pub model: String,
    /// From 0 to 1, as written in the config.
    pub threshold: String,
    /// The services it can come from.
    pub services: Vec<String>,
    /// The service's key is saved (or in the environment).
    pub key_set: bool,
    /// Why the line cannot be used, when it cannot.
    pub problem: Option<String>,
    /// The decision models that were measured, to pick from.
    pub models: Vec<DecisionModel>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DecisionModel {
    pub service: String,
    pub model: String,
    /// What was measured of it, in English.
    pub note: String,
}

/// Where capture is installed (`GET /api/agents`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct AgentsInfo {
    pub token: String,
    pub agents: Vec<AgentInfo>,
    /// Monocode's signed-in accounts: a Claude config directory each.
    pub monocode: Vec<MonocodeAccount>,
}

impl AgentsInfo {
    /// The names of the agents whose sessions this space captures.
    pub fn capturing(&self) -> Vec<String> {
        let agents = self.agents.iter().filter(|a| a.captures).map(|a| a.name.clone());
        let monocode = self.monocode.iter().any(|a| a.captures).then(|| "Monocode".to_string());
        agents.chain(monocode).collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct MonocodeAccount {
    /// The directory's name, `account-<uuid>`.
    pub id: String,
    pub email: String,
    /// When the directory last changed, ISO 8601.
    pub used: String,
    /// The space its hooks write to, when there are any.
    pub space: Option<String>,
    /// That space, when it is not this page's: changed only from there.
    pub elsewhere: Option<String>,
    /// What is behind in it, as a sentence.
    pub outdated: Option<String>,
    pub installed: bool,
    pub any: bool,
    /// Its hooks are whole and write to this page's space.
    pub captures: bool,
    pub hooks: HookCount,
    pub mcp: bool,
    pub paragraph: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct AgentInfo {
    /// `claude-code`, `codex`.
    pub id: String,
    pub name: String,
    /// The instructions file that gets a marked paragraph.
    pub file: String,
    /// All three things are there.
    pub installed: bool,
    /// At least one of them is.
    pub any: bool,
    /// Its hooks are whole and write to this page's space.
    pub captures: bool,
    /// The other space it works for: changed only from there.
    pub elsewhere: Option<String>,
    pub hooks: HookCount,
    pub mcp: bool,
    pub paragraph: bool,
    /// What is behind in it, as a sentence, and the command that repairs it.
    pub outdated: Option<String>,
    pub repair: Option<String>,
}

impl AgentInfo {
    /// Whether what is behind belongs to another space: its repair is a
    /// command there, and this page changes nothing in it.
    pub fn outdated_elsewhere(&self, space: &str) -> bool {
        let here = format!(" --space {space}");
        self.repair.as_ref().is_some_and(|r| !r.ends_with(&here))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct HookCount {
    pub found: usize,
    pub expected: usize,
}

/// The last measurements, read only (`GET /api/quality`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Quality {
    pub taken: String,
    pub source: String,
    pub hook_ms: Vec<HookMs>,
    pub recall: Recall,
    pub audit: RecordAudit,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct HookMs {
    pub what: String,
    pub p50: f64,
    pub p95: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Recall {
    pub questions: u64,
    pub correct: u64,
    pub partial: u64,
    pub wrong: u64,
    pub not_found: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RecordAudit {
    pub records: u64,
    pub useful: u64,
    pub noise: u64,
    pub duplicate: u64,
}

/// The models to pick from (`GET /api/models/available`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Available {
    pub ollama: KindModels,
    #[serde(rename = "ollama-local")]
    pub ollama_local: KindModels,
    pub opencode: KindModels,
    pub claude: KindModels,
    pub codex: KindModels,
    pub efforts: Efforts,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct KindModels {
    pub models: Vec<String>,
    /// The list came from the provider just now (Ollama, OpenCode Go).
    pub live: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Efforts {
    pub ollama: Vec<String>,
    #[serde(rename = "ollama-local")]
    pub ollama_local: Vec<String>,
    pub opencode: Vec<String>,
    pub claude: Vec<String>,
    pub codex: Vec<String>,
}
