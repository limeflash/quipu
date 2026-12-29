//! The record: the unit of memory (docs/DESIGN.md §1.3).
//!
//! A record is a sequence of immutable versions. The newest version by
//! `(hlc, machine)` is the record; a tombstone is a version too. Applying
//! versions is therefore idempotent and independent of order, which is what
//! makes the log, compaction and sync simple.

use crate::json::Value;

/// The kinds a captured record may have.
pub const KINDS: [&str; 11] = [
    "decision",
    "architecture",
    "bugfix",
    "feature",
    "refactor",
    "config",
    "pattern",
    "discovery",
    "learning",
    "preference",
    "user_fact",
];
/// A trap the agent itself fell into, written as the lesson (DESIGN.md §3.9).
pub const LEARNING: &str = "learning";
/// Kinds that are about the person, not about a project. They live in the
/// user scope and are visible from every project of the space.
pub const USER_KINDS: [&str; 2] = ["preference", "user_fact"];
/// The project key under which records about the person are kept. It has no
/// slash, so it cannot be the key of a repository.
pub const USER_SCOPE: &str = "@user";
/// Kinds that describe something revised over time, and so may carry a
/// topic key.
pub const EVOLVING: [&str; 5] = [
    "decision",
    "architecture",
    "config",
    "pattern",
    "preference",
];
/// The kind of a session's summary. Not in [`KINDS`]: a model does not
/// write one as a record, the drain makes it from the reply's summary.
pub const SUMMARY: &str = "summary";
/// The kind of a turn's exchange: the user's words and the agent's final
/// message, kept as they were (redacted) so that what the writer model left
/// out can still be found by search. Not in [`KINDS`], never in the
/// session-start block.
pub const EXCHANGE: &str = "exchange";
/// The kind of the mark an erased record leaves (docs/DESIGN.md §4.1,
/// "Erasing"): a deletion without any text.
pub const ERASED: &str = "erased";
/// Origin of a record the drain wrote from captured events.
pub const CAPTURED: &str = "captured";
/// Origin of a record written by hand (`quipu add`). The drain never
/// overwrites one.
pub const BY_HAND: &str = "agent";
/// Origin of a note the working agent wrote (see `note`). Not [`BY_HAND`]: it
/// has no more standing than a captured record.
pub const AGENT_NOTE: &str = "agent-note";

/// The first eight hex digits of an id: how a record is named to a model
/// and to a person. Six are enough to find it again ([`MIN_ID_PREFIX`]).
pub fn short_id(id: u128) -> String {
    id_hex(id)[..8].to_string()
}

/// The fewest hex digits that name a record.
pub const MIN_ID_PREFIX: usize = 6;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Version {
    pub id: u128,
    /// Hybrid logical clock: wall-clock milliseconds, never going back.
    pub hlc: u64,
    pub machine: u64,
    pub kind: String,
    /// `captured`, `agent`, `agent-note`, `imported` or `derived`.
    pub origin: String,
    /// Project key (`host/owner/repo`), or empty for no project.
    pub project: String,
    pub session: String,
    pub title: String,
    pub what: String,
    pub why: String,
    pub place: String,
    pub learned: String,
    pub keywords: Vec<String>,
    pub topic_key: String,
    pub sources: Vec<String>,
    pub supersedes: Vec<u128>,
    /// How many times the same fact was recorded again.
    pub seen: u32,
    pub deleted: bool,
    /// A second opinion doubted that this record is worth keeping (see
    /// `worth`). It is kept and can be found, but ranks lower and is left
    /// out of the session-start block: the doubt is wrong about one useful
    /// record in twenty, and a mark can be ignored where a deletion cannot.
    pub weak: bool,
    /// The lowest level of what the record was made from (see `trust`):
    /// `external`, `user`, or empty for local work.
    pub trust: String,
    /// The version of this record its writer had before it and replaced:
    /// that version's `(hlc, machine)`. `None` for a first version, and for
    /// versions written before this was recorded. It is what tells a
    /// correction from two edits made without knowing of each other.
    pub based_on: Option<(u64, u64)>,
    /// The branch the work was on, when it was not the repository's default
    /// branch: a record learnt there may not hold on the default one.
    pub branch: String,
    /// The last day the record holds, `YYYY-MM-DD`, for a fact about a state
    /// that ends ("the key expires on the 15th"). Empty for most records.
    /// After it the record is kept for history but left out of the
    /// session-start block.
    pub until: String,
    /// The event that ends a temporary stand-in, one line. Empty for a
    /// record that holds until something changes (DESIGN.md §3.11). An older
    /// version of Quipu drops it from a record it takes in.
    pub ends_when: String,
    /// The person was asked about this permission and said yes (see
    /// `permission`). Never set by the drain, and lost when it rewrites the
    /// record: the yes was to these words.
    pub agreed: bool,
}

impl Version {
    /// Whether the record stands in for the usual state for a while.
    pub fn temporary(&self) -> bool {
        !self.ends_when.is_empty()
    }

    /// When work last showed what the record says, in seconds. Not `hlc`:
    /// moving or restoring a record writes a version and confirms nothing.
    pub fn confirmed_at(&self) -> u64 {
        self.sources
            .iter()
            .filter_map(|s| crate::drain::events::captured_at(s))
            .max()
            .map(|n| n / 1_000_000_000)
            .unwrap_or(self.hlc / 1000)
    }

    /// Whether a temporary record was last confirmed so long ago that it may
    /// well be over. A time as far in the future comes of a wrong clock.
    pub fn long_unconfirmed(&self, now: u64) -> bool {
        const UNCONFIRMED_SECS: u64 = 14 * 24 * 60 * 60;
        self.temporary() && self.confirmed_at().abs_diff(now) > UNCONFIRMED_SECS
    }

    /// Whether the record's `until` day is before `today` (`YYYY-MM-DD`).
    pub fn ended(&self, today: &str) -> bool {
        !self.until.is_empty() && self.until.as_str() < today
    }

    /// What names one version among all versions of all records' ids.
    pub fn identity(&self) -> (u64, u64) {
        (self.hlc, self.machine)
    }

    pub fn newer_than(&self, other: &Version) -> bool {
        (self.hlc, self.machine) > (other.hlc, other.machine)
    }

    /// The mark that takes the place of an erased record.
    pub fn mark(id: u128, hlc: u64, machine: u64) -> Version {
        Version {
            id,
            hlc,
            machine,
            kind: ERASED.into(),
            deleted: true,
            ..Version::default()
        }
    }

    pub fn is_mark(&self) -> bool {
        self.kind == ERASED && self.deleted
    }

    /// The text of the body fields, for previews and for the index.
    pub fn body(&self) -> String {
        [&self.what, &self.why, &self.place, &self.learned]
            .into_iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn to_json(&self) -> Value {
        let s = |v: &str| Value::Str(v.to_string());
        let list =
            |items: &[String]| Value::Arr(items.iter().map(|i| Value::Str(i.clone())).collect());
        let mut m = vec![
            ("id".to_string(), Value::Str(id_hex(self.id))),
            ("hlc".to_string(), Value::Num(self.hlc as f64)),
            (
                "machine".to_string(),
                Value::Str(format!("{:016x}", self.machine)),
            ),
            ("kind".to_string(), s(&self.kind)),
            ("origin".to_string(), s(&self.origin)),
        ];
        // Empty fields are left out: most records use only some of them.
        for (key, value) in [
            ("project", &self.project),
            ("session", &self.session),
            ("title", &self.title),
            ("what", &self.what),
            ("why", &self.why),
            ("where", &self.place),
            ("learned", &self.learned),
            ("topic_key", &self.topic_key),
            ("branch", &self.branch),
            ("until", &self.until),
            ("ends_when", &self.ends_when),
        ] {
            if !value.is_empty() {
                m.push((key.to_string(), s(value)));
            }
        }
        if !self.keywords.is_empty() {
            m.push(("keywords".to_string(), list(&self.keywords)));
        }
        if !self.sources.is_empty() {
            m.push(("sources".to_string(), list(&self.sources)));
        }
        if !self.supersedes.is_empty() {
            m.push((
                "supersedes".to_string(),
                Value::Arr(
                    self.supersedes
                        .iter()
                        .map(|id| Value::Str(id_hex(*id)))
                        .collect(),
                ),
            ));
        }
        if self.seen > 0 {
            m.push(("seen".to_string(), Value::Num(f64::from(self.seen))));
        }
        if self.deleted {
            m.push(("deleted".to_string(), Value::Bool(true)));
        }
        if self.weak {
            m.push(("weak".to_string(), Value::Bool(true)));
        }
        if self.agreed {
            m.push(("agreed".to_string(), Value::Bool(true)));
        }
        if !self.trust.is_empty() {
            m.push(("trust".to_string(), Value::Str(self.trust.clone())));
        }
        if let Some((hlc, machine)) = self.based_on {
            m.push((
                "base".to_string(),
                Value::Str(format!("{hlc}-{machine:016x}")),
            ));
        }
        Value::Obj(m)
    }

    pub fn from_json(v: &Value) -> Option<Version> {
        let text = |key: &str| v.str_at(key).unwrap_or("").to_string();
        let list = |key: &str| -> Vec<String> {
            v.get(key)
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        let num = |key: &str| match v.get(key) {
            Some(Value::Num(n)) if *n >= 0.0 => Some(*n),
            _ => None,
        };
        Some(Version {
            id: parse_id(v.str_at("id")?)?,
            hlc: num("hlc")? as u64,
            machine: u64::from_str_radix(v.str_at("machine")?, 16).ok()?,
            kind: text("kind"),
            origin: text("origin"),
            project: text("project"),
            session: text("session"),
            title: text("title"),
            what: text("what"),
            why: text("why"),
            place: text("where"),
            learned: text("learned"),
            keywords: list("keywords"),
            topic_key: text("topic_key"),
            sources: list("sources"),
            supersedes: list("supersedes")
                .iter()
                .filter_map(|id| parse_id(id))
                .collect(),
            seen: num("seen").unwrap_or(0.0) as u32,
            deleted: v.get("deleted") == Some(&Value::Bool(true)),
            weak: v.get("weak") == Some(&Value::Bool(true)),
            agreed: v.get("agreed") == Some(&Value::Bool(true)),
            trust: text("trust"),
            branch: text("branch"),
            until: text("until"),
            ends_when: text("ends_when"),
            based_on: v.str_at("base").and_then(|base| {
                let (hlc, machine) = base.split_once('-')?;
                Some((hlc.parse().ok()?, u64::from_str_radix(machine, 16).ok()?))
            }),
        })
    }
}

/// Most characters of [`Version::ends_when`].
const EVENT_LIMIT: usize = 160;

/// The event of a temporary record as it is kept: one line, redacted before
/// it is cut, or half a secret would be left.
pub fn event_line(text: &str) -> String {
    let text = crate::redact::redact(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(EVENT_LIMIT)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn id_hex(id: u128) -> String {
    format!("{id:032x}")
}

pub fn parse_id(text: &str) -> Option<u128> {
    (text.len() == 32)
        .then(|| u128::from_str_radix(text, 16).ok())
        .flatten()
}

/// FNV-1a, 64 bits. A checksum and fingerprint, not a security boundary.
pub fn fnv64(seed: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325 ^ seed, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn random_id() -> u128 {
    (u128::from(crate::time::random_u64()) << 64) | u128::from(crate::time::random_u64())
}

/// The id of a keyed record — `(project, topic_key)`, a session summary, a
/// card — derived from its key so that two machines writing the same key
/// converge on one record (DESIGN.md §1.3).
pub fn keyed_id(parts: &[&str]) -> u128 {
    let mut joined = Vec::new();
    for part in parts {
        joined.extend_from_slice(part.as_bytes());
        joined.push(0);
    }
    (u128::from(fnv64(0, &joined)) << 64) | u128::from(fnv64(0x9e37_79b9_7f4a_7c15, &joined))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn sample() -> Version {
        Version {
            id: 0x0123_4567_89ab_cdef_0123_4567_89ab_cdef,
            hlc: 1_795_427_887_123,
            machine: u64::MAX - 5,
            kind: "decision".into(),
            origin: "captured".into(),
            project: "github.com/limeflash/quipu".into(),
            title: "Хук не делает fsync".into(),
            what: "The hook writes with rename only.".into(),
            keywords: vec!["fsync".into(), "spool".into()],
            supersedes: vec![7],
            seen: 2,
            ..Version::default()
        }
    }

    #[test]
    fn json_round_trip_is_exact() {
        let v = sample();
        let text = json::to_string(&v.to_json());
        assert_eq!(
            Version::from_json(&json::parse(&text).unwrap()),
            Some(v.clone())
        );
        assert!(!text.contains("\"why\""), "empty fields must be omitted");
        let tomb = Version { deleted: true, ..v };
        assert_eq!(Version::from_json(&tomb.to_json()), Some(tomb));
    }

    #[test]
    fn temporary_round_trip_and_confirmation_age() {
        let mut v = sample();
        assert!(!json::to_string(&v.to_json()).contains("ends_when"));
        assert_eq!(Version::from_json(&v.to_json()), Some(v.clone()));
        v.ends_when = "service returns".into();
        v.sources = vec![format!("{:020}-1-abcd", 100_000_000_000_u64)];
        assert_eq!(Version::from_json(&v.to_json()), Some(v.clone()));
        assert_eq!(v.confirmed_at(), 100);
        assert!(!v.long_unconfirmed(100 + 14 * 86400));
        assert!(v.long_unconfirmed(100 + 15 * 86400));
        // A clock an hour behind, and one a month behind.
        v.sources = vec![format!("{:020}-1-abcd", 40 * 86400 * 1_000_000_000_u64)];
        assert!(!v.long_unconfirmed(40 * 86400 - 3600));
        assert!(v.long_unconfirmed(10 * 86400));
    }

    #[test]
    fn order_is_by_clock_then_machine() {
        let a = Version {
            hlc: 5,
            machine: 1,
            ..Version::default()
        };
        let b = Version {
            hlc: 5,
            machine: 2,
            ..Version::default()
        };
        let c = Version {
            hlc: 6,
            machine: 0,
            ..Version::default()
        };
        assert!(b.newer_than(&a) && c.newer_than(&b) && !a.newer_than(&a));
    }

    #[test]
    fn keyed_ids_are_stable_and_distinct() {
        // The same on every machine and in every build: two machines that
        // write the same topic must land on the same record.
        assert_eq!(
            id_hex(keyed_id(&["p", "decision/x"])),
            "5cdb49b9e0700004aa3c89ac9053ca9b"
        );
        assert_ne!(
            keyed_id(&["p", "decision/x"]),
            keyed_id(&["p", "decision/y"])
        );
        assert_ne!(keyed_id(&["ab", "c"]), keyed_id(&["a", "bc"]));
        assert_eq!(parse_id(&id_hex(42)), Some(42));
        assert_eq!(parse_id("zz"), None);
    }
}
