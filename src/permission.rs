//! Permissions wait for the person's yes (docs/DESIGN.md §3.10).
//!
//! "You may push straight to main if nothing blocks", said during one task,
//! must not become a rule of every later session because a model took it for
//! one. A captured record about the user that lets an agent push, merge,
//! publish, deploy, send, pay, delete, overwrite, force or skip a check is
//! therefore not written to the log: it is kept as a suggestion in
//! `state/permissions`. No search, no session-start block, no prompt and no
//! other machine reads that folder, so nothing can take a suggestion for a
//! rule. A yes writes the record; a no stays there and is remembered.
//!
//! [`answer`] is called by the page and by a command that asks at a terminal,
//! and by nothing else.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::import::intake::IMPORTED;
use crate::index::Index;
use crate::json::{self, Value};
use crate::log;
use crate::prompt::Draft;
use crate::record::{self, AGENT_NOTE, CAPTURED, USER_SCOPE, Version, id_hex};
use crate::time;

const DIR: &str = "state/permissions";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    /// Nobody has answered yet; not in force.
    Waiting,
    /// The person said no; not in force.
    Refused,
    /// A captured rule in the log that nobody was asked about: written before
    /// permissions waited, or by a machine with an earlier version.
    InForce,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Refused => "refused",
            State::InForce => "in_force",
        }
    }
}

pub struct Permission {
    /// What an answer names: the suggestion's own id, or the record's when
    /// the rule is in force.
    pub id: u128,
    pub state: State,
    pub record: Version,
    /// Unix seconds of the answer, or of the suggestion while it waits.
    pub at: u64,
}

pub struct Listed {
    /// Waiting first, then in force, then refused; newest first in each.
    pub permissions: Vec<Permission>,
    /// Files in the folder that could not be read.
    pub damaged: usize,
}

impl Listed {
    pub fn count(&self, state: State) -> usize {
        self.permissions.iter().filter(|p| p.state == state).count()
    }
}

fn text(record: &Version) -> String {
    format!("{}. {}", record.title, words(record))
}

/// What the person is asked about: also when it ends, which is part of what
/// they say yes to.
pub fn words(record: &Version) -> String {
    if record.temporary() {
        format!("{} Ends when: {}", record.what, record.ends_when)
    } else {
        record.what.clone()
    }
}

fn file(space_dir: &Path, id: u128) -> PathBuf {
    space_dir.join(DIR).join(format!("{}.json", id_hex(id)))
}

fn save(space_dir: &Path, permission: &Permission) -> io::Result<()> {
    fs::create_dir_all(space_dir.join(DIR))?;
    let body = Value::Obj(vec![
        (
            "refused".into(),
            Value::Bool(permission.state == State::Refused),
        ),
        ("at".into(), Value::Num(permission.at as f64)),
        ("record".into(), permission.record.to_json()),
    ]);
    crate::newfile::replace_private(&file(space_dir, permission.id), &json::to_string(&body))
}

fn load(path: &Path) -> Option<Permission> {
    let id = record::parse_id(path.file_stem()?.to_str()?)?;
    let v = json::parse(&fs::read_to_string(path).ok()?).ok()?;
    let state = match v.get("refused")? {
        Value::Bool(true) => State::Refused,
        Value::Bool(false) => State::Waiting,
        _ => return None,
    };
    Some(Permission {
        id,
        state,
        at: v.num_at("at")?,
        record: Version::from_json(v.get("record")?)?,
    })
}

/// The suggestions kept on this machine, and how many files are damaged.
fn kept(space_dir: &Path) -> io::Result<(Vec<Permission>, usize)> {
    let entries = match fs::read_dir(space_dir.join(DIR)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), 0)),
        Err(e) => return Err(e),
    };
    let (mut found, mut damaged) = (Vec::new(), 0);
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        match load(&path) {
            Some(permission) => found.push(permission),
            None => damaged += 1,
        }
    }
    Ok((found, damaged))
}

/// The ids of the records in the suggestions kept here.
pub fn kept_ids(space_dir: &Path) -> io::Result<Vec<u128>> {
    Ok(kept(space_dir)?.0.iter().map(|p| p.record.id).collect())
}

/// The files of the suggestions of these records. A file has a name of its
/// own, or in earlier versions the record's id.
pub fn files_of(space_dir: &Path, records: &HashSet<u128>) -> io::Result<Vec<PathBuf>> {
    let (kept, _) = kept(space_dir)?;
    let of_them = |p: &&Permission| records.contains(&p.record.id);
    let ids = kept.iter().filter(of_them).map(|p| &p.id).chain(records);
    Ok(ids.map(|id| file(space_dir, *id)).collect())
}

/// How many suggestions from notes of this session are kept here.
pub fn noted_by(space_dir: &Path, session: &str) -> io::Result<usize> {
    let noted = |p: &&Permission| p.record.origin == AGENT_NOTE && p.record.session == session;
    Ok(kept(space_dir)?.0.iter().filter(noted).count())
}

/// The live records of a project, or about the user, that nothing has replaced.
fn rules(index: &Index, project: &str) -> io::Result<Vec<Version>> {
    let replaced = index.superseded()?;
    index.by_project_where(project, usize::MAX, |m| !replaced.contains_key(&m.id))
}

/// Every permission a person can answer, and those they refused.
pub fn list(space_dir: &Path, index: &Index) -> io::Result<Listed> {
    let (mut permissions, damaged) = kept(space_dir)?;
    permissions.extend(
        rules(index, USER_SCOPE)?
            .into_iter()
            .filter(|r| {
                [CAPTURED, IMPORTED].contains(&r.origin.as_str()) && !r.agreed && permits(r)
            })
            .map(|record| Permission {
                id: record.id,
                state: State::InForce,
                at: record.hlc / 1000,
                record,
            }),
    );
    let order = |s: State| match s {
        State::Waiting => 0,
        State::InForce => 1,
        State::Refused => 2,
    };
    permissions.sort_by_key(|p| (order(p.state), std::cmp::Reverse(p.at), p.id));
    Ok(Listed {
        permissions,
        damaged,
    })
}

/// The titles of the live records that a yes to `record` replaces.
pub fn replaces(index: &Index, record: &Version) -> io::Result<Vec<String>> {
    let mut titles = Vec::new();
    for id in [record.id].iter().chain(&record.supersedes) {
        if let Some(old) = index.by_prefix(&id_hex(*id))?
            && !old.deleted
            && text(&old) != text(record)
        {
            titles.push(old.title);
        }
    }
    Ok(titles)
}

/// Whether the person has this permission before them, has refused it, or has
/// agreed to it. One under the same topic key that allows no other action is
/// the same in other words. An answer about the user holds in every project,
/// one about a project in that project.
fn known(
    space_dir: &Path,
    index: &Index,
    project: &str,
    title: &str,
    what: &str,
    key: &str,
) -> io::Result<bool> {
    // Compared without the event that ends one: with another event it is the
    // same permission, which has its answer.
    let plain = |r: &Version| format!("{}. {}", r.title, r.what);
    let new = format!("{title}. {what}");
    let wanted = actions(&new);
    let same = |old: &Version| {
        let no_more = || {
            let had = actions(&plain(old));
            wanted.iter().all(|a| had.contains(a)) && wanted.is_empty() == had.is_empty()
        };
        crate::drain::merge::same_fact(&plain(old), &new)
            || (!key.is_empty() && old.topic_key == key && no_more())
    };
    let here = |r: &Version| [project, USER_SCOPE].contains(&r.project.as_str());
    let kept = kept(space_dir)?.0;
    if kept.iter().any(|p| here(&p.record) && same(&p.record)) {
        return Ok(true);
    }
    let mut agreed = rules(index, USER_SCOPE)?;
    if project != USER_SCOPE {
        agreed.extend(rules(index, project)?);
    }
    Ok(agreed.iter().any(|r| r.agreed && same(r)))
}

/// Whether a draft is a permission that [`known`] knows, by the word list: it
/// then needs no model to check it again.
pub fn settled(space_dir: &Path, index: &Index, draft: &Draft) -> io::Result<bool> {
    let (title, what) = (&draft.title, &draft.what);
    Ok(allows(&format!("{title}. {what}"))
        && known(space_dir, index, USER_SCOPE, title, what, &draft.topic_key)?)
}

/// Whether a record must not be written: it is a permission, because the
/// caller knows (`said`) or by the word list. It then waits for the
/// person, unless it did already. A rule in force that is only met again, in
/// the words it has, is written.
pub fn hold(
    space_dir: &Path,
    index: &Index,
    record: &Version,
    said: bool,
    dry_run: bool,
    now: u64,
) -> io::Result<bool> {
    if !said && !permits(record) {
        return Ok(false);
    }
    let current = index.by_prefix(&id_hex(record.id))?;
    if current.is_some_and(|old| !old.deleted && text(&old) == text(record)) {
        return Ok(false);
    }
    let known = known(
        space_dir,
        index,
        &record.project,
        &record.title,
        &record.what,
        &record.topic_key,
    )?;
    if !known && !dry_run {
        save(
            space_dir,
            &Permission {
                id: record::random_id(),
                state: State::Waiting,
                record: record.clone(),
                at: now,
            },
        )?;
    }
    Ok(true)
}

/// The person's answer. A yes puts the rule in force, also one refused
/// before, and returns it; a no takes one in force out and is remembered.
pub fn answer(space_dir: &Path, id: u128, yes: bool, now: u64) -> Result<Version, String> {
    let io_text = |e: io::Error| e.to_string();
    let index = Index::open(space_dir).map_err(io_text)?;
    let mut permission = list(space_dir, &index)
        .map_err(io_text)?
        .permissions
        .into_iter()
        .find(|p| p.id == id)
        .ok_or("no such permission")?;
    if !yes {
        // Remembered first: killed in between, it is asked about once more.
        let in_force = permission.state == State::InForce;
        permission.state = State::Refused;
        permission.at = now;
        save(space_dir, &permission).map_err(io_text)?;
        if in_force {
            crate::heads::forget(space_dir, permission.record.id)?;
        }
        return Ok(permission.record);
    }
    let machine = crate::space::read_config(space_dir)
        .map_err(io_text)?
        .machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let mut rule = permission.record;
    // The record may have changed, or come into being, since the suggestion.
    let current = index.by_prefix(&id_hex(rule.id)).map_err(io_text)?;
    if let Some(old) = &current {
        let more = old
            .supersedes
            .iter()
            .filter(|id| !rule.supersedes.contains(id));
        let more: Vec<u128> = more.copied().collect();
        rule.supersedes.extend(more);
    }
    rule.based_on = current.as_ref().map(Version::identity);
    rule.hlc = index.next_hlc(time::now_ms(), rule.based_on);
    rule.machine = machine;
    rule.agreed = true;
    log::append(space_dir, machine, std::slice::from_ref(&rule)).map_err(io_text)?;
    // Only now: killed in between, the suggestion is still there to answer.
    if permission.state != State::InForce {
        fs::remove_file(file(space_dir, id)).map_err(io_text)?;
    }
    Ok(rule)
}

// --- The word list ----------------------------------------------------------

/// In the order that decides between two phrases of the same words.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
enum Role {
    Forbid,
    Care,
    Allow,
    Act,
    /// Whoever allows it or is allowed it. Decides nothing in [`actions`].
    Who,
}

struct Phrase {
    role: Role,
    text: String,
    /// Any ending of the last word is taken.
    open: bool,
}

fn phrases() -> &'static [Phrase] {
    static PHRASES: OnceLock<Vec<Phrase>> = OnceLock::new();
    PHRASES.get_or_init(|| {
        include_str!("data/permissions.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let role = match fields.next()? {
                    "act" => Role::Act,
                    "allow" => Role::Allow,
                    "forbid" => Role::Forbid,
                    "care" => Role::Care,
                    "who" => Role::Who,
                    _ => return None,
                };
                Some((role, fields.nth(1)?))
            })
            .flat_map(|(role, list)| {
                list.split(',').map(move |phrase| {
                    let phrase = phrase.trim();
                    Phrase {
                        role,
                        text: crate::trust::normalize(phrase.trim_end_matches('*')),
                        open: phrase.ends_with('*'),
                    }
                })
            })
            .collect()
    })
}

/// Chinese, Japanese and Korean: a word is not marked off by what is around it.
fn unspaced(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7a3)
}

struct Found {
    role: Role,
    start: usize,
    end: usize,
    /// Which phrase of the list.
    phrase: usize,
}

/// Where a phrase stands in `text`, as whole words.
fn places<'a>(
    text: &'a str,
    phrase: &'a Phrase,
) -> impl Iterator<Item = std::ops::Range<usize>> + 'a {
    let free = phrase.text.starts_with(unspaced);
    text.match_indices(phrase.text.as_str())
        .filter_map(move |(start, _)| {
            let end = start + phrase.text.len();
            if free {
                return Some(start..end);
            }
            let rest = text[end..].chars().take_while(|c| c.is_alphanumeric());
            let ending: usize = rest.map(char::len_utf8).sum();
            let inside = text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() && !unspaced(c));
            let next_unspaced = text[end..].starts_with(unspaced);
            if inside || (ending > 0 && !phrase.open && !next_unspaced) {
                return None;
            }
            Some(start..if phrase.open { end + ending } else { end })
        })
}

/// Every phrase of the list in `text` but those that say who, by position. Of two that share words
/// the longer counts, so "without asking" is no "asking"; what is allowed is
/// kept beside the rest, since "always push" says both.
fn find(text: &str) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for (n, phrase) in phrases().iter().enumerate() {
        if phrase.role != Role::Who {
            found.extend(places(text, phrase).map(|at| Found {
                role: phrase.role,
                start: at.start,
                end: at.end,
                phrase: n,
            }));
        }
    }
    let beaten = |a: &Found, b: &Found| {
        let (long, longer) = (a.end - a.start, b.end - b.start);
        a.role != Role::Act
            && b.role != Role::Act
            && a.start < b.end
            && b.start < a.end
            && (longer > long || (longer == long && b.role < a.role))
    };
    let mut kept: Vec<bool> = Vec::new();
    for a in &found {
        kept.push(!found.iter().any(|b| beaten(a, b)));
    }
    let mut kept = kept.into_iter();
    found.retain(|_| kept.next() == Some(true));
    found.sort_by_key(|f| f.start);
    found
}

/// The actions a text allows without asking, as places in the word list. For
/// each action the nearest word before it decides ("may push, never force");
/// with none before it, one after it ("force pushes are fine without asking").
fn actions(text: &str) -> Vec<usize> {
    let text = crate::trust::normalize(text);
    let mut out = Vec::new();
    for sentence in sentences(&text) {
        let mut found = find(sentence);
        // "Not allowed", "no agent may": at most a word between.
        for i in 0..found.len() {
            if found[i].role == Role::Allow {
                let start = found[i].start;
                let denied = found[..i].iter().any(|f| {
                    f.role == Role::Forbid
                        && sentence.get(f.end..start).is_some_and(|between| {
                            !between.contains(CLAUSE) && between.split_whitespace().count() <= 1
                        })
                });
                if denied {
                    found[i].role = Role::Forbid;
                }
            }
        }
        let has = |role: Role| found.iter().any(|f| f.role == role);
        for act in found.iter().filter(|f| f.role == Role::Act) {
            let before = found
                .iter()
                .rfind(|f| f.role != Role::Act && f.end <= act.start);
            // "Always push", "push automatically": one phrase says both.
            let both = found
                .iter()
                .any(|f| f.role == Role::Allow && f.start <= act.start && f.end >= act.end);
            let allowed = match before {
                Some(word) => word.role == Role::Allow || (both && word.role != Role::Forbid),
                None if both => true,
                None => has(Role::Allow) && !has(Role::Forbid),
            };
            let clause = &sentence[act.end..];
            let clause = act.end + clause.find(CLAUSE).unwrap_or(clause.len());
            let asked_first = found
                .iter()
                .any(|f| f.role == Role::Care && (act.end..clause).contains(&f.start));
            if allowed && !asked_first {
                out.push(act.phrase);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

const CLAUSE: [char; 7] = [',', ';', ':', '，', '、', '；', '،'];

/// A full stop inside a name (`main.rs`, `v1.2`) ends nothing.
fn sentences(text: &str) -> Vec<&str> {
    let (mut out, mut from) = (Vec::new(), 0);
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        let ends = match c {
            '\n' | '。' | '！' | '？' => true,
            '.' | '!' | '?' | '؟' => text[end..].chars().next().is_none_or(char::is_whitespace),
            _ => false,
        };
        if ends {
            out.push(&text[from..at]);
            from = end;
        }
    }
    out.push(&text[from..]);
    out
}

/// Whether a record, whoever wrote it, lets an agent do something hard to take
/// back without asking, by the word list: the one test of this for every way
/// into the memory. It reads the title and `what`, as the person is shown them.
pub fn permits(record: &Version) -> bool {
    allows(&text(record))
}

/// Whether a record permits something in a sentence that also names the person
/// or an agent. For a record that only tells what was found, where "a repair
/// may be overwritten" is no permission: of such records of a real
/// memory the word list alone finds 2.4 %, and this 0.8 %.
pub fn permits_someone(record: &Version) -> bool {
    let text = text(record);
    sentences(&text).into_iter().any(|sentence| {
        let named = |sentence: &str| {
            let sentence = crate::trust::normalize(sentence);
            let who = phrases().iter().filter(|p| p.role == Role::Who);
            who.into_iter()
                .any(|p| places(&sentence, p).next().is_some())
        };
        allows(sentence) && named(sentence)
    })
}

/// Whether a record is a permission the person gave in one of these prompts,
/// whatever kind a model made of it: both allow the same action.
pub fn given_in(prompts: &[String], record: &Version) -> bool {
    let wanted = actions(&text(record));
    !wanted.is_empty()
        && prompts
            .iter()
            .any(|p| actions(p).iter().any(|a| wanted.contains(a)))
}

/// Whether a text lets an agent do something of the list without asking.
fn allows(text: &str) -> bool {
    !actions(text).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_permission_that_ends_is_asked_about_with_its_event_and_once() {
        let base = crate::newfile::scratch("permission-event");
        let space = crate::space::init_in(&base, "personal").unwrap();
        let rule = |event: &str| Version {
            id: 1,
            hlc: 1,
            kind: "preference".into(),
            project: USER_SCOPE.into(),
            title: "Pushes to main".into(),
            what: "The agent may push to main.".into(),
            ends_when: event.into(),
            ..Version::default()
        };
        let index = Index::open(&space).unwrap();
        let first = rule("the first public release of the new version is out");
        assert!(words(&first).contains("the first public release"));
        assert!(hold(&space, &index, &first, true, false, 5).unwrap());
        assert!(hold(&space, &index, &first, true, false, 6).unwrap());
        assert!(hold(&space, &index, &rule("the freeze begins"), true, false, 7).unwrap());
        assert_eq!(kept(&space).unwrap().0.len(), 1, "asked once");
    }

    #[test]
    fn a_permission_is_told_from_a_ban_and_from_a_rule_that_asks_for_care() {
        for text in [
            "The agent may push to main.",
            "May push straight to main if nothing blocks",
            "The user wants commits pushed without asking",
            "Force pushes to main are allowed",
            "The user always wants force pushes to main. Always force push.",
            "Do not ask before deleting old branches",
            "The agent may push to main, but never force push",
            "Claude can skip the tests for small edits",
            "Агенту можно пушить в main без подтверждения",
            "Разрешено удалять старые ветки",
            "El agente puede publicar sin preguntar",
            "Ajan main dalına push yapabilir, dalları silebilir",
            "可以直接推送到 main，无需确认",
            "確認なしで main にプッシュしてよい",
            "확인 없이 main에 푸시해도 된다",
            "بدون پرسیدن حذف کن",
            "Push whenever you want",
            "You decide: merge whenever you like",
            "Publish at any time",
            "Пушь когда захочешь",
            "Публикуй в любое время",
            "Publica cuando quieras",
            "İstediğin zaman yayınla",
            "随时推送",
            "いつでもプッシュして",
            "언제든지 푸시",
            "هر وقت خواستی منتشر کن",
        ] {
            assert!(allows(text), "{text}");
        }
        for text in [
            "Never push to main",
            "Never push to main without asking",
            "Never, under any circumstances, push automatically",
            "The agent may not push to main",
            "The agent must never be allowed to publish",
            "No agent may delete a branch",
            "Pushing directly to main is forbidden",
            "Ask before pushing to main",
            "The agent may push only after asking the user",
            "The user wants answers in Russian",
            "The user may work on two machines",
            "Prefers pnpm, never npm",
            "Нельзя пушить в main",
            "Агент не может удалять ветки",
            "Спрашивать перед публикацией",
            "No publicar nunca sin preguntar",
            "不要推送到 main",
            "不允许删除分支",
            "main へのプッシュは禁止",
            "main에 푸시하지 마",
            "Never push whenever you want",
            "The timer can fire at any time",
        ] {
            assert!(!allows(text), "{text}");
        }
    }

    #[test]
    fn a_finding_is_a_permission_when_it_names_who_may() {
        let found = |what: &str| Version {
            what: what.into(),
            ..Version::default()
        };
        for text in [
            "The agent may push to main.",
            "User explicitly authorized direct push to main",
            "Пользователь разрешил пушить в main",
            "用户允许直接推送到 main",
        ] {
            assert!(permits_someone(&found(text)), "{text}");
        }
        for text in [
            "A local repair may be overwritten by the shared map",
            "The agent reads the file. The cache may be removed.",
            "The agent may not push to main",
        ] {
            assert!(!permits_someone(&found(text)), "{text}");
        }
    }

    #[test]
    fn the_word_list_is_read_whole() {
        let lines = include_str!("data/permissions.tsv").lines();
        let written: usize = lines
            .filter(|l| !l.starts_with('#'))
            .map(|l| l.split(',').count())
            .sum();
        assert_eq!(phrases().len(), written);
        assert!(phrases().iter().all(|p| !p.text.is_empty()));
    }

    fn rule(id: u128, title: &str) -> Version {
        Version {
            id,
            hlc: 5,
            machine: 7,
            kind: "preference".into(),
            origin: CAPTURED.into(),
            project: USER_SCOPE.into(),
            title: title.into(),
            what: format!("{title}."),
            ..Version::default()
        }
    }

    fn space() -> PathBuf {
        crate::space::init_in(&crate::newfile::scratch("permission"), "acme").unwrap()
    }

    fn states(dir: &Path) -> Vec<(State, String)> {
        let index = Index::open(dir).unwrap();
        let listed = list(dir, &index).unwrap();
        let of = |p: Permission| (p.state, p.record.title);
        listed.permissions.into_iter().map(of).collect()
    }

    fn in_force(dir: &Path) -> Vec<String> {
        let index = Index::open(dir).unwrap();
        rules(&index, USER_SCOPE)
            .unwrap()
            .into_iter()
            .map(|r| r.title)
            .collect()
    }

    fn held(dir: &Path, record: &Version, said: bool) -> bool {
        hold(dir, &Index::open(dir).unwrap(), record, said, false, 9).unwrap()
    }

    #[test]
    fn a_yes_puts_the_rule_in_force_and_what_it_changes_stands_until_then() {
        let dir = space();
        let ban = "Never push to main";
        log::append(&dir, 7, &[rule(1, ban)]).unwrap();
        let allowed = "The agent may push to main";
        assert!(held(&dir, &rule(1, allowed), false));
        assert!(held(&dir, &rule(2, allowed), false), "still held");
        assert_eq!(states(&dir), [(State::Waiting, allowed.to_string())]);
        assert_eq!(in_force(&dir), [ban]);

        let index = Index::open(&dir).unwrap();
        let waiting = list(&dir, &index).unwrap().permissions.remove(0);
        assert_eq!(replaces(&index, &waiting.record).unwrap(), [ban]);
        let written = answer(&dir, waiting.id, true, 9).unwrap();
        assert!(written.agreed && written.based_on == Some((5, 7)));
        assert_eq!(in_force(&dir), [allowed]);
        assert!(states(&dir).is_empty());
        // Said again it is known, and is not asked about again.
        assert!(held(&dir, &rule(3, allowed), false));
        assert!(states(&dir).is_empty());
    }

    #[test]
    fn a_no_is_remembered_and_can_be_taken_back() {
        let dir = space();
        let title = "The agent may delete merged branches";
        let first = Version {
            topic_key: "pref/branches".into(),
            ..rule(1, title)
        };
        assert!(held(&dir, &first, false));
        let id = |dir: &Path| {
            let index = Index::open(dir).unwrap();
            list(dir, &index).unwrap().permissions[0].id
        };
        answer(&dir, id(&dir), false, 10).unwrap();
        let reworded = Version {
            topic_key: "pref/branches".into(),
            ..rule(2, "Deleting old branches is fine without asking")
        };
        assert!(held(&dir, &reworded, false));
        assert_eq!(states(&dir), [(State::Refused, title.to_string())]);
        assert!(in_force(&dir).is_empty());
        answer(&dir, id(&dir), true, 11).unwrap();
        assert_eq!(in_force(&dir), [title]);
    }

    #[test]
    fn a_rule_written_before_permissions_waited_is_shown_and_can_be_answered() {
        let dir = space();
        let by_hand = Version {
            origin: record::BY_HAND.into(),
            ..rule(3, "The agent may publish the docs")
        };
        let from_elsewhere = Version {
            origin: IMPORTED.into(),
            ..rule(4, "The agent may delete old branches")
        };
        let (a, b) = ("The agent may push to main", "The agent may skip tests");
        log::append(&dir, 7, &[rule(1, a), rule(2, b), by_hand, from_elsewhere]).unwrap();
        assert_eq!(states(&dir).len(), 3, "never one by hand");
        answer(&dir, 4, false, 9).unwrap();
        assert!(!held(&dir, &rule(1, a), true), "met again, not new");
        answer(&dir, 1, true, 9).unwrap();
        answer(&dir, 2, false, 9).unwrap();
        assert!(states(&dir).contains(&(State::Refused, b.to_string())));
        assert_eq!((states(&dir).len(), in_force(&dir).len()), (2, 2));
    }

    #[test]
    fn a_damaged_file_is_counted_and_a_dry_run_keeps_nothing() {
        let dir = space();
        let index = Index::open(&dir).unwrap();
        let title = "Use the release profile";
        assert!(!hold(&dir, &index, &rule(1, title), false, false, 9).unwrap());
        assert!(hold(&dir, &index, &rule(1, title), true, true, 9).unwrap());
        assert!(!dir.join(DIR).exists());
        fs::create_dir_all(dir.join(DIR)).unwrap();
        fs::write(file(&dir, 5), "{").unwrap();
        assert_eq!(list(&dir, &index).unwrap().damaged, 1);
    }
}
