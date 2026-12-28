//! Storage and sync: where the sealed packs of this space go, and how the
//! exchange stands. The markup and the style strings follow the design
//! (docs/UI.md) piece for piece; the states come from `/api/store` and
//! the answers of the check.

use std::time::Duration;

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api::{self, Check, ConnectedStore, Failure, PairString, StoreInfo};
use crate::app::{Failed, Screen, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

const WHITE: &str = "#F2F2F3";
const GREEN: &str = "#3DDC6E";
const RED: &str = "#FF6B6B";
const ORANGE: &str = "#FF8A3D";
const YELLOW: &str = "#F5C518";
/// The text of what a failed line said.
const PINK: &str = "#FF9B9B";

/// How long one line of the check takes to resolve on the page.
const STEP_MS: u64 = 750;
/// How often the bar moves while a store is being connected.
const UP_MS: u64 = 180;
/// The store is asked again this often, in seconds: while packs wait to be
/// sent, and otherwise.
const POLL_PENDING: u32 = 3;
const POLL_IDLE: u32 = 20;
/// How long the new pairing string stays on the page once revealed.
const SHOWN_SECS: u32 = 20;
/// What stands in for the string while it is hidden.
const MASKED: &str =
    "•••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••";

const DISABLED: &str = "opacity:.45;cursor:not-allowed";
const PRIMARY: &str = "background:#F2F2F3;color:#0E0F11";

/// A count and its noun, the number written with thousands separators.
fn counted(forms: &'static str, n: u64) -> String {
    tn(forms, n).replacen(&n.to_string(), &fmt::count(n), 1)
}

// ---------------------------------------------------------------------------
// The providers and what each asks for
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Provider {
    R2,
    B2,
    S3,
    Other,
}

const PROVIDERS: [Provider; 4] = [Provider::R2, Provider::B2, Provider::S3, Provider::Other];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    Account,
    Endpoint,
    Region,
    Bucket,
    Prefix,
    Key,
    Secret,
}

/// One step of a provider's instructions. `text` marks its bold parts with
/// `**`; `crumb` and `ctl` are the sketch of where to press, empty for none;
/// `fields` are pasted at this step.
struct Step {
    text: &'static str,
    crumb: &'static str,
    ctl: &'static str,
    fields: &'static [Field],
    policy: bool,
}

const fn step(
    text: &'static str,
    crumb: &'static str,
    ctl: &'static str,
    fields: &'static [Field],
) -> Step {
    Step {
        text,
        crumb,
        ctl,
        fields,
        policy: false,
    }
}

const fn policy_step(text: &'static str) -> Step {
    Step {
        text,
        crumb: "",
        ctl: "",
        fields: &[],
        policy: true,
    }
}

const R2_STEPS: [Step; 4] = [
    step(
        "In the Cloudflare dashboard open **R2 Object Storage** and press **Create bucket**. Any name works.",
        "R2 Object Storage",
        "Create bucket",
        &[Field::Bucket],
    ),
    step(
        "On the same page copy the **Account ID**.",
        "R2 › Overview",
        "Account ID",
        &[Field::Account],
    ),
    step(
        "Open **Manage API tokens**, press **Create API token**, choose **Object Read & Write** and limit it to this one bucket.",
        "R2 › API tokens",
        "Object Read & Write",
        &[],
    ),
    step(
        "Cloudflare shows an **Access Key ID** and a **Secret Access Key** once. Paste both before closing that page.",
        "Token created",
        "Secret Access Key",
        &[Field::Key, Field::Secret],
    ),
];

const B2_STEPS: [Step; 4] = [
    step(
        "In Backblaze open **Buckets** and press **Create a Bucket**. Set the files to **Private**.",
        "B2 › Buckets",
        "Create a Bucket",
        &[Field::Bucket],
    ),
    step(
        "The bucket card shows its **Endpoint**. Copy it. The region is the part after s3.",
        "Bucket card",
        "Endpoint",
        &[Field::Endpoint, Field::Region],
    ),
    step(
        "Open **Application Keys** and press **Add a New Application Key**. Allow this bucket only, with **Read and Write**.",
        "B2 › Application Keys",
        "Read and Write",
        &[],
    ),
    step(
        "**keyID** is the access key ID. **applicationKey** is the secret, shown once.",
        "Key created",
        "applicationKey",
        &[Field::Key, Field::Secret],
    ),
];

const S3_STEPS: [Step; 3] = [
    step(
        "In the S3 console press **Create bucket**. Leave **Block all public access** on, and note the region.",
        "S3 › Buckets",
        "Create bucket",
        &[Field::Bucket, Field::Region],
    ),
    policy_step(
        "In IAM create a user and attach this policy. It allows this one bucket and nothing else.",
    ),
    step(
        "For that user press **Create access key**. Copy the **Access key** and the **Secret access key**.",
        "IAM › Users › Security",
        "Create access key",
        &[Field::Key, Field::Secret],
    ),
];

const OTHER_STEPS: [Step; 3] = [
    step(
        "Make a private bucket and note the address the service gives for S3 access.",
        "",
        "",
        &[Field::Endpoint, Field::Region, Field::Bucket],
    ),
    policy_step(
        "Make a key that can list the bucket and read, write and delete its objects. In S3 terms that is this policy.",
    ),
    step(
        "Paste the ID of the key and its secret.",
        "",
        "",
        &[Field::Key, Field::Secret],
    ),
];

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Provider::R2 => "Cloudflare R2",
            Provider::B2 => "Backblaze B2",
            Provider::S3 => "Amazon S3",
            Provider::Other => tr("Other S3-compatible"),
        }
    }

    /// Where the provider's own pages for these steps are: label and
    /// address. Opened in a new tab, so this page and what is typed stay.
    fn links(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Provider::R2 => &[
                (
                    "Open R2",
                    "https://dash.cloudflare.com/?to=/:account/r2/overview",
                ),
                (
                    "API tokens",
                    "https://dash.cloudflare.com/?to=/:account/r2/api-tokens",
                ),
            ],
            Provider::B2 => &[
                (
                    "Open buckets",
                    "https://secure.backblaze.com/b2_buckets.htm",
                ),
                (
                    "Application keys",
                    "https://secure.backblaze.com/app_keys.htm",
                ),
            ],
            Provider::S3 => &[
                ("Open S3", "https://console.aws.amazon.com/s3/home"),
                ("Open IAM", "https://console.aws.amazon.com/iam/home#/users"),
            ],
            Provider::Other => &[],
        }
    }

    /// The name on the switch.
    fn short(self) -> &'static str {
        match self {
            Provider::Other => tr("Other"),
            _ => self.name(),
        }
    }

    /// What has to be filled before a check can run.
    fn needs(self) -> &'static [Field] {
        use Field::*;
        match self {
            Provider::R2 => &[Account, Bucket, Key, Secret],
            Provider::S3 => &[Region, Bucket, Key, Secret],
            Provider::B2 | Provider::Other => &[Endpoint, Region, Bucket, Key, Secret],
        }
    }

    fn steps(self) -> &'static [Step] {
        match self {
            Provider::R2 => &R2_STEPS,
            Provider::B2 => &B2_STEPS,
            Provider::S3 => &S3_STEPS,
            Provider::Other => &OTHER_STEPS,
        }
    }

    /// Whose bucket an endpoint is, for the name on a connected store.
    fn of_endpoint(endpoint: &str) -> Provider {
        if endpoint.contains(".r2.cloudflarestorage.com") {
            Provider::R2
        } else if endpoint.contains(".backblazeb2.com") {
            Provider::B2
        } else if endpoint.contains(".amazonaws.com") {
            Provider::S3
        } else {
            Provider::Other
        }
    }
}

/// A field's label, the provider's own word for it, its placeholder and
/// the line under it.
fn describe(field: Field, provider: Provider) -> [&'static str; 4] {
    match field {
        Field::Account => [
            tr("Account ID"),
            "",
            tr("32 letters and digits"),
            tr("The endpoint is built from it"),
        ],
        Field::Endpoint => [
            tr("Endpoint"),
            "",
            match provider {
                Provider::B2 => "https://s3.eu-central-003.backblazeb2.com",
                _ => "https://s3.example.com",
            },
            tr("The address of the service, starting with https://"),
        ],
        Field::Region => [
            tr("Region"),
            "",
            match provider {
                Provider::S3 => "eu-central-1",
                Provider::B2 => "eu-central-003",
                _ => "auto",
            },
            match provider {
                Provider::S3 => tr("The endpoint is built from it"),
                _ => tr("As the provider writes it"),
            },
        ],
        Field::Bucket => [
            tr("Bucket name"),
            "",
            "quipu-personal",
            tr("Exactly as the provider shows it"),
        ],
        Field::Prefix => [
            tr("Prefix"),
            tr("optional"),
            "quipu/",
            tr("Only for a bucket shared with other things"),
        ],
        Field::Key => [
            tr("Access key ID"),
            match provider {
                Provider::B2 => tr("Backblaze calls it keyID"),
                _ => "",
            },
            "",
            tr("Not secret. Shown later with all but four characters hidden"),
        ],
        Field::Secret => [
            tr("Secret access key"),
            match provider {
                Provider::B2 => tr("Backblaze calls it applicationKey"),
                _ => "",
            },
            "",
            tr("Kept in a file only you can read. Never shown again, never filled back in"),
        ],
    }
}

/// What is wrong with the shape of a typed value; empty when nothing is.
fn field_error(field: Field, value: &str) -> &'static str {
    if value.is_empty() {
        return "";
    }
    if value.chars().any(char::is_whitespace) {
        return tr("No spaces");
    }
    match field {
        Field::Endpoint => {
            let host = value.strip_prefix("https://").unwrap_or("");
            if host.is_empty() || host.starts_with('/') {
                tr("An endpoint starts with https://")
            } else {
                ""
            }
        }
        Field::Bucket if value.contains('/') => tr("A bucket name has no slash or space"),
        Field::Account if !value.chars().all(|c| c.is_ascii_alphanumeric()) => {
            tr("An account ID is letters and digits only")
        }
        _ => "",
    }
}

/// What is typed into the bucket's fields. One set for every provider, as
/// in the design: switching the provider keeps what was typed.
#[derive(Clone, Copy)]
struct Form {
    account: RwSignal<String>,
    endpoint: RwSignal<String>,
    region: RwSignal<String>,
    bucket: RwSignal<String>,
    prefix: RwSignal<String>,
    key: RwSignal<String>,
    secret: RwSignal<String>,
}

impl Form {
    fn new() -> Self {
        let empty = || RwSignal::new(String::new());
        Form {
            account: empty(),
            endpoint: empty(),
            region: empty(),
            bucket: empty(),
            prefix: empty(),
            key: empty(),
            secret: empty(),
        }
    }

    fn of(&self, field: Field) -> RwSignal<String> {
        match field {
            Field::Account => self.account,
            Field::Endpoint => self.endpoint,
            Field::Region => self.region,
            Field::Bucket => self.bucket,
            Field::Prefix => self.prefix,
            Field::Key => self.key,
            Field::Secret => self.secret,
        }
    }

    /// Filled and of the right shape.
    fn good(&self, field: Field) -> bool {
        self.of(field)
            .with(|v| !v.is_empty() && field_error(field, v).is_empty())
    }

    /// The address requests go to: typed, or built from the account or the
    /// region where the provider's addresses have one shape.
    fn endpoint(&self, provider: Provider) -> String {
        match provider {
            Provider::R2 => self.account.with(|account| {
                if account.is_empty() {
                    String::new()
                } else {
                    format!("https://{account}.r2.cloudflarestorage.com")
                }
            }),
            Provider::S3 => self.region.with(|region| {
                if region.is_empty() {
                    String::new()
                } else {
                    format!("https://s3.{region}.amazonaws.com")
                }
            }),
            Provider::B2 | Provider::Other => self.endpoint.get(),
        }
    }

    /// Every field the provider needs is good, and the prefix is not bad.
    fn ok(&self, provider: Provider) -> bool {
        provider.needs().iter().all(|field| self.good(*field))
            && self
                .prefix
                .with(|v| field_error(Field::Prefix, v).is_empty())
    }

    /// The first step that still has something to paste.
    fn first_todo(&self, provider: Provider) -> Option<usize> {
        provider
            .steps()
            .iter()
            .position(|step| step.fields.iter().any(|field| !self.good(*field)))
    }

    /// The bucket as a request names it. The only place the secret goes.
    fn body(&self, provider: Provider, token: &str) -> Value {
        json!({
            "token": token,
            "kind": "s3",
            "endpoint": self.endpoint(provider),
            "bucket": self.bucket.get(),
            "region": match provider {
                Provider::R2 => "auto".to_string(),
                _ => self.region.get(),
            },
            "prefix": self.prefix.get(),
            "access_key": self.key.get(),
            "secret": self.secret.get(),
        })
    }

    fn forget_keys(&self) {
        self.key.set(String::new());
        self.secret.set(String::new());
    }
}

// ---------------------------------------------------------------------------
// The check
// ---------------------------------------------------------------------------

/// What a line of the check shows.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    Waiting,
    Running,
    Passed,
    Warn,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Holds {
    Empty,
    This,
    Other,
    Foreign,
}

/// The answer of a check, read into the four lines the page draws.
#[derive(Debug, Clone, PartialEq)]
struct Outcome {
    /// The line that failed.
    fail_at: Option<usize>,
    /// What the failed line said, and the usual cause where one is known.
    said: String,
    cause: &'static str,
    holds: Option<Holds>,
    machines: u64,
    packs: u64,
    /// The request itself was refused: no line ran at all.
    refused: bool,
}

const REACH_CAUSE: &str = "Usual cause: a typo in the address, or this machine is offline";
const KEYS_CAUSE: &str = "Usual cause: the ID and the secret come from two different keys, the secret was cut when pasted, or the key was deleted at the provider";
const GONE_CAUSE: &str = "It was deleted or renamed at the provider. Nothing is lost here: connect a new bucket and everything is uploaded again";

impl Outcome {
    /// `current`: the check was of the store this space is connected to.
    fn of(check: &Check, current: bool) -> Self {
        // reach → 1st line, keys → 2nd, write, read, list and delete → 3rd,
        // contents → 4th.
        let line_of = |step: &str| match step {
            "reach" => 0,
            "keys" => 1,
            "contents" => 3,
            _ => 2,
        };
        let holds = check.found.as_ref().map(|found| match found.kind.as_str() {
            "this" => Holds::This,
            "other" => Holds::Other,
            "foreign" => Holds::Foreign,
            _ => Holds::Empty,
        });
        let failed = check.lines.iter().find(|line| !line.ok);
        let (fail_at, said) = match failed {
            Some(line) => (Some(line_of(&line.step)), line.detail.clone()),
            None if holds == Some(Holds::Other) => {
                (Some(3), tr("The store holds another space").to_string())
            }
            // No line failed and the answer still ends early.
            None if holds.is_none() => (
                Some(check.lines.last().map_or(0, |line| line_of(&line.step))),
                tr("The check stopped before it finished").to_string(),
            ),
            None => (None, String::new()),
        };
        let trouble = check.trouble.as_deref();
        let cause = match (fail_at, trouble) {
            (Some(_), Some("gone")) if current => tr(GONE_CAUSE),
            (Some(0), Some("network")) => tr(REACH_CAUSE),
            (Some(1), _) => tr(KEYS_CAUSE),
            _ => "",
        };
        Outcome {
            fail_at,
            said,
            cause,
            holds,
            machines: check.found.as_ref().map_or(0, |found| found.machines),
            packs: check.found.as_ref().map_or(0, |found| found.packs),
            refused: false,
        }
    }

    fn refused(sentence: String) -> Self {
        Outcome {
            fail_at: None,
            said: sentence,
            cause: "",
            holds: None,
            machines: 0,
            packs: 0,
            refused: true,
        }
    }
}

/// A check on the page: `shown` lines have resolved; `stop` when it ended on
/// a failed line. The answer comes whole, so until it is here the first
/// line runs, and after that the lines resolve one by one.
#[derive(Debug, Clone, PartialEq)]
struct Chk {
    shown: usize,
    stop: bool,
    outcome: Option<Outcome>,
}

impl Chk {
    fn done(&self) -> bool {
        self.shown >= 4
    }

    fn running(&self) -> bool {
        !self.done() && !self.stop
    }

    fn mark(&self, j: usize) -> Mark {
        let outcome = self.outcome.as_ref();
        let fail_at = outcome.and_then(|o| o.fail_at);
        if fail_at == Some(j) && (self.shown > j || (self.shown == j && self.stop)) {
            Mark::Failed
        } else if j < self.shown {
            if j == 3 && outcome.is_some_and(|o| o.holds == Some(Holds::Foreign)) {
                Mark::Warn
            } else {
                Mark::Passed
            }
        } else if j == self.shown && !self.stop {
            Mark::Running
        } else {
            Mark::Waiting
        }
    }

    /// One more line resolves, once the answer is here.
    fn advance(&mut self) {
        let Some(outcome) = &self.outcome else {
            return;
        };
        if !self.running() {
            return;
        }
        if outcome.fail_at == Some(self.shown) {
            self.stop = true;
        } else {
            self.shown += 1;
        }
    }

    /// The whole answer at once, with nothing left to resolve.
    fn settled(outcome: Outcome) -> Self {
        Chk {
            // A refused request resolved no line at all.
            shown: if outcome.refused {
                0
            } else {
                outcome.fail_at.unwrap_or(4)
            },
            stop: outcome.fail_at.is_some() || outcome.refused,
            outcome: Some(outcome),
        }
    }
}

/// One of the four lines as it is drawn, in the pills and in the list.
struct Line {
    mark: Mark,
    label: String,
    short: &'static str,
    /// Set when the line has something to say: it failed, or it warns.
    open: bool,
    said: String,
    cause: &'static str,
}

impl Line {
    fn glyph(&self) -> &'static str {
        match self.mark {
            Mark::Passed | Mark::Warn => "●",
            Mark::Failed => "×",
            Mark::Running => "◐",
            Mark::Waiting => "○",
        }
    }

    fn mark_style(&self) -> String {
        format!(
            "color:{}",
            match self.mark {
                Mark::Passed => GREEN,
                Mark::Warn => YELLOW,
                Mark::Failed => RED,
                Mark::Running => WHITE,
                Mark::Waiting => "#5C5D63",
            }
        )
    }

    /// The color of the line's words.
    fn text_color(&self) -> &'static str {
        match self.mark {
            Mark::Waiting => "#85868C",
            Mark::Failed => RED,
            _ => WHITE,
        }
    }
}

/// Line `j` of a check. `folder`: the store is a folder, which has neither
/// an address nor keys; `current`: it is the connected store.
fn line(chk: &Option<Chk>, j: usize, folder: bool, current: bool) -> Line {
    let mark = chk.as_ref().map_or(Mark::Waiting, |c| c.mark(j));
    let outcome = chk.as_ref().and_then(|c| c.outcome.as_ref());
    let holds = outcome.and_then(|o| o.holds);
    let holds_what = || {
        if folder {
            tr("What the folder holds")
        } else {
            tr("What the bucket holds")
        }
    };
    let resolved = !matches!(mark, Mark::Waiting | Mark::Running);
    let label = match j {
        0 if folder => tr("The folder is there").to_string(),
        0 => tr("The address answers").to_string(),
        1 if folder => tr("This machine may use it").to_string(),
        1 => tr("The keys are accepted").to_string(),
        2 if folder => tr("Can write a file, read it back, list and delete it").to_string(),
        2 => tr("Can write an object, read it back, list and delete it").to_string(),
        _ if !resolved => holds_what().to_string(),
        _ => match (holds, outcome) {
            (Some(Holds::This), Some(o)) => tf(
                "Holds this space already: found {machines} {machine_word}, {packs} {pack_word}",
                &[
                    ("machines", fmt::count(o.machines)),
                    ("machine_word", tn("machine|machines", o.machines)),
                    ("packs", fmt::count(o.packs)),
                    ("pack_word", tn("pack|packs", o.packs)),
                ],
            ),
            (Some(Holds::Foreign), _) => tr("Holds files that are not Quipu’s").to_string(),
            (Some(Holds::Empty), _) => if folder {
                tr("The folder is empty")
            } else {
                tr("The bucket is empty")
            }
            .to_string(),
            _ => holds_what().to_string(),
        },
    };
    let short = match j {
        0 if folder => tr("Folder is there"),
        0 => tr("Address answers"),
        1 if folder => tr("May be used"),
        1 => tr("Keys accepted"),
        2 => tr("Write, read, list, delete"),
        _ if matches!(mark, Mark::Passed | Mark::Warn) => match holds {
            Some(Holds::This) => tr("Holds this space"),
            Some(Holds::Foreign) => tr("Holds other files"),
            _ => tr("Empty"),
        },
        _ => tr("What it holds"),
    };
    let (said, cause) = match (mark, outcome) {
        (Mark::Warn, _) => (
            tr("Quipu writes only under its own prefix and never touches the rest").to_string(),
            if current {
                ""
            } else {
                tr("Tick the box below to connect anyway")
            },
        ),
        (Mark::Failed, Some(o)) => (o.said.clone(), o.cause),
        _ => (String::new(), ""),
    };
    Line {
        mark,
        label,
        short,
        open: matches!(mark, Mark::Failed | Mark::Warn),
        said,
        cause,
    }
}

/// Runs checks and holds the one on the page.
#[derive(Clone, Copy)]
struct Checker {
    chk: RwSignal<Option<Chk>>,
    /// Counts the checks started, so that the answer of one that was since
    /// thrown away changes nothing.
    run: RwSignal<u32>,
    timer: StoredValue<Option<IntervalHandle>, LocalStorage>,
}

impl Checker {
    fn new() -> Self {
        Checker {
            chk: RwSignal::new(None),
            run: RwSignal::new(0),
            timer: StoredValue::new_local(None),
        }
    }

    fn stop_timer(&self) {
        if let Some(handle) = self.timer.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    }

    /// Throws the check away, running or not.
    fn reset(&self) {
        self.stop_timer();
        self.run.update_untracked(|n| *n += 1);
        self.chk.set(None);
    }

    fn step(&self) {
        let mut finished = false;
        self.chk.try_update(|chk| {
            if let Some(chk) = chk {
                chk.advance();
                finished = !chk.running();
            }
        });
        if finished {
            self.stop_timer();
        }
    }

    /// Asks `/api/store/check` and lets the lines resolve.
    fn start(self, body: Value, current: bool) {
        self.reset();
        let run = self.run.get_untracked();
        self.chk.set(Some(Chk {
            shown: 0,
            stop: false,
            outcome: None,
        }));
        let handle = set_interval_with_handle(move || self.step(), Duration::from_millis(STEP_MS));
        self.timer.set_value(handle.ok());
        leptos::task::spawn_local(async move {
            let answer = api::post_json::<Check>("/api/store/check", &body).await;
            if self.run.try_get_untracked() != Some(run) {
                return;
            }
            match answer {
                Ok(check) => {
                    self.chk.update(|chk| {
                        if let Some(chk) = chk {
                            chk.outcome = Some(Outcome::of(&check, current));
                        }
                    });
                    self.step();
                }
                Err(failure) => self.refuse(failure),
            }
        });
    }

    /// Shows an answer that is already whole: the check a connect ran.
    fn settle(&self, check: &Check, current: bool) {
        self.reset();
        self.chk
            .set(Some(Chk::settled(Outcome::of(check, current))));
    }

    fn refuse(&self, failure: Failure) {
        self.reset();
        self.chk
            .set(Some(Chk::settled(Outcome::refused(failure.sentence()))));
    }

    fn done(&self) -> bool {
        self.chk.with(|c| c.as_ref().is_some_and(Chk::done))
    }

    fn failed(&self) -> bool {
        self.chk.with(|c| c.as_ref().is_some_and(|c| c.stop))
    }

    fn running(&self) -> bool {
        self.chk.with(|c| c.as_ref().is_some_and(Chk::running))
    }

    fn holds(&self) -> Option<Holds> {
        self.chk.with(|c| {
            c.as_ref()
                .and_then(|c| c.outcome.as_ref())
                .and_then(|o| o.holds)
        })
    }

    /// The store holds files of something else: connecting takes a tick.
    fn need_tick(&self) -> bool {
        self.done() && self.holds() == Some(Holds::Foreign)
    }
}

// ---------------------------------------------------------------------------
// What the screen holds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Bucket,
    Folder,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Panel {
    Check,
    Keys,
    Rotate,
    Disconnect,
}

/// Where a rotation of the key stands.
#[derive(Debug, Clone, PartialEq)]
enum Rotation {
    Idle,
    Working,
    Done(api::RotateDone),
    /// The server's sentence.
    Failed(String),
    /// A sync is running; the server refused with 409.
    Busy,
}

/// The panel that rotates the key of the space. Its signals live as long as
/// the screen; what is secret in them is cleared when the panel closes.
#[derive(Clone, Copy)]
struct Rotate {
    /// What is typed to confirm.
    name: RwSignal<String>,
    phase: RwSignal<Rotation>,
    /// How far the bar has crept, 0 to 100. The server gives no progress.
    up: RwSignal<f64>,
    up_timer: StoredValue<Option<IntervalHandle>, LocalStorage>,
    /// The new pairing string, only while shown.
    string: RwSignal<Option<String>>,
    left: RwSignal<u32>,
    asking: RwSignal<bool>,
    refused: RwSignal<Option<String>>,
    copied: RwSignal<bool>,
    countdown: StoredValue<Option<IntervalHandle>, LocalStorage>,
}

impl Rotate {
    fn new() -> Self {
        Rotate {
            name: RwSignal::new(String::new()),
            phase: RwSignal::new(Rotation::Idle),
            up: RwSignal::new(0.0),
            up_timer: StoredValue::new_local(None),
            string: RwSignal::new(None),
            left: RwSignal::new(0),
            asking: RwSignal::new(false),
            refused: RwSignal::new(None),
            copied: RwSignal::new(false),
            countdown: StoredValue::new_local(None),
        }
    }

    fn stop_up(&self) {
        if let Some(handle) = self.up_timer.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    }

    fn stop_countdown(&self) {
        if let Some(handle) = self.countdown.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    }

    /// The string goes off the page.
    fn hide(&self) {
        self.stop_countdown();
        let _ = self.string.try_set(None);
        let _ = self.left.try_set(0);
        let _ = self.copied.try_set(false);
    }

    /// The panel is closed: no typed name, no string. A rotation still
    /// running is left alone, its answer is on its way.
    fn clear(&self) {
        self.hide();
        let _ = self.name.try_set(String::new());
        let _ = self.refused.try_set(None);
        if self.phase.try_get_untracked() != Some(Rotation::Working) {
            let _ = self.phase.try_set(Rotation::Idle);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Trouble {
    Keys,
    Gone,
    Network,
    Other,
}

/// Everything the pieces of the screen share. The signals live as long as
/// the screen, so an answer of the server changes values and never rebuilds
/// a field somebody is typing in.
#[derive(Clone, Copy)]
struct State {
    /// The last good answer of `/api/store`.
    info: RwSignal<Option<StoreInfo>>,
    failure: RwSignal<Option<Failure>>,
    /// Goes up with every answer, so that "2 min ago" is said anew.
    beat: RwSignal<u32>,
    store: Memo<Option<ConnectedStore>>,
    trouble: Memo<Option<Trouble>>,
    first_up: Memo<bool>,
    /// The store was connected from this page, just now.
    fresh: RwSignal<bool>,
    kind: RwSignal<Option<Kind>>,
    provider: RwSignal<Provider>,
    form: Form,
    more: RwSignal<bool>,
    show_secret: RwSignal<bool>,
    /// The field the cursor is in.
    focus: RwSignal<Option<Field>>,
    checker: Checker,
    /// "Connect anyway" is ticked.
    tick: RwSignal<bool>,
    connecting: RwSignal<bool>,
    /// How far the bar under the check has moved, 0 to 100.
    up: RwSignal<f64>,
    up_timer: StoredValue<Option<IntervalHandle>, LocalStorage>,
    folder: RwSignal<String>,
    panel: RwSignal<Option<Panel>>,
    new_key: RwSignal<String>,
    new_secret: RwSignal<String>,
    keys_busy: RwSignal<bool>,
    /// Why the new keys were not taken.
    keys_said: RwSignal<String>,
    disconnecting: RwSignal<bool>,
    rotate: Rotate,
}

impl State {
    fn token(&self) -> String {
        self.info
            .with_untracked(|info| info.as_ref().map(|i| i.token.clone()))
            .unwrap_or_default()
    }

    fn is_folder(&self) -> bool {
        self.store
            .with(|s| s.as_ref().is_some_and(|s| s.kind == "folder"))
    }

    fn connected(&self) -> bool {
        self.store.with(Option::is_some)
    }

    /// Connected, and the first upload is over.
    fn settled(&self) -> bool {
        self.connected() && !self.first_up.get()
    }

    fn others(&self) -> Vec<String> {
        self.store.with(|s| {
            s.as_ref()
                .map(|s| s.other_machines.clone())
                .unwrap_or_default()
        })
    }

    /// The name of the bucket, or the path of the folder.
    fn address(&self) -> String {
        self.store.with(|s| {
            s.as_ref()
                .and_then(|s| s.path.clone().or_else(|| s.bucket.clone()))
                .unwrap_or_default()
        })
    }

    /// `Folder`, or whose bucket it is.
    fn store_name(&self) -> &'static str {
        self.store.with(|s| match s {
            Some(s) if s.kind == "folder" => tr("Folder"),
            Some(s) => Provider::of_endpoint(s.endpoint.as_deref().unwrap_or("")).name(),
            None => tr("None yet"),
        })
    }

    fn can_connect(&self) -> bool {
        self.checker.done()
            && !self.checker.failed()
            && (!self.checker.need_tick() || self.tick.get())
    }

    /// The form changed: what was checked is no longer what is typed.
    fn edited(&self) {
        self.checker.reset();
        self.tick.set(false);
    }

    fn stop_up(&self) {
        if let Some(handle) = self.up_timer.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    }
}

async fn load(st: State) {
    match api::get::<StoreInfo>("/api/store").await {
        Ok(info) => {
            let _ = st.failure.try_set(None);
            let _ = st.info.try_set(Some(info));
            let _ = st.beat.try_update(|n| *n += 1);
        }
        Err(failure) => {
            let _ = st.failure.try_set(Some(failure));
        }
    }
}

/// Connects the store `body` names. What the server's own check found is
/// shown like a check; a good answer is followed by the store's new state.
fn connect(st: State, mut body: Value) {
    if st.connecting.get_untracked() {
        return;
    }
    body["anyway"] = Value::Bool(st.tick.get_untracked());
    st.connecting.set(true);
    st.up.set(0.0);
    st.stop_up();
    // The bar moves toward its end and never claims to have reached it:
    // the request does not say how far it is.
    let handle = set_interval_with_handle(
        move || {
            let _ = st.up.try_update(|up| *up += (100.0 - *up) * 0.06);
        },
        Duration::from_millis(UP_MS),
    );
    st.up_timer.set_value(handle.ok());
    leptos::task::spawn_local(async move {
        let answer = api::post_json::<Check>("/api/store/connect", &body).await;
        drop(body);
        match answer {
            Ok(check) if check.ok == Some(true) => {
                st.form.forget_keys();
                st.show_secret.set(false);
                st.fresh.set(true);
                st.panel.set(None);
                load(st).await;
                st.checker.reset();
                st.tick.set(false);
            }
            Ok(check) => {
                st.checker.settle(&check, false);
                st.tick.set(false);
            }
            Err(failure) => st.checker.refuse(failure),
        }
        st.stop_up();
        st.connecting.set(false);
    });
}

fn replace_keys(st: State) {
    if st.keys_busy.get_untracked() {
        return;
    }
    let body = json!({
        "token": st.token(),
        "access_key": st.new_key.get_untracked().trim(),
        "secret": st.new_secret.get_untracked().trim(),
    });
    st.keys_busy.set(true);
    st.keys_said.set(String::new());
    leptos::task::spawn_local(async move {
        let answer = api::post_json::<Check>("/api/store/keys", &body).await;
        drop(body);
        match answer {
            Ok(check) if check.ok == Some(true) => {
                st.new_key.set(String::new());
                st.new_secret.set(String::new());
                st.panel.set(None);
                load(st).await;
            }
            Ok(check) => {
                let outcome = Outcome::of(&check, false);
                st.keys_said.set(if outcome.said.is_empty() {
                    tr("The check of the new keys did not pass").to_string()
                } else {
                    outcome.said
                });
            }
            Err(failure) => st.keys_said.set(failure.sentence()),
        }
        st.keys_busy.set(false);
    });
}

fn disconnect(st: State) {
    if st.disconnecting.get_untracked() {
        return;
    }
    let body = json!({ "token": st.token() });
    st.disconnecting.set(true);
    leptos::task::spawn_local(async move {
        match api::post_json::<Value>("/api/store/disconnect", &body).await {
            Ok(_) => {
                st.fresh.set(false);
                st.kind.set(None);
                st.panel.set(None);
                st.checker.reset();
                load(st).await;
            }
            Err(failure) => {
                st.panel.set(Some(Panel::Check));
                st.checker.refuse(failure);
            }
        }
        st.disconnecting.set(false);
    });
}

/// Rotates the key of the space, once the name has been typed. It writes
/// everything again, so the answer can take a long while.
fn rotate(st: State) {
    let r = st.rotate;
    if r.phase.get_untracked() == Rotation::Working {
        return;
    }
    let name = r.name.get_untracked();
    let space = st
        .info
        .with_untracked(|info| info.as_ref().map(|i| i.space.clone()))
        .unwrap_or_default();
    if space.is_empty() || name != space {
        return;
    }
    let body = json!({ "token": st.token(), "name": name });
    r.hide();
    r.refused.set(None);
    r.phase.set(Rotation::Working);
    r.up.set(0.0);
    r.stop_up();
    // The bar creeps toward its end and never reaches it: the request says
    // nothing of how far it is.
    let handle = set_interval_with_handle(
        move || {
            let _ = r.up.try_update(|up| *up += (100.0 - *up) * 0.02);
        },
        Duration::from_millis(UP_MS),
    );
    r.up_timer.set_value(handle.ok());
    leptos::task::spawn_local(async move {
        let answer = api::post_json::<api::RotateDone>("/api/store/rotate", &body).await;
        drop(body);
        r.stop_up();
        let next = match answer {
            Ok(done) if !done.ok => Rotation::Failed(tr("The key was not rotated").to_string()),
            Ok(done) => Rotation::Done(done),
            // post_json hands over the sentence, not the status: the 409
            // is known by what it says.
            Err(Failure::Said(said)) if said.to_lowercase().contains("sync is running") => {
                Rotation::Busy
            }
            Err(failure) => Rotation::Failed(failure.sentence()),
        };
        let done = matches!(next, Rotation::Done(_));
        let _ = r.phase.try_set(next);
        if done {
            load(st).await;
        }
        // The panel was left while this ran: the result is not kept here.
        if st.panel.try_get_untracked().flatten() != Some(Panel::Rotate) {
            r.clear();
        }
    });
}

/// Fetches the new pairing string, or takes it off the page again.
fn reveal_rotated(st: State) {
    let r = st.rotate;
    if r.string.with_untracked(Option::is_some) {
        r.hide();
        return;
    }
    if r.asking.get_untracked() {
        return;
    }
    let token = st.token();
    r.asking.set(true);
    r.refused.set(None);
    leptos::task::spawn_local(async move {
        let shown =
            api::post_json::<PairString>("/api/pair/show", &json!({ "token": token })).await;
        let _ = r.asking.try_set(false);
        // Closed while the answer was on its way: it is not kept.
        if st.panel.try_get_untracked().flatten() != Some(Panel::Rotate) {
            return;
        }
        match shown {
            Ok(shown) => {
                r.hide();
                r.string.set(Some(shown.string));
                r.left.set(SHOWN_SECS);
                let handle = set_interval_with_handle(
                    move || {
                        let now = r.left.try_get_untracked().unwrap_or(0).saturating_sub(1);
                        if now == 0 {
                            r.hide();
                        } else {
                            let _ = r.left.try_set(now);
                        }
                    },
                    Duration::from_secs(1),
                );
                r.countdown.set_value(handle.ok());
            }
            Err(why) => r.refused.set(Some(why.sentence())),
        }
    });
}

/// Opens the list of the check under the connected store and runs it.
fn check_again(st: State) {
    st.panel.set(Some(Panel::Check));
    st.checker
        .start(json!({ "token": st.token(), "current": true }), true);
}

fn copy(text: &str) {
    let _ = window().navigator().clipboard().write_text(text);
}

/// The bar of an upload: `n` pieces, the first `frac` of them lit.
fn bar(frac: f64, n: usize) -> impl IntoView {
    let lit = (frac * n as f64).round() as usize;
    (0..n)
        .map(|j| {
            let color = if j < lit { "#4C8DFF" } else { "#303136" };
            view! {
                <span style=format!("flex:1;height:4px;border-radius:1px;transition:background .2s;background:{color}")></span>
            }
        })
        .collect_view()
}

/// `https://9f2c…d8e3.r2.cloudflarestorage.com`: an endpoint whose first
/// part is a long id, with the middle of the id left out.
fn short_endpoint(endpoint: &str) -> String {
    let Some(rest) = endpoint.strip_prefix("https://") else {
        return endpoint.to_string();
    };
    let id = rest
        .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .unwrap_or(rest.len());
    if id < 32 {
        return endpoint.to_string();
    }
    format!(
        "https://{}…{}{}",
        &rest[..4],
        &rest[id - 4..id],
        &rest[id..]
    )
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

#[component]
pub fn Storage() -> impl IntoView {
    let info = RwSignal::new(None::<StoreInfo>);
    let fresh = RwSignal::new(false);
    let store = Memo::new(move |_| info.with(|i| i.as_ref().and_then(|i| i.store.clone())));
    let trouble = Memo::new(move |_| {
        store.with(|s| {
            let error = s.as_ref()?.error.as_ref()?;
            Some(match error.kind.as_str() {
                "keys" => Trouble::Keys,
                "gone" => Trouble::Gone,
                "network" => Trouble::Network,
                _ => Trouble::Other,
            })
        })
    });
    // Packs waiting right after connecting are the first upload. Later a
    // pack or two wait between cycles, and that is not one.
    let first_up = Memo::new(move |_| {
        store.with(|s| {
            s.as_ref().is_some_and(|s| {
                s.pending_packs != 0
                    && s.error.is_none()
                    && (fresh.get() || s.last_cycle_at.is_none())
            })
        })
    });
    let st = State {
        info,
        failure: RwSignal::new(None),
        beat: RwSignal::new(0),
        store,
        trouble,
        first_up,
        fresh,
        kind: RwSignal::new(None),
        provider: RwSignal::new(Provider::R2),
        form: Form::new(),
        more: RwSignal::new(false),
        show_secret: RwSignal::new(false),
        focus: RwSignal::new(None),
        checker: Checker::new(),
        tick: RwSignal::new(false),
        connecting: RwSignal::new(false),
        up: RwSignal::new(0.0),
        up_timer: StoredValue::new_local(None),
        folder: RwSignal::new(String::new()),
        panel: RwSignal::new(None),
        new_key: RwSignal::new(String::new()),
        new_secret: RwSignal::new(String::new()),
        keys_busy: RwSignal::new(false),
        keys_said: RwSignal::new(String::new()),
        disconnecting: RwSignal::new(false),
        rotate: Rotate::new(),
    };
    // Whatever closes the panel, the typed name and the string go with it.
    Effect::new(move |_| {
        if st.panel.get() != Some(Panel::Rotate) {
            st.rotate.clear();
        }
    });

    leptos::task::spawn_local(load(st));
    let since = StoredValue::new(0u32);
    let poll = set_interval_with_handle(
        move || {
            let pending = st
                .store
                .with_untracked(|s| s.as_ref().is_some_and(|s| s.pending_packs != 0));
            let every = if pending { POLL_PENDING } else { POLL_IDLE };
            since.update_value(|n| *n += 1);
            if since.get_value() >= every {
                since.set_value(0);
                leptos::task::spawn_local(load(st));
            }
        },
        Duration::from_secs(1),
    );
    on_cleanup(move || {
        if let Ok(handle) = poll {
            handle.clear();
        }
        st.checker.stop_timer();
        st.stop_up();
        st.rotate.stop_up();
        st.rotate.stop_countdown();
    });

    let loaded = Memo::new(move |_| st.info.with(Option::is_some));
    let connected = Memo::new(move |_| st.connected());

    view! {
        <Show
            when=move || loaded.get()
            fallback=move || st.failure.get().map(|failure| view! { <Failed failure=failure/> })
        >
            <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px">
                {diagram(st)}
                <Show when=move || !connected.get()>{setup(st)}</Show>
                <Show when=move || connected.get()>{connected_store(st)}</Show>
            </div>
        </Show>
    }
}

/// The square beside the title, and the alert's: the state of the store.
fn state_square(st: State) -> String {
    let fill = match (st.trouble.get(), st.connected()) {
        (Some(Trouble::Network), _) => format!("background:{ORANGE}"),
        (Some(_), _) => format!("background:{RED}"),
        (None, true) => format!("background:{GREEN}"),
        (None, false) => "border:1px solid #85868C".to_string(),
    };
    format!("width:8px;height:8px;border-radius:2px;flex:none;box-sizing:border-box;{fill}")
}

/// The dots between two boxes: lit one after another when the link is in
/// use, grey when it is not.
fn link(on: Memo<bool>, color: &'static str, first_ms: u32) -> impl IntoView {
    (0..9u32)
        .map(|j| {
            let delay = first_ms + j * 70;
            view! {
                <span
                    class="px"
                    style=move || {
                        if on.get() {
                            format!("width:4px;height:4px;border-radius:1px;animation-delay:{delay}ms;background:{color}")
                        } else {
                            format!("width:4px;height:4px;border-radius:1px;animation-delay:{delay}ms;background:#303136;animation:none")
                        }
                    }
                ></span>
            }
        })
        .collect_view()
}

/// The title, and the three boxes: this machine, the store, the others.
fn diagram(st: State) -> impl IntoView {
    let to_store = Memo::new(move |_| st.connected() && st.trouble.get().is_none());
    let to_others =
        Memo::new(move |_| st.settled() && st.trouble.get().is_none() && !st.others().is_empty());
    let state_words = move || match st.trouble.get() {
        Some(Trouble::Keys) => tr("The keys are no longer accepted"),
        Some(Trouble::Gone) if st.is_folder() => tr("The folder is gone"),
        Some(Trouble::Gone) => tr("The bucket is gone"),
        Some(Trouble::Network) => tr("No network. Local work continues"),
        Some(Trouble::Other) => tr("The last cycle failed"),
        None if !st.connected() => tr("No store"),
        None if st.first_up.get() => tr("Connected, first upload running"),
        None => tr("Connected and in sync"),
    };
    let work = move || st.info.with(|i| i.as_ref().is_some_and(|i| i.work));
    let records = move || {
        let n = st.info.with(|i| i.as_ref().map_or(0, |i| i.records));
        counted("{n} record|{n} records", n)
    };
    let paired = move || st.settled() && !st.others().is_empty();
    let other_name = move || {
        if !st.connected() {
            tr("Not reachable").to_string()
        } else if paired() {
            tf("{n} paired", &[("n", st.others().len().to_string())])
        } else {
            tr("Ready to pair").to_string()
        }
    };
    let other_sub = move || {
        if !st.connected() {
            tr("needs a store first").to_string()
        } else if paired() {
            st.others()
                .iter()
                .map(|id| fmt::machine(id, ""))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            tr("none paired yet").to_string()
        }
    };
    view! {
        <section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 16px">
            <div style="display: flex; align-items: baseline; gap: 10px">
                <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Storage and sync")}</h1>
                <span style="display: flex; align-items: center; gap: 8px">
                    <span style=move || state_square(st)></span>
                    <span class="t2">{state_words}</span>
                </span>
            </div>
            <Show when=work>
                <span style="color: #F5C518">{tr("The store of a work space must be a work store. This page cannot check that, so check it yourself")}</span>
            </Show>
            <div class="fold" style="display: grid; grid-template-columns: minmax(0, 1fr) 96px minmax(0, 1fr) 96px minmax(0, 1fr); align-items: center">
                <div style="padding: 12px 14px; border-radius: 10px; background: #0E0F11; display: flex; flex-direction: column; gap: 2px">
                    <span class="t3" style="font-size: 12px">{tr("This machine")}</span>
                    <span style="font-weight: 500">{records}</span>
                    <span class="t3 mono" style="font-size: 12px">{tr("sealed here before leaving")}</span>
                </div>
                <div class="fold-link" aria-hidden="true" style="display: flex; justify-content: space-evenly">{link(to_store, "#4C8DFF", 0)}</div>
                <div style=move || format!(
                    "padding:12px 14px;border-radius:10px;display:flex;flex-direction:column;gap:2px;min-width:0;{}",
                    if st.connected() { "background:#0E0F11" } else { "border:1px dashed #303136" },
                )>
                    <span class="t3" style="font-size: 12px">{tr("Store")}</span>
                    <span style="font-weight: 500">{move || st.store_name()}</span>
                    <span class="t3 mono" style="font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">
                        {move || if st.connected() { st.address() } else { tr("nothing leaves this machine").to_string() }}
                    </span>
                </div>
                <div class="fold-link" aria-hidden="true" style="display: flex; justify-content: space-evenly">{link(to_others, "#FF8A3D", 300)}</div>
                <div style="padding: 12px 14px; border-radius: 10px; border: 1px dashed #303136; display: flex; flex-direction: column; gap: 2px">
                    <span class="t3" style="font-size: 12px">{tr("Other machines")}</span>
                    <span class="t2" style="font-weight: 500">{other_name}</span>
                    <span class="t3 mono" style="font-size: 12px">{other_sub}</span>
                </div>
            </div>
            <span class="t2">
                {move || if st.connected() {
                    tr("The store only ever holds sealed packs it cannot read")
                } else {
                    tr("Your other machines read and write the same memory through a store. Everything is sealed on this machine before it leaves")
                }}
            </span>
        </section>
    }
}

// ---------------------------------------------------------------------------
// No store yet: choosing one and connecting it
// ---------------------------------------------------------------------------

const KINDS: [(Kind, &str, &str, &str); 3] = [
    (
        Kind::Bucket,
        "Bucket",
        "recommended",
        "An S3-compatible bucket at any provider. Nothing to keep running",
    ),
    (
        Kind::Folder,
        "Folder",
        "",
        "A path both machines already see, such as a synced drive",
    ),
    (
        Kind::Server,
        "Quipu server",
        "later",
        "A small program on a host of yours. Not available yet",
    ),
];

fn setup(st: State) -> impl IntoView {
    let accent = ctx().accent();
    let cards = KINDS
        .iter()
        .map(|&(kind, name, tag, note)| {
            let on = move || st.kind.get() == Some(kind);
            let later = kind == Kind::Server;
            let tag_style = match tag {
                "" => "display:none".to_string(),
                "later" => "margin-left:auto;font-size:11px;padding:0 6px;border-radius:5px;background:#232428;color:#85868C".to_string(),
                _ => format!("margin-left:auto;font-size:11px;padding:0 6px;border-radius:5px;background:{accent}26;color:{accent}"),
            };
            view! {
                <button
                    type="button"
                    class="card"
                    disabled=later
                    aria-pressed=move || if on() { "true" } else { "false" }
                    on:click=move |_| {
                        if st.kind.get_untracked() != Some(kind) {
                            st.kind.set(Some(kind));
                            st.edited();
                        }
                    }
                    style=move || format!(
                        "display:flex;flex-direction:column;gap:6px;padding:16px;text-align:left;{}{}",
                        if later { "opacity:.55;cursor:not-allowed;" } else { "" },
                        if on() { "border-color:#85868C;background:#1E1F23" } else { "" },
                    )
                >
                    <span style="display: flex; align-items: center; gap: 8px">
                        <span style=move || format!(
                            "width:10px;height:10px;border-radius:50%;box-sizing:border-box;flex:none;{}",
                            if on() { "border:3px solid #F2F2F3" } else { "border:1px solid #85868C" },
                        )></span>
                        <span style="font-weight: 600">{tr(name)}</span>
                        <span style=tag_style>{tr(tag)}</span>
                    </span>
                    <span class="t2" style="font-size: 12px">{tr(note)}</span>
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="fold" role="group" aria-label=tr("Kind of store") style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px">
            {cards}
        </div>
        <Show when=move || st.kind.get() == Some(Kind::Bucket)>{bucket_card(st)}</Show>
        <Show when=move || st.kind.get() == Some(Kind::Folder)>{folder_card(st)}</Show>
    }
}

fn bucket_card(st: State) -> impl IntoView {
    let switch = PROVIDERS
        .iter()
        .map(|&provider| {
            let on = move || st.provider.get() == provider;
            view! {
                <button
                    type="button"
                    aria-pressed=move || if on() { "true" } else { "false" }
                    on:click=move |_| {
                        if st.provider.get_untracked() != provider {
                            st.provider.set(provider);
                            st.edited();
                        }
                    }
                    style=move || format!(
                        "height:28px;padding:0 12px;border-radius:8px;font-size:12px;white-space:nowrap;transition:background .2s;background:{};color:{}{}",
                        if on() { "#26272C" } else { "transparent" },
                        if on() { WHITE } else { "#9A9BA1" },
                        if on() { ";font-weight:500" } else { "" },
                    )
                >
                    {provider.short()}
                </button>
            }
        })
        .collect_view();
    let size = move || {
        st.info
            .with(|i| i.as_ref().map(|i| fmt::bytes(i.space_bytes)))
            .unwrap_or_default()
    };
    view! {
        <section class="card" style="display: flex; flex-direction: column">
            <div style="display: flex; align-items: center; gap: 12px; padding: 16px 20px; border-bottom: 1px solid #232428">
                <span style="font-weight: 600">{tr("Where is the bucket?")}</span>
                <div role="group" aria-label=tr("Provider") style="display: flex; gap: 2px; padding: 2px; border-radius: 10px; background: #0E0F11; margin-left: auto">{switch}</div>
            </div>
            <div class="fold" style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 20px; padding: 14px 20px; border-bottom: 1px solid #232428; font-size: 12px">
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span class="t3">{tr("What it costs")}</span>
                    <span class="t2">{move || tf("Nothing, most likely. This space is {size}, and a year of use stays inside the free allowance", &[("size", size())])}</span>
                </span>
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span class="t3">{tr("What the provider sees")}</span>
                    <span class="t2">{tr("File names like ")} <span class="mono">"41.pack"</span> {tr(", sizes and times. Never a word of text")}</span>
                </span>
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span class="t3">{tr("One piece of advice")}</span>
                    <span class="t2">{tr("Make a key for this bucket only, not one for the whole account")}</span>
                </span>
            </div>
            <div class="step-head" style="display: flex; align-items: baseline; padding: 14px 20px 0 62px; gap: 24px">
                <span class="t3" style="flex: 1; font-size: 12px; display: flex; align-items: baseline; gap: 14px; flex-wrap: wrap">
                    <span>{move || tf("Do this at {provider}", &[("provider", st.provider.get().name().to_string())])}</span>
                    {move || st.provider.get().links().iter().map(|(label, url)| view! {
                        <a href=*url target="_blank" rel="noopener noreferrer" style="color: #F2F2F3; text-decoration: underline; text-underline-offset: 3px">{tr(*label)}" ↗"</a>
                    }).collect_view()}
                </span>
                <span class="t3" style="width: 320px; font-size: 12px; display: flex">{tr("Then paste here")}</span>
            </div>
            // The rows are built anew only when the provider changes: typing
            // changes what they show and leaves the fields where they are.
            {move || {
                let provider = st.provider.get();
                provider
                    .steps()
                    .iter()
                    .enumerate()
                    .map(|(j, step)| step_row(st, provider, j, step))
                    .collect_view()
            }}
            <span class="t3" style="font-size: 11px; padding: 0 20px 14px 62px">{tr("Button names are to be checked against the provider's pages and dated here before release")}</span>
            <div style="display: flex; flex-direction: column; gap: 12px; padding: 16px 20px; border-top: 1px solid #232428; background: #131417; border-radius: 0 0 14px 14px">
                {check_bar(st)}
                {detail_box(st)}
                <Show when=move || st.connecting.get()>
                    <div style="display: flex; align-items: center; gap: 10px">
                        <span style="display: flex; gap: 2px; flex: 1" aria-hidden="true">{move || bar(st.up.get() / 100.0, 40)}</span>
                        <span class="t2 mono" style="font-size: 12px">{tr("checked once more, then connected")}</span>
                    </div>
                </Show>
                <span class="t2" style="font-size: 12px">{move || foot_line(st)}</span>
            </div>
        </section>
    }
}

/// One step of the instructions: its number, what to do at the provider,
/// and the fields that are pasted at this step.
fn step_row(st: State, provider: Provider, j: usize, step: &'static Step) -> impl IntoView {
    let has_bucket = step.fields.contains(&Field::Bucket);
    let done =
        move || !step.fields.is_empty() && step.fields.iter().all(|field| st.form.good(*field));
    // The step being worked on: the one whose field has the cursor, or with
    // the cursor nowhere, the first one that still lacks something.
    let current = move || match st.focus.get() {
        Some(field) => {
            step.fields.contains(&field) || (field == Field::Prefix && has_bucket && st.more.get())
        }
        None => st.form.first_todo(provider) == Some(j),
    };
    let number_style = move || {
        format!(
            "width:26px;height:26px;line-height:26px;text-align:center;border-radius:8px;font-size:12px;transition:background .2s,color .2s;{}",
            if done() {
                format!("background:rgba(61,220,110,.14);color:{GREEN}")
            } else if current() {
                format!("background:{WHITE};color:#0E0F11")
            } else {
                "background:#232428;color:#9A9BA1".to_string()
            },
        )
    };
    let words = tr(step.text)
        .split("**")
        .enumerate()
        .map(|(q, part)| {
            if q % 2 == 1 {
                view! { <b style="color: #F2F2F3; font-weight: 600">{part}</b> }.into_any()
            } else {
                view! { <span>{part}</span> }.into_any()
            }
        })
        .collect_view();
    let sketch = (!step.ctl.is_empty()).then(|| {
        view! {
            <div aria-hidden="true" style="display: flex; align-items: center; gap: 8px; align-self: flex-start; max-width: 100%; padding: 6px 6px 6px 10px; border-radius: 8px; background: #0E0F11; font-size: 12px">
                <span style="display: flex; gap: 3px">
                    <span style="width: 6px; height: 6px; border-radius: 50%; background: #303136"></span>
                    <span style="width: 6px; height: 6px; border-radius: 50%; background: #303136"></span>
                    <span style="width: 6px; height: 6px; border-radius: 50%; background: #303136"></span>
                </span>
                <span class="t3" style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{tr(step.crumb)}</span>
                <span class="t3">"›"</span>
                <span style=format!("white-space:nowrap;padding:2px 10px;border-radius:6px;background:{WHITE};color:#0E0F11;font-weight:500")>{tr(step.ctl)}</span>
            </div>
        }
    });
    let policy = step.policy.then(|| {
        let text = move || policy(&st.form.bucket.get());
        let copied = RwSignal::new(false);
        view! {
            <div style="display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; border-radius: 8px; background: #0E0F11">
                <span class="mono" style="font-size: 11px; line-height: 16px; color: #9A9BA1; white-space: pre-wrap; overflow-wrap: anywhere">{text}</span>
                <button
                    type="button"
                    class="btn"
                    on:click=move |_| {
                        copy(&policy(&st.form.bucket.get_untracked()));
                        copied.set(true);
                        set_timeout(
                            move || {
                                let _ = copied.try_set(false);
                            },
                            Duration::from_millis(1500),
                        );
                    }
                    style="align-self: flex-start; height: 26px; padding: 0 10px; font-size: 12px; font-weight: 400"
                >
                    {move || if copied.get() { tr("Copied") } else { tr("Copy the policy") }}
                </button>
            </div>
        }
    });
    let fields = step
        .fields
        .iter()
        .map(|&field| {
            // The prefix belongs to the bucket: it opens right under it.
            let prefix = (field == Field::Bucket).then(|| {
                view! {
                    <Show when=move || st.more.get()>{field_view(st, provider, Field::Prefix)}</Show>
                }
            });
            view! {
                {field_view(st, provider, field)}
                {prefix}
            }
        })
        .collect_view();
    let more = has_bucket.then(|| {
        view! {
            <button
                type="button"
                class="t3"
                on:click=move |_| st.more.update(|more| *more = !*more)
                style="align-self: flex-start; font-size: 12px"
            >
                {move || if st.more.get() { tr("Hide the prefix") } else { tr("Sharing the bucket with other things? Add a prefix") }}
            </button>
        }
    });
    let nothing = step.fields.is_empty().then(|| {
        view! {
            <span class="t3" style="font-size: 12px; padding-top: 2px">{tr("Nothing to paste for this step")}</span>
        }
    });
    view! {
        <div class="step-row" style=format!(
            "display:grid;grid-template-columns:26px minmax(0,1fr) 320px;gap:16px 24px;align-items:start;padding:16px 20px;{}",
            if j != 0 { "border-top:1px solid #1E1F23" } else { "" },
        )>
            <span class="mono" style=number_style>
                {move || if done() { "✓".to_string() } else { (j + 1).to_string() }}
            </span>
            <div style="display: flex; flex-direction: column; gap: 10px; min-width: 0">
                <span style="line-height: 20px; color: #C9CACE">{words}</span>
                {sketch}
                {policy}
            </div>
            <div style="display: flex; flex-direction: column; gap: 10px; min-width: 0">
                {fields}
                {more}
                {nothing}
            </div>
        </div>
    }
}

/// The policy a key needs, for the bucket whose name is typed.
fn policy(bucket: &str) -> String {
    let bucket = if bucket.is_empty() {
        "quipu-personal"
    } else {
        bucket
    };
    format!(
        "{{ \"Version\": \"2012-10-17\", \"Statement\": [\n  {{ \"Effect\": \"Allow\", \"Action\": \"s3:ListBucket\",\n    \"Resource\": \"arn:aws:s3:::{bucket}\" }},\n  {{ \"Effect\": \"Allow\",\n    \"Action\": [\"s3:GetObject\", \"s3:PutObject\", \"s3:DeleteObject\"],\n    \"Resource\": \"arn:aws:s3:::{bucket}/*\" }} ] }}"
    )
}

/// One field of the form, with its label, its mark and the line under it.
fn field_view(st: State, provider: Provider, field: Field) -> impl IntoView {
    let [label, alias, placeholder, help] = describe(field, provider);
    let value = st.form.of(field);
    let secret = field == Field::Secret;
    let error = Memo::new(move |_| value.with(|v| field_error(field, v)));
    let lit = move || st.focus.get() == Some(field);
    // Where the address is built from this field, the line under it shows
    // the address.
    let builds = matches!(
        (field, provider),
        (Field::Account, _) | (Field::Region, Provider::S3)
    );
    let built = move || {
        if builds && error.get().is_empty() {
            st.form.endpoint(provider)
        } else {
            String::new()
        }
    };
    let box_style = move || {
        let bad = !error.get().is_empty();
        format!(
            "display:flex;align-items:center;gap:8px;padding:0 10px;border-radius:8px;background:#0E0F11;transition:border-color .15s,box-shadow .15s;border:1px solid {}{}",
            if bad {
                RED
            } else if lit() {
                "#85868C"
            } else {
                "#303136"
            },
            if lit() && !bad {
                ";box-shadow:0 0 0 3px rgba(255,255,255,.06)"
            } else {
                ""
            },
        )
    };
    let help_style = move || {
        format!(
            "font-size:12px;{}",
            if !error.get().is_empty() {
                "color:#FF6B6B"
            } else if !built().is_empty() {
                "font-family:'Geist Mono',ui-monospace,monospace;color:#9A9BA1"
            } else {
                "color:#85868C"
            },
        )
    };
    let help_text = move || {
        let error = error.get();
        let built = built();
        if !error.is_empty() {
            error.to_string()
        } else if !built.is_empty() {
            built
        } else {
            help.to_string()
        }
    };
    let toggle = secret.then(|| {
        view! {
            <button
                type="button"
                class="t2"
                on:click=move |_| st.show_secret.update(|show| *show = !*show)
                style="font-size: 12px"
            >
                {move || if st.show_secret.get() { tr("Hide") } else { tr("Show") }}
            </button>
        }
    });
    view! {
        <label style="display: flex; flex-direction: column; gap: 4px">
            <span style="display: flex; align-items: baseline; gap: 8px">
                <span style="font-size: 12px; font-weight: 500">{label}</span>
                <span class="t3" style="font-size: 12px">{alias}</span>
            </span>
            <span style=box_style>
                <input
                    type=move || if secret && !st.show_secret.get() { "password" } else { "text" }
                    prop:value=move || value.get()
                    placeholder=placeholder
                    on:input=move |ev| {
                        value.set(event_target_value(&ev).trim().to_string());
                        st.edited();
                    }
                    on:focus=move |_| st.focus.set(Some(field))
                    on:blur=move |_| {
                        if st.focus.get_untracked() == Some(field) {
                            st.focus.set(None);
                        }
                    }
                    spellcheck="false"
                    autocomplete="off"
                    style="flex: 1; min-width: 0; height: 34px; background: none; border: 0; outline: 0; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace"
                />
                {toggle}
                <span style=move || format!(
                    "font-size:10px;color:{GREEN};transition:opacity .2s;opacity:{}",
                    if value.with(|v| !v.is_empty()) && error.get().is_empty() { 1 } else { 0 },
                )>"●"</span>
            </span>
            <Show when=move || !error.get().is_empty() || !built().is_empty() || lit()>
                <span style=help_style>{help_text}</span>
            </Show>
        </label>
    }
}

/// The four pills of the check and the two buttons.
fn check_bar(st: State) -> impl IntoView {
    let pills = (0..4)
        .map(|j| {
            let line = move || st.checker.chk.with(|chk| line(chk, j, false, false));
            view! {
                <span style=move || format!(
                    "display:flex;align-items:center;gap:6px;height:28px;padding:0 10px;border-radius:8px;font-size:12px;white-space:nowrap;background:#1E1F23;transition:color .2s;color:{}",
                    line().text_color(),
                )>
                    <span class="mono" style=move || line().mark_style()>{move || line().glyph()}</span>
                    {move || line().short}
                </span>
            }
        })
        .collect_view();
    let form_ok = move || st.form.ok(st.provider.get());
    let check_off = move || !form_ok() || st.checker.running() || st.connecting.get();
    let connect_off = move || !st.can_connect() || st.connecting.get();
    view! {
        <div class="wrap-narrow" style="display: flex; align-items: center; gap: 8px">
            {pills}
            <button
                type="button"
                class="btn"
                disabled=check_off
                on:click=move |_| {
                    let body = untrack(|| st.form.body(st.provider.get(), &st.token()));
                    st.tick.set(false);
                    st.checker.start(body, false);
                }
                style=move || format!(
                    "margin-left:auto;height:28px;{}",
                    if check_off() {
                        DISABLED
                    } else if st.can_connect() {
                        ""
                    } else {
                        PRIMARY
                    },
                )
            >
                {move || if st.checker.done() || st.checker.failed() { tr("Check again") } else { tr("Check the bucket") }}
            </button>
            <button
                type="button"
                class="btn"
                disabled=connect_off
                on:click=move |_| {
                    let body = untrack(|| st.form.body(st.provider.get(), &st.token()));
                    connect(st, body);
                }
                style=move || format!("height:28px;{}", if connect_off() { DISABLED } else { PRIMARY })
            >
                {move || if st.connecting.get() { tr("Connecting") } else { tr("Connect") }}
            </button>
        </div>
    }
}

/// What the failed or warning line of the check said, with the tick that
/// lets a store holding other files be connected all the same.
fn detail_box(st: State) -> impl IntoView {
    let folder = move || st.kind.get() == Some(Kind::Folder);
    // The first line with something to say; or the refusal of the request.
    let open = move || {
        st.checker.chk.with(|chk| {
            let refused = chk
                .as_ref()
                .and_then(|c| c.outcome.as_ref())
                .filter(|o| o.refused);
            if let Some(outcome) = refused {
                return Some((outcome.said.clone(), ""));
            }
            (0..4)
                .map(|j| line(chk, j, folder(), false))
                .find(|line| line.open)
                .map(|line| (line.said, line.cause))
        })
    };
    let need_tick = move || st.checker.need_tick();
    view! {
        <Show when=move || open().is_some()>
            <div style=move || format!(
                "display:flex;flex-direction:column;gap:2px;padding:10px 12px;border-radius:8px;background:#1E1F23;font-size:12px;color:{}",
                if need_tick() { YELLOW } else { PINK },
            )>
                <span>{move || open().map(|(said, _)| said)}</span>
                <span class="t2">{move || open().map(|(_, cause)| cause)}</span>
                <Show when=need_tick>
                    <button
                        type="button"
                        role="checkbox"
                        aria-checked=move || if st.tick.get() { "true" } else { "false" }
                        on:click=move |_| st.tick.update(|tick| *tick = !*tick)
                        style="display: flex; align-items: center; gap: 10px; padding-top: 6px; color: #F2F2F3"
                    >
                        <span style=move || format!(
                            "width:14px;height:14px;border-radius:4px;box-sizing:border-box;flex:none;{}",
                            if st.tick.get() { "background:#F2F2F3" } else { "border:1px solid #85868C" },
                        )></span>
                        <span>{tr("Connect anyway. Quipu keeps to its own prefix")}</span>
                    </button>
                </Show>
            </div>
        </Show>
    }
}

/// The line under the check: what to do next.
fn foot_line(st: State) -> String {
    let ready = || {
        let size = st
            .info
            .with(|i| i.as_ref().map(|i| fmt::bytes(i.space_bytes)))
            .unwrap_or_default();
        tf(
            "Ready. About {size} will be uploaded. You can close the page meanwhile",
            &[("size", size)],
        )
    };
    let words = if st.connecting.get() {
        tr(
            "Connecting. The bucket is checked once more, then the upload starts and carries on with this page closed",
        )
    } else if !st.form.ok(st.provider.get()) {
        tr("Fill in the fields above. The check then reads and writes one small test object")
    } else if st.checker.chk.with(Option::is_none) {
        tr("The check reads and writes one small test object, then deletes it")
    } else if st.checker.failed() {
        tr("Fix it above, then check again")
    } else if !st.checker.done() {
        tr("Checking")
    } else if st.checker.need_tick() && !st.tick.get() {
        tr("Tick the box to go on")
    } else if st.checker.holds() == Some(Holds::This) {
        tr("This bucket already holds this space. Only what it lacks is uploaded")
    } else {
        return ready();
    };
    words.to_string()
}

fn folder_card(st: State) -> impl IntoView {
    // The server takes a full path only, so the field shows the shape of
    // one on this system instead of the design's `~/Sync/quipu`.
    let agent = window().navigator().user_agent().unwrap_or_default();
    let placeholder = if agent.contains("Windows") {
        "C:\\Users\\you\\Sync\\quipu"
    } else if agent.contains("Linux") {
        "/home/you/Sync/quipu"
    } else {
        "/Users/you/Sync/quipu"
    };
    let off = move || st.connecting.get() || st.folder.with(|path| path.trim().is_empty());
    view! {
        <section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 10px">
            <span style="font-weight: 600">{tr("Folder")}</span>
            <div style="display: flex; align-items: flex-end; gap: 12px">
                <label class="t3" style="flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("A path both machines see")}
                    <input
                        prop:value=move || st.folder.get()
                        placeholder=placeholder
                        on:input=move |ev| {
                            st.folder.set(event_target_value(&ev));
                            st.edited();
                        }
                        spellcheck="false"
                        style="height: 36px; padding: 0 10px; border: 1px solid #303136; border-radius: 8px; background: #0E0F11; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace; outline: 0"
                    />
                </label>
                <button
                    type="button"
                    class="btn"
                    disabled=off
                    on:click=move |_| {
                        let body = json!({
                            "token": st.token(),
                            "kind": "folder",
                            "path": st.folder.get_untracked().trim(),
                        });
                        connect(st, body);
                    }
                    style=move || format!(
                        "height: 36px; background: #F2F2F3; color: #0E0F11;{}",
                        if off() { DISABLED } else { "" },
                    )
                >
                    {move || if st.connecting.get() { tr("Connecting") } else { tr("Connect") }}
                </button>
            </div>
            {detail_box(st)}
            <span class="t3" style="font-size: 12px">{tr("Quipu writes sealed packs into this folder. Whatever syncs the folder never sees readable text")}</span>
        </section>
    }
}

// ---------------------------------------------------------------------------
// A store is connected
// ---------------------------------------------------------------------------

struct Fact {
    key: &'static str,
    value: String,
    sub: String,
    mono: bool,
}

fn fact(key: &'static str, value: impl Into<String>, sub: impl Into<String>) -> Fact {
    Fact {
        key: tr(key),
        value: value.into(),
        sub: sub.into(),
        mono: false,
    }
}

/// What is known about the connected store, as the grid lists it.
fn facts(st: State, store: &ConnectedStore) -> Vec<Fact> {
    let first_up = st.first_up.get();
    let trouble = st.trouble.get();
    let used = store.used_bytes.map_or("—".to_string(), fmt::bytes);
    let last = store.last_cycle_at.as_deref();
    // The server keeps the time of the last cycle that reached the store,
    // not what it sent and took.
    let cycle = if first_up {
        fact("Last cycle", tr("Running now"), "")
    } else if trouble.is_some() {
        fact(
            "Last cycle",
            tr("Failed"),
            last.map_or(tr("no good one yet").to_string(), |at| {
                tf("last good one {when}", &[("when", fmt::ago(at))])
            }),
        )
    } else {
        match last {
            Some(at) => fact("Last cycle", fmt::ago(at), fmt::date_time(at)),
            None => fact("Last cycle", tr("Not yet"), ""),
        }
    };
    if store.kind == "folder" {
        return vec![
            fact(
                "Store",
                tr("Folder"),
                store.path.clone().unwrap_or_default(),
            ),
            fact(
                "Used",
                used,
                counted(
                    "{n} log file of this machine sent|{n} log files of this machine sent",
                    store.own_packs.saturating_sub(store.pending_packs),
                ),
            ),
            cycle,
        ];
    }
    let endpoint = store.endpoint.clone().unwrap_or_default();
    let prefix = store.prefix.clone().unwrap_or_default();
    let error = store.error.as_ref();
    vec![
        fact(
            "Bucket",
            store.bucket.clone().unwrap_or_else(|| "—".to_string()),
            Provider::of_endpoint(&endpoint).name(),
        ),
        Fact {
            mono: true,
            ..fact(
                "Endpoint",
                if endpoint.is_empty() {
                    "—".to_string()
                } else {
                    short_endpoint(&endpoint)
                },
                if prefix.is_empty() {
                    tr("no prefix").to_string()
                } else {
                    tf("prefix {prefix}", &[("prefix", prefix)])
                },
            )
        },
        Fact {
            mono: true,
            ..fact(
                "Access key ID",
                format!(
                    "••••••••••••••••{}",
                    store.access_key_tail.as_deref().unwrap_or("")
                ),
                tr("the secret is never shown"),
            )
        },
        fact(
            "Used",
            used,
            match store.objects {
                Some(n) => counted("{n} object|{n} objects", n),
                None => tr("not counted for a bucket").to_string(),
            },
        ),
        cycle,
        fact(
            "Last error",
            match trouble {
                Some(Trouble::Keys) => tr("Keys refused"),
                Some(Trouble::Gone) => tr("Bucket not found"),
                Some(Trouble::Network) => tr("No network"),
                Some(Trouble::Other) => tr("Failed"),
                None => tr("None"),
            },
            error.map(|e| e.text.clone()).unwrap_or_default(),
        ),
    ]
}

fn connected_store(st: State) -> impl IntoView {
    let alert = move || {
        match st.trouble.get() {
        Some(Trouble::Keys) => tr("The bucket stopped accepting these keys. They were probably deleted or replaced at the provider. Nothing has been exchanged since").to_string(),
        Some(Trouble::Gone) if st.is_folder() => tf(
            "There is no folder at {address} any more. Everything is still on this machine and can be uploaded to a new one",
            &[("address", st.address())],
        ),
        Some(Trouble::Gone) => tf(
            "There is no bucket named {address} any more. Everything is still on this machine and can be uploaded to a new one",
            &[("address", st.address())],
        ),
        Some(Trouble::Network) => tr("This machine is offline. Nothing is lost. The next cycle runs when the network is back").to_string(),
        Some(Trouble::Other) => st.store.with(|s| {
            s.as_ref()
                .and_then(|s| s.error.as_ref())
                .map(|e| e.text.clone())
                .unwrap_or_default()
        }),
        None => String::new(),
    }
    };
    let alert_button = move || match st.trouble.get() {
        // A folder has no keys to replace.
        Some(Trouble::Keys) if !st.is_folder() => tr("Replace keys"),
        Some(Trouble::Network) => tr("Try again"),
        _ => tr("Check again"),
    };
    let grid = move || {
        st.beat.track();
        st.store.with(|store| {
            store
                .as_ref()
                .map(|store| facts(st, store))
                .unwrap_or_default()
                .into_iter()
                .map(|fact| {
                    view! {
                        <div style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                            <span class="t3" style="font-size: 12px">{fact.key}</span>
                            <span style=format!(
                                "font-weight:500;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;{}",
                                if fact.mono { "font-family:'Geist Mono',ui-monospace,monospace;font-size:12px;line-height:20px" } else { "" },
                            )>{fact.value}</span>
                            <span class="t3" style="font-size: 12px">{fact.sub}</span>
                        </div>
                    }
                })
                .collect_view()
        })
    };
    let upload = move || {
        st.store.with(|s| {
            let (own, pending) = s
                .as_ref()
                .map_or((0, 0), |s| (s.own_packs, s.pending_packs));
            let sent = own.saturating_sub(pending);
            (sent, own)
        })
    };
    view! {
        <Show when=move || st.trouble.get().is_some()>
            <section class="card" role="alert" style="padding: 14px 20px; display: flex; align-items: center; gap: 12px">
                <span style=move || state_square(st)></span>
                <span style="flex: 1">{alert}</span>
                <button
                    type="button"
                    class="btn"
                    on:click=move |_| {
                        if st.trouble.get_untracked() == Some(Trouble::Keys) && !untrack(|| st.is_folder()) {
                            st.panel.set(Some(Panel::Keys));
                        } else {
                            check_again(st);
                        }
                    }
                    style="background: #F2F2F3; color: #0E0F11"
                >
                    {alert_button}
                </button>
            </section>
        </Show>
        <section class="card" style="padding: 20px 20px 0; display: flex; flex-direction: column; gap: 16px">
            <div class="fold" style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px 24px">{grid}</div>
            <Show when=move || st.first_up.get()>
                <div style="display: flex; align-items: center; gap: 10px; padding-top: 16px; border-top: 1px solid #232428">
                    <span style="flex: none">{tr("First upload")}</span>
                    <span style="display: flex; gap: 2px; flex: 1" aria-hidden="true">
                        {move || {
                            let (sent, own) = upload();
                            bar(if own == 0 { 0.0 } else { sent as f64 / own as f64 }, 60)
                        }}
                    </span>
                    <span class="t2 mono" style="font-size: 12px">
                        {move || {
                            let (sent, own) = upload();
                            tf("{sent} of {own} log files", &[("sent", fmt::count(sent)), ("own", fmt::count(own))])
                        }}
                    </span>
                </div>
            </Show>
            <Show when=move || st.panel.get() == Some(Panel::Check)>{check_panel(st)}</Show>
            <Show when=move || st.panel.get() == Some(Panel::Keys)>{keys_panel(st)}</Show>
            <Show when=move || st.panel.get() == Some(Panel::Rotate)>{rotate_panel(st)}</Show>
            <Show when=move || st.panel.get() == Some(Panel::Disconnect)>
                <div style="display: flex; align-items: center; gap: 12px; padding: 14px; border-radius: 10px; background: #0E0F11">
                    <span style="flex: 1">{move || if st.is_folder() {
                        tr("Nothing is deleted, in the folder or here. Machines stop exchanging. Pairing strings already given out stop working for new machines")
                    } else {
                        tr("Nothing is deleted, in the bucket or here. Machines stop exchanging. Pairing strings already given out stop working for new machines")
                    }}</span>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || st.disconnecting.get()
                        on:click=move |_| disconnect(st)
                        style=move || format!(
                            "background: #FF6B6B; color: #0E0F11;{}",
                            if st.disconnecting.get() { DISABLED } else { "" },
                        )
                    >
                        {tr("Disconnect")}
                    </button>
                    <button type="button" class="btn" on:click=move |_| st.panel.set(None)>{tr("Cancel")}</button>
                </div>
            </Show>
            <div class="wrap-narrow" style="display: flex; align-items: center; gap: 8px; margin: 0 -20px; padding: 14px 20px; border-top: 1px solid #232428">
                <button
                    type="button"
                    class="btn"
                    on:click=move |_| {
                        let shared = ctx();
                        shared.go(Screen::Machines);
                        shared.open_pair.set(true);
                    }
                    style="background: #F2F2F3; color: #0E0F11"
                >
                    {tr("Add your other machine")}
                </button>
                <button type="button" class="btn" on:click=move |_| check_again(st)>{tr("Check again")}</button>
                // A folder has no keys.
                <Show when=move || !st.is_folder()>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| {
                            st.keys_said.set(String::new());
                            st.panel.set(Some(Panel::Keys));
                        }
                    >
                        {tr("Replace keys")}
                    </button>
                </Show>
                <button
                    type="button"
                    class="btn"
                    on:click=move |_| {
                        let r = st.rotate;
                        // A rotation still running keeps its place.
                        if r.phase.get_untracked() != Rotation::Working {
                            r.clear();
                        }
                        st.panel.set(Some(Panel::Rotate));
                    }
                >
                    {tr("Rotate the key")}
                </button>
                <button
                    type="button"
                    class="btn"
                    on:click=move |_| st.panel.set(Some(Panel::Disconnect))
                    style="margin-left: auto; color: #FF6B6B"
                >
                    {tr("Disconnect")}
                </button>
            </div>
        </section>
    }
}

/// The check of the connected store, line under line.
fn check_panel(st: State) -> impl IntoView {
    const OUT: &str = "display:flex;flex-direction:column;gap:2px;margin:2px 0 8px 20px;padding:10px 12px;border-radius:8px;background:#17181B;font-size:12px;color:";
    let rows = (0..4)
        .map(|j| {
            let line = move || {
                let folder = st.is_folder();
                st.checker.chk.with(|chk| line(chk, j, folder, true))
            };
            view! {
                <div style="display: grid; grid-template-columns: 20px minmax(0, 1fr); align-items: baseline; min-height: 26px">
                    <span class="mono" style=move || line().mark_style()>{move || line().glyph()}</span>
                    <span style=move || format!("color:{}", line().text_color())>{move || line().label}</span>
                </div>
                <Show when=move || line().open>
                    <div style=move || format!(
                        "{OUT}{}",
                        if line().mark == Mark::Warn { YELLOW } else { PINK },
                    )>
                        <span>{move || line().said}</span>
                        <span class="t2">{move || line().cause}</span>
                    </div>
                </Show>
            }
        })
        .collect_view();
    // The request itself was refused: no line has anything to say.
    let refused = move || {
        st.checker.chk.with(|chk| {
            chk.as_ref()
                .and_then(|c| c.outcome.as_ref())
                .filter(|o| o.refused)
                .map(|o| o.said.clone())
        })
    };
    view! {
        <div style="display: flex; flex-direction: column; padding: 10px 14px; border-radius: 10px; background: #0E0F11">
            {rows}
            <Show when=move || refused().is_some()>
                <div style=format!("{OUT}{PINK}")>
                    <span>{refused}</span>
                </div>
            </Show>
        </div>
    }
}

fn keys_panel(st: State) -> impl IntoView {
    const INPUT: &str = "height: 34px; padding: 0 10px; border: 1px solid #303136; border-radius: 8px; background: #17181B; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace; outline: 0";
    let off = move || {
        st.keys_busy.get()
            || st.new_key.with(|v| v.trim().is_empty())
            || st.new_secret.with(|v| v.trim().is_empty())
    };
    let close = move |_| {
        st.new_key.set(String::new());
        st.new_secret.set(String::new());
        st.keys_said.set(String::new());
        st.panel.set(None);
    };
    view! {
        <div style="display: flex; flex-direction: column; gap: 10px; padding: 14px; border-radius: 10px; background: #0E0F11">
            <span style="font-weight: 500">{tr("Replace keys")}</span>
            <div class="wrap-narrow" style="display: flex; align-items: flex-end; gap: 12px">
                <label class="t3" style="flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Access key ID")}
                    <input
                        prop:value=move || st.new_key.get()
                        on:input=move |ev| st.new_key.set(event_target_value(&ev))
                        spellcheck="false"
                        autocomplete="off"
                        style=INPUT
                    />
                </label>
                <label class="t3" style="flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Secret access key")}
                    <input
                        type="password"
                        prop:value=move || st.new_secret.get()
                        on:input=move |ev| st.new_secret.set(event_target_value(&ev))
                        autocomplete="off"
                        style=INPUT
                    />
                </label>
                <button
                    type="button"
                    class="btn"
                    disabled=off
                    on:click=move |_| replace_keys(st)
                    style=move || format!(
                        "height: 34px; background: #F2F2F3; color: #0E0F11;{}",
                        if off() { DISABLED } else { "" },
                    )
                >
                    {move || if st.keys_busy.get() { tr("Checking") } else { tr("Check and replace") }}
                </button>
                <button type="button" class="btn" on:click=close style="height: 34px">{tr("Cancel")}</button>
            </div>
            <Show
                when=move || st.keys_said.with(String::is_empty)
                fallback=move || view! {
                    <span style=format!("font-size: 12px; color: {PINK}")>
                        {move || st.keys_said.get()} {tr(". The old keys stay in use")}
                    </span>
                }
            >
                <span class="t3" style="font-size: 12px">{tr("The new keys are checked first. The old ones stay in use until the check passes. The secret is never shown again")}</span>
            </Show>
        </div>
    }
}

/// The panel that makes a new key for the space and shows the new pairing
/// string once it is done.
fn rotate_panel(st: State) -> impl IntoView {
    let r = st.rotate;
    let space = move || {
        st.info
            .with(|i| i.as_ref().map(|i| i.space.clone()))
            .unwrap_or_default()
    };
    let matches = move || r.name.with(|n| !n.is_empty() && *n == space());
    // What is typed is not even the beginning of the name.
    let wrong = move || {
        r.name
            .with(|n| !n.is_empty() && !space().starts_with(n.as_str()))
    };
    let asking = move || {
        matches!(
            r.phase.get(),
            Rotation::Idle | Rotation::Failed(_) | Rotation::Busy
        )
    };
    let hint = move || match r.phase.get() {
        Rotation::Failed(said) => Some((said, RED)),
        Rotation::Busy => Some((
            tr("A sync is running. Try again in a moment").to_string(),
            YELLOW,
        )),
        Rotation::Idle if wrong() => {
            Some((tr("That is not the name of this space").to_string(), RED))
        }
        _ => None,
    };
    let working = move || r.phase.get() == Rotation::Working;
    let done = move || matches!(r.phase.get(), Rotation::Done(_));
    let said = move || match r.phase.get() {
        Rotation::Done(done) => tf(
            "Done. {written} packs written under the new key, {deleted} of the old key deleted. The other machines are cut off until they take this string",
            &[
                ("written", fmt::count(done.packs_written as u64)),
                ("deleted", fmt::count(done.old_deleted as u64)),
            ],
        ),
        _ => String::new(),
    };
    view! {
        <div style="display: flex; flex-direction: column; gap: 12px; padding: 14px; border-radius: 10px; background: #0E0F11">
            <span style="font-weight: 500">{tr("Rotate the key of this space")}</span>
            <span class="t2">{tr("For a leaked pairing string or a lost machine. A new key is made and everything is written again under it. The packs of the old key are deleted from the store. Every other machine stops syncing until it takes the new pairing string. What was already copied cannot be taken back")}</span>
            <Show when=asking>
                <div style="display: flex; align-items: center; gap: 8px">
                    <label class="t3" style="flex: 1; display: flex; align-items: center; gap: 10px; font-size: 12px">
                        {move || tf("Type {space} to confirm", &[("space", space())])}
                        <input
                            prop:value=move || r.name.get()
                            on:input=move |ev| {
                                r.name.set(event_target_value(&ev));
                                r.phase.update(|p| {
                                    if matches!(p, Rotation::Failed(_) | Rotation::Busy) {
                                        *p = Rotation::Idle;
                                    }
                                });
                            }
                            aria-label=tr("Type the space name to confirm")
                            spellcheck="false"
                            autocomplete="off"
                            style=move || format!(
                                "width:120px;height:32px;padding:0 10px;border-radius:8px;background:#17181B;color:#F2F2F3;font:inherit;outline:0;border:1px solid {}",
                                if wrong() { RED } else { "#303136" },
                            )
                        />
                    </label>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || !matches()
                        on:click=move |_| rotate(st)
                        style=move || if matches() { "background:#FF6B6B;color:#0E0F11" } else { DISABLED }
                    >
                        {tr("Rotate")}
                    </button>
                    <button type="button" class="btn" on:click=move |_| st.panel.set(None)>{tr("Cancel")}</button>
                </div>
            </Show>
            <Show when=move || hint().is_some()>
                <span style=move || format!("font-size:12px;color:{}", hint().map_or(RED, |h| h.1))>
                    {move || hint().map(|h| h.0)}
                </span>
            </Show>
            <Show when=working>
                <div style="display: flex; align-items: center; gap: 10px">
                    <span style="display: flex; gap: 2px; flex: 1" aria-hidden="true">
                        {move || bar(r.up.get() / 100.0, 60)}
                    </span>
                    <span class="t2 mono" style="font-size: 12px">{tr("Writing everything again under the new key…")}</span>
                </div>
            </Show>
            <Show when=done>
                <div style="display: flex; flex-direction: column; gap: 8px">
                    <span style="display: flex; align-items: center; gap: 8px">
                        <span style="width: 8px; height: 8px; border-radius: 2px; background: #3DDC6E"></span>
                        {said}
                    </span>
                    <div style="display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 10px; background: #17181B">
                        <span class="mono" style="flex: 1; min-width: 0; font-size: 12px; overflow-wrap: anywhere; color: #DCDCDF">
                            {move || r.string.get().unwrap_or_else(|| MASKED.to_string())}
                        </span>
                        <button
                            type="button"
                            class="btn"
                            disabled=move || r.asking.get()
                            on:click=move |_| reveal_rotated(st)
                            style=move || if r.asking.get() { DISABLED } else { "" }
                        >
                            {move || if r.string.with(Option::is_some) { tr("Hide") } else { tr("Reveal") }}
                        </button>
                        <button
                            type="button"
                            class="btn"
                            disabled=move || r.string.with(Option::is_none)
                            title=move || if r.string.with(Option::is_none) { tr("Reveal the string first") } else { "" }
                            on:click=move |_| {
                                if let Some(text) = r.string.get_untracked() {
                                    copy(&text);
                                    r.copied.set(true);
                                }
                            }
                            style=move || if r.string.with(Option::is_none) { DISABLED } else { "" }
                        >
                            {move || if r.copied.get() { tr("Copied") } else { tr("Copy") }}
                        </button>
                    </div>
                    <span
                        class="t3"
                        style=move || if r.refused.with(Option::is_some) { format!("font-size: 12px; color: {PINK}") } else { "font-size: 12px".to_string() }
                    >
                        {move || {
                            if let Some(why) = r.refused.get() {
                                why
                            } else if r.left.get() != 0 {
                                tf("Hidden again in {n} s", &[("n", r.left.get().to_string())])
                            } else {
                                tf("Hidden. It is shown for {n} seconds at a time", &[("n", SHOWN_SECS.to_string())])
                            }
                        }}
                        {tr(". This string is the key to the whole space: move it through your password manager, not a chat")}
                    </span>
                    <button type="button" class="btn" on:click=move |_| st.panel.set(None) style="align-self: flex-start">{tr("Close")}</button>
                </div>
            </Show>
        </div>
    }
}
