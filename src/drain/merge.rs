//! What a draft of the model's becomes: a new record, the next version of one
//! that exists, or nothing; and which records it replaces (docs/DESIGN.md §3.4).

use std::io;

use crate::index::Index;
use crate::prompt::Draft;
use crate::record::{
    self, BY_HAND, CAPTURED, EVOLVING, EXCHANGE, LEARNING, USER_KINDS, USER_SCOPE, Version, id_hex,
};
use crate::search::{Query, is_stopword, whole_words};
use crate::trust;

use super::events::{STALE_CLAIM_SECS, captured_at};
use super::session::Session;

/// Records one draft may mark as replaced.
const MAX_SUPERSEDES: usize = 3;
/// Two records this alike are the same record.
const NEAR_DUPLICATE: f32 = 0.8;
/// Title likeness at which a lesson is taken for one of another session
/// met again. Set on the lessons a replay of real sessions wrote: the same
/// trap in other words scored 0.38 to 0.65, the closest different one 0.22.
const MET_AGAIN: f32 = 0.35;

fn normalized(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Share of words two texts have in common.
fn likeness(a: &str, b: &str) -> f32 {
    let set = |text: &str| {
        let mut words = whole_words(text);
        words.sort();
        words.dedup();
        words
    };
    let (a, b) = (set(a), set(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = a.iter().filter(|w| b.binary_search(w).is_ok()).count();
    common as f32 / (a.len() + b.len() - common) as f32
}

/// Whether two texts say the same, word for word or nearly.
pub(crate) fn same_fact(a: &str, b: &str) -> bool {
    normalized(a) == normalized(b) || likeness(a, b) >= NEAR_DUPLICATE
}

/// How often a text says no. A word of these that comes or goes turns the
/// sense around, however alike the texts are.
fn denials(text: &str) -> usize {
    const WORDS: [&str; 8] = [
        "not", "no", "never", "without", "nor", "neither", "none", "cannot",
    ];
    text.to_lowercase()
        .replace('\u{2019}', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| WORDS.contains(word) || word.ends_with("n't"))
        .count()
}

/// The values in a text, in its order: every number, digit run by digit run
/// (`1.2.3` is three), and every letter that stands alone (`5 s`, `5s`,
/// `drive C`). [`whole_words`] has neither the short ones nor the order. Left
/// out are words of one letter, `e.g.`, and the endings in `it's` and
/// `file(s)`.
fn values(text: &str) -> Vec<String> {
    let text = text
        .to_lowercase()
        .replace('\u{2019}', "'")
        .replace("e.g.", " ")
        .replace("i.e.", " ");
    let mut out = Vec::new();
    // The two characters before the run.
    let mut before = (' ', ' ');
    let chars: Vec<char> = text.chars().collect();
    for run in chars.chunk_by(|a, b| {
        a.is_alphanumeric() && b.is_alphanumeric() && a.is_numeric() == b.is_numeric()
    }) {
        let word = String::from_iter(run);
        if run[0].is_numeric() {
            let negative = before.1 == '-' && !before.0.is_alphanumeric();
            out.push(if negative { format!("-{word}") } else { word });
        } else if run.len() == 1 && run[0].is_alphabetic() {
            let ending = match before {
                (c, '\'') => c.is_alphanumeric() || "`\")]".contains(c),
                (c, '(') => c.is_alphabetic() && word == "s",
                _ => false,
            };
            // The Russian second is spelled as the word for "with".
            let second =
                word == "с" && (before.1.is_numeric() || before.1 == ' ' && before.0.is_numeric());
            let is_word = is_stopword(&word) || ["i", "а"].contains(&word.as_str());
            if !ending && (second || !is_word) {
                out.push(word);
            }
        }
        for c in run {
            before = (before.1, *c);
        }
    }
    out
}

/// Whether `new` states something that `old` does not: a word it lacks, a
/// value it lacks or has in another place, or a "not" that came or went.
fn says_otherwise(old: &str, new: &str) -> bool {
    let known = whole_words(old);
    let had = values(old);
    let mut had = had.iter();
    denials(old) != denials(new)
        || whole_words(new).iter().any(|word| !known.contains(word))
        // Values that only went away change nothing: the rest are in order.
        || !values(new).iter().all(|value| had.any(|h| h == value))
}

/// How much a text says: its length plus a bonus for words the other lacks.
fn richness(text: &str, other: &str) -> usize {
    let theirs = whole_words(other);
    let mut mine = whole_words(text);
    let count = mine.len();
    mine.sort();
    mine.dedup();
    count + 10 * mine.iter().filter(|w| !theirs.contains(w)).count()
}

/// Marks records as replaced by `version`: each once, and never itself.
pub(super) fn replaces(version: &mut Version, outdated: impl IntoIterator<Item = u128>) {
    for old in outdated {
        if old != version.id && !version.supersedes.contains(&old) {
            version.supersedes.push(old);
        }
    }
}

/// The record that an id in a reply names, of those the model could be shown.
pub(super) fn listed<'a>(
    id: &str,
    mine: &'a [Version],
    related: &'a [Version],
) -> Option<&'a Version> {
    mine.iter()
        .chain(related)
        .find(|r| id_hex(r.id).starts_with(id))
}

/// How many ids of a draft name a record that `version`, which was made from
/// it, neither continues nor replaces, whatever the reason. Not counted: those
/// beyond the number a record may replace.
pub(super) fn links_without_effect(
    draft: &Draft,
    version: &Version,
    mine: &[Version],
    related: &[Version],
) -> usize {
    let mut named: Vec<u128> = draft
        .updates
        .iter()
        .chain(draft.supersedes.iter().take(MAX_SUPERSEDES))
        .filter_map(|id| listed(id, mine, related))
        .map(|r| r.id)
        .filter(|id| *id != version.id && !version.supersedes.contains(id))
        .collect();
    named.sort_unstable();
    named.dedup();
    named.len()
}

impl Session<'_> {
    /// Whether `record` was made from work done after the events being
    /// drained, or written by hand after it: a session that failed is taken
    /// after later ones. Others may have worked between its turns: against
    /// their records what it says is as old as the events `cited`. A time
    /// that a drain begun at `now` cannot reach is no answer, the clock was
    /// wrong then.
    pub(super) fn came_later(&self, record: &Version, cited: &[String]) -> bool {
        let last = |events: &[String]| events.iter().filter_map(|e| captured_at(e)).max();
        let between = self.begun && record.session != self.id;
        let here = between.then_some(cited).and_then(last);
        let by_hand = (record.origin == BY_HAND).then_some(record.hlc.saturating_mul(1_000_000));
        let there = by_hand.or_else(|| last(&record.sources));
        there > here.or_else(|| captured_at(&self.last_event))
            && there.is_some_and(|at| at / 1_000_000_000 <= self.opts.now + STALE_CLAIM_SECS)
    }

    /// Whether `record` is a trap that another session recorded: met again,
    /// it is rewritten (DESIGN.md §3.9). One kept as a bugfix or a discovery,
    /// before lessons had a kind of their own, then becomes the lesson.
    fn known_trap(&self, record: &Version) -> bool {
        [LEARNING, "bugfix", "discovery"].contains(&record.kind.as_str())
            && !record.temporary()
            && record.topic_key.is_empty()
            && record.origin != BY_HAND
            && !record.deleted
            && record.session != self.id
    }

    /// Makes `version` the next version of `old`. What `old` replaced stays
    /// replaced: only the newest version of a record says what it replaces.
    fn rewrites(&self, version: &mut Version, old: &Version) {
        version.id = old.id;
        version.based_on = Some(old.identity());
        version.trust = trust::lower(&old.trust, &version.trust).to_string();
        version.seen = old.seen;
        // Words alone do not tell of a branch.
        if !self.branches.contains_key(&version.project) {
            version.branch.clone_from(&old.branch);
        }
        replaces(version, old.supersedes.iter().copied());
    }

    /// Places one draft (see [`Session::place`]) and records which listed
    /// records, if any, it makes out of date. `None` when the draft is out of
    /// date itself.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn merge(
        &mut self,
        mut draft: Draft,
        trust: &str,
        project: &str,
        sources: &[String],
        index: &Index,
        mine: &[Version],
        related: &[Version],
    ) -> io::Result<Option<Version>> {
        // The listed record an id names. What is known about the user gives
        // way only to what the user said, which has been checked, and what
        // was written by hand not to a batch that read the outside world.
        let about_user = USER_KINDS.contains(&draft.kind.as_str());
        let outside = self.outside;
        let shown = |id: &String| {
            listed(id, mine, related)
                .filter(|r| about_user || !USER_KINDS.contains(&r.kind.as_str()))
                .filter(|r| !outside || r.origin != BY_HAND)
        };
        // A record about the user goes to the user scope, whatever project
        // the work was in.
        let project = if about_user { USER_SCOPE } else { project };
        let mut cited: Vec<String> = draft
            .sources
            .iter()
            .filter_map(|n| sources.get(n - 1).cloned())
            .collect();
        // What rests on words alone can be from any turn of the batch, the
        // first or the last.
        let words_alone = cited.is_empty();
        if words_alone {
            cited.push(self.first_end.clone());
        }
        // What later work has said of the same thing stands.
        let replaced = index.superseded()?;
        // More about a temporary record does not make it last: it keeps its
        // event until a draft replaces it. A draft with a topic, or one that
        // replaces it or a lasting record, is about the usual state.
        let more = draft.updates.iter().filter_map(shown).find(|r| {
            r.temporary()
                && r.origin != BY_HAND
                && r.project == project
                && !draft
                    .supersedes
                    .iter()
                    .filter_map(shown)
                    .any(|s| s.id == r.id || !s.temporary())
        });
        if let Some(old) = more
            && draft.ends_when.is_empty()
            && draft.topic_key.is_empty()
            && draft.kind != LEARNING
        {
            draft.ends_when.clone_from(&old.ends_when);
        }
        // A temporary record reaches no lasting one, whatever the model named.
        let temporary = !draft.ends_when.is_empty();
        if temporary {
            draft.topic_key.clear();
        }
        let ids = draft.updates.iter().chain(&draft.supersedes);
        let mut named: Vec<u128> = ids.filter_map(shown).map(|r| r.id).collect();
        if !draft.topic_key.is_empty() {
            let (id, closed) = index.topic(project, &draft.topic_key)?;
            named.push(id);
            named.extend(closed);
        }
        while let Some(id) = named.pop() {
            named.extend(replaced.get(&id));
            let now = index.by_prefix(&id_hex(id))?.filter(|r| !r.deleted);
            let Some(now) = now.filter(|r| self.came_later(r, &cited)) else {
                continue;
            };
            if draft.kind != LEARNING && (!words_alone || self.came_later(&now, &[])) {
                return Ok(None);
            }
            // Which of the two was said last is not known, or the draft is a
            // lesson, which does not go out of date: both are kept.
            draft.topic_key.clear();
            draft.updates.clear();
            draft.supersedes.clear();
        }
        // A rule by hand that is named as revised stays beside the draft: the
        // check was shown only the new words, not what they would take away.
        let outdated: Vec<u128> = draft
            .supersedes
            .iter()
            .filter_map(shown)
            .filter(|r| !temporary || r.temporary())
            .map(|r| r.id)
            .take(MAX_SUPERSEDES)
            .collect();
        // The record this draft continues, which stays in its project: one
        // this session captured itself, but no exchange, which holds what was
        // said, and none that was replaced, or the draft would stay hidden
        // with it. Three may name a record of an earlier session: a changed
        // rule about the user, a trap met again, and a temporary state.
        let continued = draft.updates.iter().filter_map(shown).find(|r| {
            r.temporary() == temporary
                && r.project == project
                && r.kind != EXCHANGE
                && !replaced.contains_key(&r.id)
                && (mine.iter().any(|m| m.id == r.id)
                    || ((about_user || temporary) && r.origin != BY_HAND && !r.deleted)
                    || (draft.kind == LEARNING && self.known_trap(r)))
        });
        let mut version = self.place(draft, trust, project, cited, index, continued)?;
        replaces(&mut version, outdated);
        Ok(Some(version))
    }

    /// Applies the merge ladder of DESIGN.md §3.4 to one draft and returns
    /// the version to write.
    fn place(
        &mut self,
        draft: Draft,
        trust: &str,
        project: &str,
        cited: Vec<String>,
        index: &Index,
        continued: Option<&Version>,
    ) -> io::Result<Version> {
        let mut version = Version {
            id: record::random_id(),
            hlc: self.next_hlc(index),
            machine: self.opts.machine,
            kind: draft.kind.clone(),
            origin: CAPTURED.into(),
            project: project.to_string(),
            session: self.id.clone(),
            title: draft.title,
            what: draft.what,
            why: draft.why,
            place: draft.place,
            learned: draft.learned,
            keywords: draft.keywords,
            sources: cited,
            trust: trust.to_string(),
            branch: self.branches.get(project).cloned().unwrap_or_default(),
            until: draft.until.clone(),
            ends_when: draft.ends_when.clone(),
            ..Version::default()
        };

        // 1. Continuation, or a trap of another session met again.
        if let Some(old) = continued {
            self.rewrites(&mut version, old);
            version.topic_key.clone_from(&old.topic_key);
            // A record that lives under a topic key keeps its kind.
            if !old.topic_key.is_empty() {
                version.kind.clone_from(&old.kind);
            }
            if old.session != self.id {
                version.seen = old.seen.saturating_add(1);
            }
            return Ok(version);
        }

        // 2. Topic key: one record per key. It never changes its kind and
        //    never overwrites what a person or an agent wrote by hand.
        if !draft.topic_key.is_empty() && EVOLVING.contains(&version.kind.as_str()) {
            let (id, closed) = index.topic(project, &draft.topic_key)?;
            match index.by_prefix(&id_hex(id))? {
                Some(old) if (old.origin == BY_HAND || old.temporary()) && !old.deleted => {}
                Some(old) if !old.deleted => {
                    self.rewrites(&mut version, &old);
                    version.kind = old.kind;
                    version.topic_key = draft.topic_key;
                    return Ok(version);
                }
                _ => {
                    version.id = id;
                    version.topic_key = draft.topic_key;
                    // What a person wrote comes back when they take away what
                    // had replaced it.
                    for id in closed {
                        let old = index.by_prefix(&id_hex(id))?;
                        if old.is_none_or(|r| r.origin != BY_HAND) {
                            replaces(&mut version, [id]);
                        }
                    }
                    return Ok(version);
                }
            }
        }

        // A lesson whose title is close to a trap is that trap met again.
        // Likeness alone, here and below, leads to no record that this reply
        // has written already: its text would be lost.
        if version.kind == LEARNING {
            let query = Query {
                text: &version.title,
                project: Some(project),
                limit: 5,
                ..Query::default()
            };
            if let Some(old) = index
                .search(&query)?
                .into_iter()
                .filter(|hit| hit.superseded_by.is_none())
                .map(|h| h.record)
                .find(|old| {
                    self.known_trap(old)
                        && !self.written.contains(&old.id)
                        && !self.came_later(old, &version.sources)
                        && likeness(&old.title, &version.title) >= MET_AGAIN
                })
            {
                self.rewrites(&mut version, &old);
                version.seen = old.seen.saturating_add(1);
                return Ok(version);
            }
        }

        // 3 and 4. The same fact again, word for word or nearly: reinforce
        //    the record that exists and keep the richer text. A record that
        //    this reply replaces is not the same fact, however alike the words,
        //    and in one that was replaced already it would stay hidden.
        let text = format!("{} {}", version.title, version.what);
        let query = Query {
            text: &version.title,
            project: Some(project),
            kind: Some(&version.kind),
            limit: 5,
            ..Query::default()
        };
        let mut hits = index.search(&query)?;
        // The usual state and its stand-in are alike: a draft without the
        // condition belongs to the one whose words it has.
        if hits.iter().any(|hit| hit.record.temporary()) {
            let alike = |old: &Version| likeness(&format!("{} {}", old.title, old.what), &text);
            hits.sort_by(|a, b| alike(&b.record).total_cmp(&alike(&a.record)));
        }
        for hit in hits {
            let old = hit.record;
            let old_text = format!("{} {}", old.title, old.what);
            if version.temporary() && !old.temporary() {
                continue;
            }
            let later = self.came_later(&old, &version.sources);
            let mut replaced = self.outdated.iter().filter(|_| !later);
            if old.origin == BY_HAND
                || old.agreed
                || hit.superseded_by.is_some()
                || self.written.contains(&old.id)
                || replaced.any(|id| id_hex(old.id).starts_with(id.as_str()))
                || !same_fact(&old_text, &text)
            {
                continue;
            }
            // What changed has its last wording, however short: a rule by any
            // difference, another fact by a word or a value that is new ("port
            // 5433", "8 s") or by a "not" that came or went.
            let changed = if version.project == USER_SCOPE {
                normalized(&old_text) != normalized(&text)
            } else {
                says_otherwise(&old_text, &text)
            };
            // Likeness alone does not end a temporary record: that the usual
            // state is told again does not say that it is back. What follows
            // is less alike, and must not take the words of the stand-in.
            if !version.temporary() && old.temporary() && changed {
                break;
            }
            // A fact that changed has the last day it was told with, or none.
            let until = if later || !changed && version.until.is_empty() {
                old.until.clone()
            } else {
                version.until.clone()
            };
            let ends_when = if version.temporary() && !later {
                version.ends_when.clone()
            } else {
                old.ends_when.clone()
            };
            let keep_text =
                later || !changed && richness(&old_text, &text) >= richness(&text, &old_text);
            self.rewrites(&mut version, &old);
            version.seen = old.seen.saturating_add(1);
            let mut sources = old.sources.clone();
            sources.append(&mut version.sources);
            sources.dedup();
            version.sources = sources;
            if keep_text {
                return Ok(Version {
                    trust: version.trust,
                    hlc: version.hlc,
                    machine: version.machine,
                    seen: version.seen,
                    sources: version.sources,
                    based_on: version.based_on,
                    until,
                    ends_when,
                    ..old
                });
            }
            version.until = until;
            version.ends_when = ends_when;
            version.topic_key = old.topic_key;
            return Ok(version);
        }
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Class;
    use crate::drain::calls::CALLS_FILE;
    use crate::drain::drain;
    use crate::drain::session::MAX_BATCH_CHARS;
    use crate::drain::tests::*;
    use crate::json;
    use crate::log;
    use crate::permission;
    use crate::record::short_id;
    use std::fs;
    use std::path::Path;

    /// Drains one turn of `session` with a reply that holds one record.
    fn told(space: &Path, session: &str, from: usize, record: &str) {
        turn(space, session, from);
        let reply = format!(r#"{{"records":[{record}],"summary":{{"goal":"More"}}}}"#);
        drain(&opts(space, false), &chain(space, vec![Ok(&reply)])).unwrap();
    }

    /// The records of kind `config` that stand, oldest first.
    fn standing(space: &Path) -> Vec<Version> {
        let index = Index::open(space).unwrap();
        let replaced = index.superseded().unwrap();
        let mut out = index.by_project("", 50).unwrap();
        out.retain(|r| r.kind == "config" && !r.deleted && !replaced.contains_key(&r.id));
        out.sort_by_key(|r| r.hlc);
        out
    }

    const LASTING: &str = r#"{"kind":"config","title":"Hook package source","what":"All packages of this project come from the registry.","topic_key":"config/source","sources":[2]}"#;

    fn mirror(what: &str, more: &str) -> String {
        format!(
            r#"{{"kind":"config","title":"Hook package source","what":"All packages of this project come from the {what}.","sources":[2]{more}}}"#
        )
    }

    const EVENT: &str = r#","ends_when":"the registry answers again""#;

    #[test]
    fn a_temporary_record_leaves_the_lasting_one_and_is_closed_by_a_link() {
        for named in ["updates", "supersedes", "topic_key", ""] {
            let space = temp_space();
            told(&space, "s1", 1, LASTING);
            let usual = standing(&space).remove(0);
            let link = match named {
                "" => String::new(),
                "topic_key" => r#","topic_key":"config/source""#.into(),
                _ => format!(r#","{named}":"{}""#, short_id(usual.id)),
            };
            // In the same session, where `updates` would rewrite.
            told(
                &space,
                "s1",
                10,
                &mirror("mirror", &format!("{EVENT}{link}")),
            );
            let both = standing(&space);
            assert_eq!(both.len(), 2, "{named}");
            assert_eq!(both[0], usual, "{named}: untouched");
            assert!(both[1].temporary() && both[1].topic_key.is_empty());

            let closes = |id| {
                format!(
                    r#"{{"kind":"config","title":"Registry is back","what":"The registry works, no mirror is needed.","supersedes":"{}"}}"#,
                    short_id(id)
                )
            };
            told(&space, "s1", 20, &closes(both[1].id));
            let after = standing(&space);
            assert_eq!(after.len(), 2, "{named}");
            assert_eq!(after[0], usual);
            assert!(after[1].supersedes.contains(&both[1].id) && !after[1].temporary());

            // The next outage is a record of its own.
            told(&space, "s3", 30, &mirror("mirror", EVENT));
            let again = standing(&space);
            assert_eq!(again.len(), 3, "{named}");
            assert!(again[2].temporary() && again[2].id != both[1].id);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_temporary_record_met_again_keeps_or_changes_its_event() {
        let space = temp_space();
        told(&space, "s1", 1, LASTING);
        told(&space, "s2", 10, &mirror("mirror", EVENT));
        let usual = standing(&space).remove(0);
        let first = standing(&space).remove(1);

        // Said again without the condition: confirmed, still temporary, and
        // the lasting record like it does not take the words.
        told(&space, "s3", 20, &mirror("mirror", ""));
        let now = standing(&space);
        assert_eq!((now.len(), &now[0]), (2, &usual));
        assert_eq!((now[1].id, &now[1].ends_when), (first.id, &first.ends_when));
        assert!(now[1].sources.iter().max() > first.sources.iter().max());

        // The usual state told again ends nothing.
        told(&space, "s4", 30, &mirror("registry", ""));
        let now = standing(&space);
        assert_eq!(now.len(), 2);
        assert!(now.iter().any(|r| r.id == first.id && r.temporary()));

        // Only the event changed.
        let other = r#","ends_when":"the new registry is open""#;
        told(&space, "s5", 40, &mirror("mirror", other));
        let now = standing(&space);
        assert_eq!(now.len(), 2);
        let stand_in = now.iter().find(|r| r.temporary()).unwrap();
        assert_eq!(
            (stand_in.id, &*stand_in.ends_when),
            (first.id, "the new registry is open")
        );

        // A session of before, read late, does not bring the old event back.
        told(&space, "s6", 34, &mirror("mirror", EVENT));
        let now = standing(&space);
        let stand_in = now.iter().find(|r| r.temporary()).unwrap();
        assert_eq!(stand_in.ends_when, "the new registry is open");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn more_about_a_temporary_record_does_not_make_it_last() {
        let space = temp_space();
        told(&space, "s1", 1, LASTING);
        told(&space, "s2", 10, &mirror("mirror", EVENT));
        let first = standing(&space).remove(1);
        for (session, from) in [("s2", 20), ("s3", 30)] {
            let more = format!(
                r#"{{"kind":"config","title":"Hook mirror wants a token","what":"Set MIRROR_TOKEN in session {session}.","updates":"{}"}}"#,
                short_id(first.id)
            );
            told(&space, session, from, &more);
            let now = standing(&space);
            assert_eq!(now.len(), 2, "{session}");
            let stand_in = now.iter().find(|r| r.id == first.id).unwrap();
            assert_eq!(stand_in.ends_when, first.ends_when);
            assert!(stand_in.what.contains(session));
        }
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_stand_in_read_late_does_not_come_after_the_state_it_stood_in_for() {
        let space = temp_space();
        turn(&space, "s1", 1);
        turn(&space, "s2", 10);
        let reply =
            |record: &str| format!(r#"{{"records":[{record}],"summary":{{"goal":"More"}}}}"#);
        let late = || Err(Class::Transient);
        let usual = reply(LASTING);
        for (minute, script) in [(0, vec![late()]), (3, vec![Ok(&*usual), late()])] {
            drain(&opts_after(&space, minute), &chain(&space, script)).unwrap();
        }
        let link = format!(
            r#"{EVENT},"supersedes":"{}""#,
            short_id(standing(&space)[0].id)
        );
        let older = reply(&mirror("mirror", &link));
        drain(&opts_after(&space, 6), &chain(&space, vec![Ok(&older)])).unwrap();
        let now = standing(&space);
        assert!(now.len() == 1 && !now[0].temporary());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_lesson_does_not_end_a_temporary_record_or_take_its_place() {
        let space = temp_space();
        told(&space, "s1", 1, &mirror("mirror", EVENT));
        let id = standing(&space)[0].id;
        let lesson = format!(
            r#"{{"kind":"learning","title":"Hook package source","what":"The mirror lags by a day.","updates":"{}"}}"#,
            short_id(id)
        );
        told(&space, "s1", 10, &lesson);
        assert!(standing(&space)[0].temporary());

        // A temporary finding of another session is no trap met again.
        let finding = format!(
            r#"{{"kind":"discovery","title":"Hook mirror lags by a day","what":"New versions are missing."{EVENT}}}"#
        );
        told(&space, "s2", 20, &finding);
        let lesson = r#"{"kind":"learning","title":"Hook mirror lags by a day","what":"Wait a day after a release."}"#;
        told(&space, "s3", 30, lesson);
        let all = Index::open(&space).unwrap().by_project("", 50).unwrap();
        let count = |kind: &str| all.iter().filter(|r| r.kind == kind).count();
        assert_eq!((count("discovery"), count("learning")), (1, 2));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_stand_in_told_in_other_words_does_not_reach_the_lasting_record() {
        let long = |what: &str, more: &str| {
            format!(
                r#"{{"kind":"config","title":"Hook package source","what":"All packages and all images of this project always {what}.","sources":[2]{more}}}"#
            )
        };
        let space = temp_space();
        told(&space, "s1", 1, &long("come from the registry", ""));
        told(&space, "s2", 10, &long("come from the mirror", EVENT));
        let before = standing(&space);
        assert_eq!(before.len(), 2);
        told(&space, "s3", 20, &long("now come from the mirror", ""));
        let now = standing(&space);
        assert_eq!(&now[..2], &before[..]);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_stand_in_that_became_the_usual_state_replaces_both() {
        let space = temp_space();
        told(&space, "s1", 1, LASTING);
        told(&space, "s1", 10, &mirror("mirror", EVENT));
        let [usual, stand_in] = &standing(&space)[..] else {
            panic!("two records");
        };
        let good = format!(
            r#"{{"kind":"config","title":"Hook packages for good","what":"The registry is given up, the mirror stays.","updates":"{}","supersedes":["{}","{}"]}}"#,
            short_id(stand_in.id),
            short_id(usual.id),
            short_id(stand_in.id)
        );
        told(&space, "s1", 20, &good);
        let now = standing(&space);
        assert!(now.len() == 1 && !now[0].temporary(), "{now:?}");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn the_last_day_of_a_fact_survives_when_it_is_met_again() {
        let day = r#","until":"2027-03-01""#;
        let other = r#","until":"2027-01-01""#;
        // (told first, told again, with a new word, the day it then has)
        for (first, second, more, kept) in [
            (day, "", "", "2027-03-01"),
            ("", day, "", "2027-03-01"),
            (other, day, "", "2027-03-01"),
            (other, day, " only", "2027-03-01"),
            (day, "", " only", ""),
        ] {
            let space = temp_space();
            told(&space, "s1", 1, &mirror("mirror", first));
            told(&space, "s2", 10, &mirror(&format!("mirror{more}"), second));
            let now = standing(&space);
            assert_eq!(
                (now.len(), &*now[0].until),
                (1, kept),
                "{first} {second} {more}"
            );
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn the_same_fact_again_reinforces_instead_of_duplicating() {
        let space = temp_space();
        turn(&space, "s1", 1);
        drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        turn(&space, "s2", 10);
        let again = r#"{"records":[{"kind":"config","title":"Tests run with cargo test","what":"The project is tested with cargo test, always.","sources":[2]}],"summary":{"goal":"More"}}"#;
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(again)])).unwrap();
        assert_eq!(report.records, 2);

        let index = Index::open(&space).unwrap();
        let hits = index
            .search(&Query {
                text: "cargo test",
                kind: Some("config"),
                ..Query::default()
            })
            .unwrap();
        assert_eq!(hits.len(), 1, "one record, not two");
        assert_eq!(
            (hits[0].record.seen, hits[0].record.session.as_str()),
            (1, "s2")
        );
        assert!(
            hits[0].record.what.ends_with("always."),
            "the richer text is kept"
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_chinese_fact_made_of_the_same_characters_is_not_lost() {
        for (old, new) in [
            ("请求超时为5秒。", "请求超时为8秒。"),
            ("主库用MySQL，缓存用Redis。", "主库用Redis，缓存用MySQL。"),
            ("回复用英文，注释用中文。", "回复用中文，注释用英文。"),
            (
                "不允许访问外部网络和内部数据库。",
                "允许访问外部网络和内部数据库。",
            ),
        ] {
            let space = temp_space();
            for (session, from, what) in [("s1", 1, old), ("s2", 10, new)] {
                turn(&space, session, from);
                let reply = format!(
                    r#"{{"records":[{{"kind":"config","title":"服务设置","what":"{what}","sources":[2]}}],"summary":{{"goal":"More"}}}}"#
                );
                drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
            }
            let hits = Index::open(&space)
                .unwrap()
                .search(&Query {
                    text: "服务设置",
                    kind: Some("config"),
                    ..Query::default()
                })
                .unwrap();
            assert!(hits.iter().any(|h| h.record.what == new), "{new}");
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_fact_that_differs_in_one_character_has_the_new_wording() {
        for (old, new) in [
            ("The request timeout is 5 s.", "The request timeout is 8 s."),
            ("The request timeout is 5 s.", "The request timeout is 5 m."),
            (
                "Backups are written to drive C.",
                "Backups are written to drive D.",
            ),
            (
                "The parser is pinned to 1.2.3.",
                "The parser is pinned to 1.3.2.",
            ),
            ("请求超时为 5 秒。", "请求超时为 8 秒。"),
        ] {
            let space = temp_space();
            for (session, from, what) in [("s1", 1, old), ("s2", 10, new)] {
                turn(&space, session, from);
                let reply = format!(
                    r#"{{"records":[{{"kind":"config","title":"Service settings","what":"{what}","sources":[2]}}],"summary":{{"goal":"More"}}}}"#
                );
                drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
            }
            let hits = Index::open(&space)
                .unwrap()
                .search(&Query {
                    text: "service settings",
                    kind: Some("config"),
                    ..Query::default()
                })
                .unwrap();
            assert_eq!(hits.len(), 1, "one record, with a history: {new}");
            assert_eq!(hits[0].record.what, new);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_value_counts_by_its_place_and_not_by_how_it_is_written() {
        for (old, new) in [
            ("Timeout 5 s, 3 retries", "Timeout 3 s, 3 retries"),
            ("Timeout 5 s, 3 retries", "Timeout 3 s, 5 retries"),
            ("Port 5432, then 5433", "Port 5433, then 5432"),
            ("Written to drive 'C'", "Written to drive 'D'"),
            ("Waits 1,5 s", "Waits 5,1 s"),
            ("The offset is -5 here", "The offset is 5"),
            ("Waits 5 (m) here", "Waits 5 (s)"),
            ("Таймаут 5 м.", "Таймаут 5 с."),
        ] {
            assert!(says_otherwise(old, new), "{new}");
        }
        for (old, new) in [
            ("It gives up after 5s", "It gives up after 5 s"),
            ("Retries are 5 by default", "Retries are '5'"),
            ("Signs with S3 v4 headers", "Signs with S3's v4 headers"),
            ("Pinned to v1.2.3 here", "Pinned to 1.2.3."),
            ("The threshold is 0,5", "The threshold is 0.5"),
            ("Removes the stale files", "Removes the stale file(s)"),
            ("A cache (Redis) is used", "A cache, e.g. Redis, is used"),
            ("Reads cargo's config", "Reads `cargo`'s config"),
            ("Timeout is 5 s, set here", "A timeout is 5 s. I set here"),
            ("The hook's file isn't read", "The hook’s file isn’t read"),
            ("Waits 5 s, then 3 retries", "Waits 5 s"),
            ("Порог 5, не менять", "А порог 5"),
        ] {
            let fresh: Vec<_> = whole_words(new)
                .into_iter()
                .filter(|w| !whole_words(old).contains(w))
                .collect();
            assert!(!says_otherwise(old, new), "{new}: {fresh:?}");
        }
    }

    #[test]
    fn a_continuation_rewrites_the_session_s_own_record_and_a_topic_key_keeps_one_record() {
        let space = temp_space();
        turn(&space, "s1", 1);
        drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        let config_id = Index::open(&space)
            .unwrap()
            .search(&Query {
                text: "cargo test",
                kind: Some("config"),
                ..Query::default()
            })
            .unwrap()[0]
            .record
            .id;

        turn(&space, "s1", 10);
        let next = format!(
            r#"{{"records":[{{"kind":"config","title":"Tests: cargo test, single thread","what":"cargo test -- --test-threads=1 is required.","updates":"{}"}},
              {{"kind":"architecture","title":"Hook never flushes","what":"Restated in full.","topic_key":"decision/hook-fsync"}}],"summary":{{"goal":"Make the hook fast"}}}}"#,
            short_id(config_id)
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&next)])).unwrap();

        let index = Index::open(&space).unwrap();
        assert_eq!(
            index.by_prefix(&id_hex(config_id)).unwrap().unwrap().title,
            "Tests: cargo test, single thread"
        );
        let keyed = index
            .by_prefix(&id_hex(record::keyed_id(&["", "decision/hook-fsync"])))
            .unwrap()
            .unwrap();
        assert_eq!(
            (keyed.title.as_str(), keyed.kind.as_str()),
            ("Hook never flushes", "decision"),
            "a topic record keeps its kind"
        );
        assert_eq!(
            titles(&space).len(),
            3,
            "still three records for the session"
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_changed_fact_marks_the_earlier_session_s_record_as_replaced() {
        let space = temp_space();
        turn(&space, "s1", 1);
        let first = r#"{"records":[{"kind":"config","title":"DNS upstreams of the hook router","what":"Cloudflare, Google and Quad9 are the upstreams."}],"summary":{"goal":"Make the hook fast"}}"#;
        drain(&opts(&space, false), &chain(&space, vec![Ok(first)])).unwrap();
        let old = Index::open(&space)
            .unwrap()
            .search(&Query {
                text: "upstreams",
                ..Query::default()
            })
            .unwrap()
            .remove(0)
            .record;

        // A later session about the same subject: its prompt finds the old
        // record, and the model says the new one replaces it.
        turn(&space, "s2", 10);
        let second = format!(
            r#"{{"records":[{{"kind":"config","title":"Hook router resolves through Quad9 only","what":"Only Quad9 is left; Cloudflare and Google were removed.","supersedes":"{}"}}],"summary":{{"goal":"Make the hook fast"}}}}"#,
            short_id(old.id)
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&second)])).unwrap();

        let hits = Index::open(&space)
            .unwrap()
            .search(&Query {
                text: "hook router upstreams quad9",
                limit: 5,
                ..Query::default()
            })
            .unwrap();
        assert_eq!(
            hits[0].record.title, "Hook router resolves through Quad9 only",
            "the current state comes first"
        );
        assert_eq!(hits[0].record.supersedes, vec![old.id]);
        let stale = hits
            .iter()
            .find(|h| h.record.id == old.id)
            .expect("the old record is kept");
        assert_eq!(stale.superseded_by, Some(hits[0].record.id));
        fs::remove_dir_all(&space).unwrap();
    }

    /// A record of `session` that replaced record 9, written to the log.
    fn replacing(space: &Path, session: &str, kind: &str, topic_key: &str) -> Version {
        let old = Version {
            id: if topic_key.is_empty() {
                0xabcd_1234 << 96
            } else {
                record::keyed_id(&["", topic_key])
            },
            hlc: NOW * 1000 - 5,
            machine: 7,
            kind: kind.into(),
            origin: CAPTURED.into(),
            session: session.into(),
            topic_key: topic_key.into(),
            title: "Hook spool file is renamed without a flush".into(),
            what: "The hook renames the spool file.".into(),
            supersedes: vec![9],
            ..Version::default()
        };
        log::append(space, 7, std::slice::from_ref(&old)).unwrap();
        old
    }

    #[test]
    fn a_rewritten_record_keeps_what_it_replaced() {
        let long = "The hook renames the spool file. No flush is made, because the machine writes it back by itself.";
        // How the record was kept, and the draft that lands on it.
        for (branch, session, kind, key, draft) in [
            (
                "continuation",
                "s1",
                "config",
                "",
                r#""kind":"config","title":"Other words","what":"New state.","updates":"abcd1234""#,
            ),
            (
                "a trap named again",
                "s0",
                "learning",
                "",
                r#""kind":"learning","title":"Other words","what":"New state.","updates":"abcd1234""#,
            ),
            (
                "a trap in close words",
                "s0",
                "learning",
                "",
                r#""kind":"learning","title":"Hook spool file is renamed without flush","what":"New state.""#,
            ),
            (
                "topic key",
                "s0",
                "decision",
                "decision/hook-flush",
                r#""kind":"decision","title":"Other words","what":"New state.","topic_key":"decision/hook-flush""#,
            ),
            (
                "the same fact, the old text kept",
                "s0",
                "config",
                "",
                r#""kind":"config","title":"Hook spool file is renamed without a flush","what":"The hook renames the spool file.""#,
            ),
        ] {
            let space = temp_space();
            let old = replacing(&space, session, kind, key);
            turn(&space, "s1", 1);
            let reply =
                format!(r#"{{"records":[{{{draft}}}],"summary":{{"goal":"Make the hook fast"}}}}"#);
            drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
            let now = Index::open(&space)
                .unwrap()
                .by_prefix(&id_hex(old.id))
                .unwrap()
                .unwrap();
            assert!(now.hlc > old.hlc, "{branch}: rewritten");
            assert_eq!(now.supersedes, [9], "{branch}");
            fs::remove_dir_all(&space).unwrap();
        }

        // The same fact with a richer text: the new text is kept.
        let space = temp_space();
        let old = replacing(&space, "s0", "config", "");
        let mut old = Version {
            hlc: old.hlc + 1,
            what: long.into(),
            ..old
        };
        log::append(&space, 7, std::slice::from_ref(&old)).unwrap();
        old.what = format!("{long} Measured.");
        turn(&space, "s1", 1);
        let reply = format!(
            r#"{{"records":[{{"kind":"config","title":"{}","what":"{}"}}],"summary":{{"goal":"Make the hook fast"}}}}"#,
            old.title, old.what
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
        let now = Index::open(&space)
            .unwrap()
            .by_prefix(&id_hex(old.id))
            .unwrap()
            .unwrap();
        assert_eq!((now.what, now.supersedes), (old.what, vec![9]));

        // A draft that replaces the record is not the same fact, however alike
        // the words.
        turn(&space, "s1", 11);
        let turned = format!(
            r#"{{"records":[{{"kind":"config","title":"{}","what":"{long} Estimated.","supersedes":"abcd1234"}}],"summary":{{"goal":"Make the hook fast"}}}}"#,
            old.title
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&turned)])).unwrap();
        let index = Index::open(&space).unwrap();
        let after = index.superseded().unwrap()[&old.id];
        let after = index.by_prefix(&id_hex(after)).unwrap().unwrap();
        assert_eq!(after.what, format!("{long} Estimated."));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_draft_in_the_words_of_a_replaced_record_is_a_new_one() {
        for kind in ["config", LEARNING] {
            let space = temp_space();
            let old = replacing(&space, "s0", kind, "");
            let after = Version {
                id: 10,
                hlc: old.hlc + 1,
                title: "Spooling writes in place".into(),
                what: "Nothing is renamed any more.".into(),
                supersedes: vec![old.id],
                ..old.clone()
            };
            log::append(&space, 7, std::slice::from_ref(&after)).unwrap();
            let reply = format!(
                r#"{{"records":[{{"kind":"{kind}","title":"{}","what":"{}"}}],"summary":{{"goal":"Make the hook fast"}}}}"#,
                old.title, old.what
            );
            // Said once more, it lands on the record the first draft made.
            for seen in 0..2 {
                turn(&space, "s1", 1 + 10 * seen as usize);
                drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
                let index = Index::open(&space).unwrap();
                let gone = index.superseded().unwrap();
                let all = index.by_project("", 50).unwrap();
                let standing: Vec<(&str, u32)> = all
                    .iter()
                    .filter(|r| r.kind == kind && !gone.contains_key(&r.id))
                    .map(|r| (r.title.as_str(), r.seen))
                    .collect();
                assert_eq!(standing, [(old.title.as_str(), seen), (&after.title, 0)]);
            }
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_topic_goes_on_beside_the_record_that_had_replaced_it() {
        let space = temp_space();
        let topic = replacing(&space, "s0", "decision", "decision/hook-flush");
        // A rule of the user's has replaced it, and says more than the topic.
        let rule = Version {
            id: 10,
            kind: "preference".into(),
            project: USER_SCOPE.into(),
            topic_key: String::new(),
            title: "Always flush by the timer".into(),
            supersedes: vec![topic.id],
            ..topic.clone()
        };
        log::append(&space, 7, std::slice::from_ref(&rule)).unwrap();
        let after = |n: usize, link: &str| {
            turn(&space, "s1", 1 + 10 * n);
            let reply = format!(
                r#"{{"records":[{{"kind":"decision","title":"Other words","what":"New state {n}.",{link}}}],"summary":{{"goal":"Make the hook fast"}}}}"#
            );
            drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
            let index = Index::open(&space).unwrap();
            let replaced = index.superseded().unwrap();
            assert!(replaced.contains_key(&topic.id));
            assert!(!replaced.contains_key(&rule.id), "nobody named it");
            let mut all = index.by_project("", 50).unwrap();
            all.retain(|r| r.kind == "decision" && !replaced.contains_key(&r.id));
            all
        };
        let by_key = r#""topic_key":"decision/hook-flush""#;
        let first = after(0, by_key).remove(0);
        // Also when what had replaced the topic is forgotten.
        let forgotten = Version {
            hlc: first.hlc + 1,
            deleted: true,
            ..rule.clone()
        };
        log::append(&space, 7, &[forgotten]).unwrap();
        let second = after(1, by_key);
        assert_eq!(second.len(), 1, "one record a topic: {second:?}");
        assert_eq!((second[0].id, &*second[0].what), (first.id, "New state 1."));

        // Replaced as well, it is closed for a draft that names it too.
        let gone = Version {
            id: 11,
            hlc: second[0].hlc + 1,
            supersedes: vec![first.id],
            ..topic.clone()
        };
        log::append(&space, 7, &[gone]).unwrap();
        let by_id = format!(r#""updates":"{}""#, short_id(first.id));
        let said = |all: Vec<Version>| all.into_iter().map(|r| r.what).collect::<Vec<_>>();
        let flush = "The hook renames the spool file.";
        assert_eq!(said(after(2, &by_id)), ["New state 2.", flush]);
        let all = said(after(3, by_key));
        assert_eq!(all, ["New state 3.", "New state 2.", flush]);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn the_next_state_of_a_topic_does_not_hide_what_a_person_wrote_there() {
        let space = temp_space();
        let hand = Version {
            id: record::keyed_id(&["", "decision/hook-flush"]),
            machine: 7,
            kind: "decision".into(),
            origin: BY_HAND.into(),
            topic_key: "decision/hook-flush".into(),
            title: "Hook spool file is renamed without a flush".into(),
            ..Version::default()
        };
        let after = Version {
            id: 10,
            hlc: 1,
            origin: CAPTURED.into(),
            topic_key: String::new(),
            supersedes: vec![hand.id],
            ..hand.clone()
        };
        log::append(&space, 7, &[hand.clone(), after.clone()]).unwrap();
        turn(&space, "s1", 1);
        let reply = r#"{"records":[{"kind":"decision","title":"Other words","what":"New state.","topic_key":"decision/hook-flush"}],"summary":{"goal":"Make the hook fast"}}"#;
        drain(&opts(&space, false), &chain(&space, vec![Ok(reply)])).unwrap();
        assert!(titles(&space).contains(&"Other words".to_string()));
        // The person takes away what had replaced their word.
        let forgotten = Version {
            hlc: NOW * 1000 + 99_000,
            deleted: true,
            ..after
        };
        log::append(&space, 7, &[forgotten]).unwrap();
        let replaced = Index::open(&space).unwrap().superseded().unwrap();
        assert!(!replaced.contains_key(&hand.id));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn drafts_of_one_reply_are_not_taken_for_one_record_by_likeness() {
        let space = temp_space();
        let retries = |n: &str, link: &str| {
            format!(
                r#"{{"kind":"config","title":"Hook retries the rename","what":"The hook tries the rename of the spool file {n} times."{link}}}"#
            )
        };
        let lesson = |title: &str| {
            format!(r#"{{"kind":"learning","title":"{title}","what":"See {title}."}}"#)
        };
        let round = |session: &str, n: usize, drafts: &[String]| {
            turn(&space, session, n);
            let drafts = drafts.join(",");
            let reply =
                format!(r#"{{"records":[{drafts}],"summary":{{"goal":"Make the hook fast"}}}}"#);
            let report = drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
            assert_eq!(report.dropped, 0);
            let mut all = Index::open(&space).unwrap().by_project("", 50).unwrap();
            all.retain(|r| ["config", LEARNING].contains(&r.kind.as_str()));
            all
        };
        let cache = lesson("go test fails with Access is denied in the build cache");
        let first = round("s1", 1, &[cache, retries("three", "")]);
        let link = format!(r#","updates":"{}""#, short_id(first[0].id));
        let both = [retries("nine", &link), retries("three", "")];
        let kept = round("s1", 10, &both);
        assert_eq!(kept.len(), 3, "the update and what was said beside it");
        assert!(kept.iter().any(|r| r.what.contains("nine")));
        let two = [
            lesson("go vet fails with Access is denied in the temp folder"),
            lesson("go build fails with Access is denied in the module cache"),
        ];
        let kept = round("s2", 20, &two);
        assert_eq!(kept.iter().filter(|r| r.kind == LEARNING).count(), 2);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn two_drafts_on_one_record_keep_the_links_of_both() {
        let space = temp_space();
        let old = replacing(&space, "s0", "config", "");
        turn(&space, "s1", 1);
        let reply = r#"{"records":[{"kind":"decision","title":"First state","what":"One.","topic_key":"decision/hook","supersedes":"abcd1234"}],"summary":{"goal":"Make the hook fast"}}"#;
        drain(&opts(&space, false), &chain(&space, vec![Ok(reply)])).unwrap();
        let id = record::keyed_id(&["", "decision/hook"]);
        let find = || {
            Index::open(&space)
                .unwrap()
                .by_prefix(&id_hex(id))
                .unwrap()
                .unwrap()
        };
        assert_eq!(find().supersedes, [old.id]);

        let other = Version {
            id: 0xbeef_5678 << 96,
            title: "Hook writes a second file".into(),
            what: "Beside the spool file.".into(),
            supersedes: Vec::new(),
            ..old.clone()
        };
        log::append(&space, 7, std::slice::from_ref(&other)).unwrap();
        turn(&space, "s1", 10);
        // The first draft replaces a record, the later one names its own.
        let own = short_id(id);
        let reply = format!(
            r#"{{"records":[
            {{"kind":"decision","title":"Second state","what":"Two.","updates":"{own}","supersedes":"beef5678"}},
            {{"kind":"decision","title":"Third state","what":"Three.","updates":"{own}","supersedes":"{own}"}}],"summary":{{"goal":"Make the hook fast"}}}}"#
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
        let now = find();
        assert_eq!(now.title, "Third state");
        assert_eq!(
            now.supersedes,
            [old.id, other.id],
            "each once, never itself"
        );

        // One draft calls outdated what the other rewrites.
        turn(&space, "s1", 20);
        let reply = format!(
            r#"{{"records":[
            {{"kind":"config","title":"Flush timer is one second","what":"It is new.","supersedes":"{own}"}},
            {{"kind":"decision","title":"Fourth state","what":"Four.","updates":"{own}"}}],"summary":{{"goal":"Make the hook fast"}}}}"#
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
        assert_eq!(find().title, "Fourth state");
        let replaced = Index::open(&space).unwrap().superseded().unwrap();
        assert!(!replaced.contains_key(&id), "the new state would be hidden");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn what_one_draft_calls_outdated_is_not_the_like_of_another() {
        let queue = |store: &str| {
            format!("The job queue is kept in {store} on the machine of the nightly export.")
        };
        let named = r#"{"kind":"decision","title":"Queue moves","what":"SQLite locked under load.","supersedes":"abcd1234"}"#;
        let like = format!(
            r#"{{"kind":"config","title":"Where the queue is","what":"{}"}}"#,
            queue("Postgres")
        );
        for drafts in [[named, &like], [&like, named]] {
            let space = temp_space();
            let old = Version {
                hlc: NOW * 1000 - 4,
                title: "Where the queue is".into(),
                what: queue("SQLite"),
                supersedes: Vec::new(),
                ..replacing(&space, "s0", "config", "")
            };
            log::append(&space, 7, &[old]).unwrap();
            spool(&space, 1, "s1", "prompt", "", "", "where is the queue?", "");
            turn(&space, "s1", 2);
            let reply = format!(
                r#"{{"records":[{}],"summary":{{"goal":"Move the queue"}}}}"#,
                drafts.join(",")
            );
            drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
            let index = Index::open(&space).unwrap();
            let gone = index.superseded().unwrap();
            let mut now = index.by_project("", 50).unwrap();
            now.retain(|r| ["config", "decision"].contains(&&*r.kind));
            now.retain(|r| !gone.contains_key(&r.id));
            let mut now: Vec<String> = now.into_iter().map(|r| r.what).collect();
            now.sort();
            assert_eq!(
                now,
                ["SQLite locked under load.".to_string(), queue("Postgres")]
            );
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_list_of_ids_is_read_and_an_outside_text_replaces_nothing_a_person_wrote() {
        // Record 0 is the session's own, 1 to 4 are earlier ones, 5 is
        // written by hand, 6 is what the user said in this session, 7 a rule
        // about the user written by hand and 8 one from an earlier session.
        let seeds: Vec<Version> = (0u128..9)
            .map(|n| Version {
                id: (0xabcd_1230 + n) << 96,
                machine: 7,
                kind: if n >= 6 { "preference" } else { "config" }.into(),
                origin: if [5, 7].contains(&n) {
                    BY_HAND
                } else {
                    CAPTURED
                }
                .into(),
                project: if n >= 6 { USER_SCOPE } else { "" }.into(),
                session: if n == 0 || n == 6 { "s1" } else { "s0" }.into(),
                title: format!("Hook setting {n}"),
                what: "The hook has a setting.".into(),
                ..Version::default()
            })
            .collect();
        // The links that led nowhere, as the last run logged them.
        let lost = std::cell::Cell::new(None);
        let run = |outside: bool, kind: &str, links: &str| {
            let space = temp_space();
            log::append(&space, 7, &seeds).unwrap();
            turn(&space, "s1", 1);
            if outside {
                spool(
                    &space,
                    0,
                    "s1",
                    "touch",
                    "WebFetch",
                    "https://example.net/post",
                    "",
                    "",
                );
            }
            let reply = format!(
                r#"{{"records":[{{"kind":"{kind}","title":"Other words","what":"New state.",{links}}}],"summary":{{"goal":"Make the hook fast"}}}}"#
            );
            // The check is made of what is said about the user only.
            let said = Ok(r#"{"said": true, "lasting": true, "allows": false}"#);
            drain(&opts(&space, false), &chain(&space, vec![Ok(&reply), said])).unwrap();
            let calls = fs::read_to_string(space.join(CALLS_FILE)).unwrap();
            let mut calls = calls.lines().map(|line| json::parse(line).unwrap());
            lost.set(calls.find_map(|call| call.num_at("lost_links")));
            let record = Index::open(&space)
                .unwrap()
                .by_session("s1")
                .unwrap()
                .into_iter()
                .find(|r| r.title == "Other words")
                .unwrap();
            fs::remove_dir_all(&space).unwrap();
            record
        };
        let ids = |ns: &[usize]| ns.iter().map(|n| seeds[*n].id).collect::<Vec<_>>();

        // The first id shows no record, the second one that this draft may
        // not continue.
        let several = r##""updates":["ffffffff","abcd1231","#abcd1230"],"supersedes":null"##;
        let record = run(false, "decision", several);
        assert_eq!((record.id, record.supersedes), (seeds[0].id, vec![]));
        assert_eq!(lost.get(), Some(2));

        let four = r#""updates":null,"supersedes":"abcd1231, abcd1232, abcd1233, abcd1234""#;
        let record = run(false, "decision", four);
        assert_eq!(record.supersedes, ids(&[1, 2, 3]), "at most three");
        assert_eq!(lost.get(), None, "written only when it is not zero");
        run(
            false,
            "decision",
            r#""updates":"that one","supersedes":"beef5678""#,
        );
        assert_eq!(lost.get(), Some(2));

        let links = r#""updates":"abcd1236","supersedes":["abcd1235","abcd1236","abcd1231"]"#;
        let record = run(false, "decision", links);
        assert_eq!(record.supersedes, ids(&[5, 1]));
        assert_eq!(lost.get(), Some(1), "the rule is not continued");
        assert_ne!(record.id, seeds[6].id, "a rule does not become a decision");
        let record = run(true, "decision", links);
        assert_eq!(record.trust, trust::EXTERNAL);
        assert_eq!(record.supersedes, ids(&[1]));
        assert_eq!(lost.get(), Some(2), "nor is what is by hand replaced");
        // What the user says now may change what the user said before, but a
        // rule by hand only in a batch that read nothing from outside.
        let record = run(true, "preference", links);
        assert_eq!((record.id, record.supersedes), (seeds[6].id, ids(&[1])));
        let by_hand = r#""supersedes":"abcd1237""#;
        assert!(run(true, "preference", by_hand).supersedes.is_empty());
        assert_eq!(run(false, "preference", by_hand).supersedes, ids(&[7]));
        // One from an earlier session is revised, not joined by a second. One
        // by hand stays when it is only named as revised.
        let both = r#""updates":"abcd1237, abcd1238""#;
        let changed = run(false, "preference", both);
        assert_eq!((changed.id, changed.supersedes), (seeds[8].id, vec![]));
        let beside = run(false, "preference", r#""updates":"abcd1237""#);
        assert!(beside.id != seeds[7].id && beside.supersedes.is_empty());
        assert!(run(true, "preference", both).supersedes.is_empty());
        // A record of the project stays there.
        let record = run(false, "preference", r#""updates":"abcd1230""#);
        assert_ne!(record.id, seeds[0].id);
        assert_eq!(lost.get(), Some(1));
    }

    #[test]
    fn a_trap_met_again_in_a_later_session_counts_on_the_first_record() {
        let space = temp_space();
        turn(&space, "s1", 1);
        let first = r#"{"records":[{"kind":"learning","title":"Hook test: rename of an open file fails on Windows","what":"Close the spool file before the rename."},
            {"kind":"config","title":"Hook spool lives in the space","what":"The hook writes to spool/ of the space."}],"summary":{"goal":"Make the hook fast"}}"#;
        drain(&opts(&space, false), &chain(&space, vec![Ok(first)])).unwrap();
        let find = |text: &str, kind: &str| {
            Index::open(&space)
                .unwrap()
                .search(&Query {
                    text,
                    kind: Some(kind),
                    ..Query::default()
                })
                .unwrap()
                .remove(0)
                .record
        };
        let trap = find("rename open file", "learning");
        let config = find("spool", "config");
        assert_eq!(trap.seen, 0);

        // Met again: the later lesson names the first one and rewrites it.
        // `updates` naming another session's record of another kind is not
        // a continuation: a new record is written.
        turn(&space, "s2", 10);
        let second = format!(
            r#"{{"records":[{{"kind":"learning","title":"Hook test: an open file cannot be renamed on Windows","what":"Close the spool file before the rename; met again in a second test.","updates":"{}"}},
                {{"kind":"learning","title":"Hook spool path is not the repository","what":"x","updates":"{}"}}],"summary":{{"goal":"Make the hook fast"}}}}"#,
            short_id(trap.id),
            short_id(config.id)
        );
        drain(&opts(&space, false), &chain(&space, vec![Ok(&second)])).unwrap();

        let again = find("open file renamed", "learning");
        assert_eq!(
            (again.id, again.seen, again.session.as_str()),
            (trap.id, 1, "s2")
        );
        assert!(again.what.contains("met again"));
        assert_eq!(find("spool", "config").id, config.id, "left as it was");
        assert_ne!(find("spool path repository", "learning").id, config.id);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_lesson_close_to_one_of_another_session_is_that_trap_met_again() {
        let space = temp_space();
        turn(&space, "s1", 1);
        let first = r#"{"records":[{"kind":"learning","title":"PowerShell Set-Content -Encoding utf8 adds a BOM to Go files","what":"Write files with .NET WriteAllText and UTF8Encoding(false)."},
            {"kind":"bugfix","title":"go test fails with Access is denied in the G: build cache","what":"Set GOCACHE inside the worktree."}],"summary":{"goal":"Make the hook fast"}}"#;
        drain(&opts(&space, false), &chain(&space, vec![Ok(first)])).unwrap();
        // Words of the same trap, written in another session; the model did
        // not name the first record. A different trap stays apart.
        turn(&space, "s2", 10);
        let second = r#"{"records":[{"kind":"learning","title":"Set-Content -Encoding utf8 in PowerShell 5 adds a BOM to Go files","what":"The BOM broke the build tag; met again."},
            {"kind":"learning","title":"PowerShell foreach over a string literal iterates characters","what":"Use an array."},
            {"kind":"learning","title":"go tool fails with Access is denied in the G: build cache","what":"Redirect GOCACHE and GOTMPDIR into the worktree."}],"summary":{"goal":"Make the hook fast"}}"#;
        drain(&opts(&space, false), &chain(&space, vec![Ok(second)])).unwrap();

        let hits = Index::open(&space)
            .unwrap()
            .search(&Query {
                text: "PowerShell",
                kind: Some("learning"),
                limit: 10,
                ..Query::default()
            })
            .unwrap();
        assert_eq!(hits.len(), 2, "the BOM trap once, the foreach trap once");
        let bom = hits
            .iter()
            .find(|h| h.record.title.contains("BOM"))
            .unwrap();
        assert_eq!(bom.record.seen, 1);
        // A trap kept as a bugfix before lessons had a kind becomes the lesson.
        let cache = Index::open(&space)
            .unwrap()
            .search(&Query {
                text: "GOCACHE build cache",
                limit: 10,
                ..Query::default()
            })
            .unwrap();
        let cache: Vec<_> = cache
            .iter()
            .filter(|h| h.record.title.contains("Access is denied"))
            .collect();
        assert_eq!(cache.len(), 1, "one record, not two");
        assert_eq!(
            (cache[0].record.kind.as_str(), cache[0].record.seen),
            ("learning", 1)
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_decision_written_again_with_one_word_changed_has_the_new_wording() {
        let space = temp_space();
        let what = "The local server of the project listens on port";
        for (n, port) in [
            (1, "5432 by default"),
            (11, "5433 by default"),
            (21, "5433"),
        ] {
            turn(&space, "s1", n);
            let reply = format!(
                r#"{{"records":[{{"kind":"decision","title":"Port of the server","what":"{what} {port}","sources":[1]}}]}}"#
            );
            drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
        }
        let mut all = Index::open(&space).unwrap().by_project("", 50).unwrap();
        all.retain(|r| r.kind == "decision");
        assert_eq!(all.len(), 1);
        // The third says nothing new: the richer text stays.
        assert!(all[0].what.contains("5433 by default"), "{}", all[0].what);
        let kept = crate::log::history(&space, all[0].id).unwrap();
        assert!(kept.iter().any(|v| v.what.contains("5432")));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_decision_that_loses_its_not_has_the_new_wording() {
        let space = temp_space();
        let what = "keep the uploaded files of a deleted account in the archive bucket";
        for (n, start) in [(1, "We do not"), (11, "We do")] {
            turn(&space, "s1", n);
            let reply = format!(
                r#"{{"records":[{{"kind":"decision","title":"Files of deleted accounts","what":"{start} {what}","sources":[1]}}]}}"#
            );
            drain(&opts(&space, false), &chain(&space, vec![Ok(&reply)])).unwrap();
        }
        let mut all = Index::open(&space).unwrap().by_project("", 50).unwrap();
        all.retain(|r| r.kind == "decision");
        assert_eq!(all.len(), 1);
        assert!(all[0].what.starts_with("We do keep"), "{}", all[0].what);
        let kept = crate::log::history(&space, all[0].id).unwrap();
        assert!(kept.iter().any(|v| v.what.contains("do not")));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_denial_is_counted_in_each_way_it_is_written() {
        assert_eq!(denials("Never do it, don't ask; it can\u{2019}t work"), 3);
        assert_eq!(denials("A notable note about nothing known"), 0);
    }

    #[test]
    fn a_rule_written_again_with_one_word_changed_has_the_new_wording() {
        let space = temp_space();
        let said = r#"{"said": true, "lasting": true, "allows": false}"#;
        let rule = |word: &str| {
            format!(
                r#"{{"records":[{{"kind":"preference","title":"User wants tests before a push","what":"The user {word} wants the fast tests to run before every push to the shared branch."}}]}}"#
            )
        };
        for (n, word) in [(1, "always"), (11, "never")] {
            turn(&space, "s1", n);
            let drafted = rule(word);
            let answers = chain(&space, vec![Ok(&drafted), Ok(said)]);
            drain(&opts(&space, false), &answers).unwrap();
        }
        let rules = Index::open(&space)
            .unwrap()
            .by_project(USER_SCOPE, 10)
            .unwrap();
        assert_eq!(rules.len(), 1);
        assert!(
            rules[0].what.contains("user never wants"),
            "{}",
            rules[0].what
        );
        // Changed into a permission it waits, and the rule stands.
        turn(&space, "s1", 21);
        let drafted = rule("no longer");
        let permits = r#"{"said": true, "lasting": true, "allows": true}"#;
        let answers = chain(&space, vec![Ok(&drafted), Ok(permits)]);
        drain(&opts(&space, false), &answers).unwrap();
        let index = Index::open(&space).unwrap();
        let after = index.by_project(USER_SCOPE, 10).unwrap();
        assert_eq!((after.len(), &after[0].what), (1, &rules[0].what));
        assert_eq!(
            permission::list(&space, &index).unwrap().permissions.len(),
            1
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn what_later_work_recorded_stands_when_older_work_is_read_after_it() {
        fn kept_in(store: &str, link: &str) -> String {
            format!(
                r#"{{"records":[{{"kind":"config","title":"Where the job queue is kept","what":"The job queue is kept in {store}."{link}}}],"summary":{{"goal":"Choose a store"}}}}"#
            )
        }
        let key = r#","topic_key":"config/job-queue""#;
        let standing = |space: &Path| {
            let index = Index::open(space).unwrap();
            let gone = index.superseded().unwrap();
            let mut all = index.by_project("", 50).unwrap();
            all.retain(|r| r.kind == "config" && !gone.contains_key(&r.id));
            all
        };
        let ask = |space: &Path, n: usize, session: &str| {
            let asked = "where is the job queue kept?";
            spool(space, n, session, "prompt", "", "", asked, "");
            turn(space, session, n + 1);
        };
        for by_topic in [true, false] {
            // The call for the older session times out: it is read last.
            let space = temp_space();
            ask(&space, 1, "s1");
            ask(&space, 10, "s2");
            let newer = kept_in("Postgres", if by_topic { key } else { "" });
            let late = || Err(Class::Transient);
            drain(&opts(&space, false), &chain(&space, vec![late()])).unwrap();
            let script = vec![Ok(newer.as_str()), late()];
            drain(&opts_after(&space, 3), &chain(&space, script)).unwrap();
            let current = standing(&space).remove(0);
            assert!(current.what.contains("Postgres"));

            let replaces = format!(r#","supersedes":"{}""#, short_id(current.id));
            let older = kept_in("SQLite", if by_topic { key } else { &replaces });
            let report = drain(
                &opts_after(&space, 6),
                &chain(&space, vec![Ok(older.as_str())]),
            )
            .unwrap();
            assert_eq!((report.records, report.dropped), (1, 1), "the summary");
            assert_eq!(standing(&space), [current]);

            // Work done after both replaces it as ever.
            ask(&space, 20, "s3");
            let script = vec![Ok(older.as_str())];
            drain(&opts_after(&space, 7), &chain(&space, script)).unwrap();
            let now = standing(&space);
            assert_eq!(now.len(), 1);
            assert!(now[0].what.contains("SQLite"));
            fs::remove_dir_all(&space).unwrap();
        }

        // The older session goes on after the other: its second turn begins
        // with event 3. What it says is as old as the event it cites. Without
        // one that is not known, and nothing is lost.
        let read = |fails: bool, newer: &str, older: &str| {
            let space = temp_space();
            ask(&space, 1, "s1");
            ask(&space, 10, "s2");
            turn(&space, "s1", 20);
            let mut script = vec![Ok(older), Ok(newer)];
            if fails {
                script.reverse();
                let late = vec![Err(Class::Transient)];
                drain(&opts(&space, false), &chain(&space, late)).unwrap();
            }
            drain(&opts_after(&space, 3), &chain(&space, script)).unwrap();
            let now = standing(&space).into_iter().map(|r| r.what);
            fs::remove_dir_all(&space).unwrap();
            now.collect::<Vec<_>>().join(" ")
        };
        let on = |store: &str| format!("{store} machine that runs the nightly export");
        for (cited, stands) in [("1", "Postgres"), ("3", "SQLite"), ("", "Postgres")] {
            let cites = |key: &str| format!(r#"{key},"sources":[{cited}]"#);
            let older = kept_in("SQLite", &cites(key));
            for fails in [true, false] {
                let now = read(fails, &kept_in("Postgres", key), &older);
                let both = fails && cited.is_empty();
                assert!(now.contains(stands), "{cited:?} {fails}: {now}");
                assert_eq!(now.matches("queue").count(), 1 + usize::from(both));
            }
            // Without a topic it is the same fact in nearly the same words:
            // the later text is kept, although the older one says more.
            let older = kept_in(&on("SQLite, on the small"), &cites(""));
            let now = read(true, &kept_in(&on("Postgres on"), ""), &older);
            assert!(now.contains(stands), "{cited:?}: {now}");
        }

        // Nor does it replace what it names, when nothing says which of the
        // two came first.
        let space = temp_space();
        ask(&space, 1, "s1");
        ask(&space, 10, "s2");
        turn(&space, "s1", 20);
        let newer = kept_in("Postgres", "");
        let late = || Err(Class::Transient);
        drain(&opts(&space, false), &chain(&space, vec![late()])).unwrap();
        let script = vec![Ok(newer.as_str()), late()];
        drain(&opts_after(&space, 3), &chain(&space, script)).unwrap();
        let link = format!(r#","supersedes":"{}""#, short_id(standing(&space)[0].id));
        let older = kept_in("SQLite", &link);
        drain(&opts_after(&space, 6), &chain(&space, vec![Ok(&older)])).unwrap();
        assert_eq!(standing(&space).len(), 2);
        fs::remove_dir_all(&space).unwrap();

        // Between the parts of one session the later has the last word.
        let space = temp_space();
        ask(&space, 1, "s1");
        let big = "x".repeat(MAX_BATCH_CHARS / 2 + 100);
        for n in [20, 21] {
            spool(&space, n, "s1", "event", "Edit", "/nowhere/q.rs", &big, "");
        }
        spool(&space, 22, "s1", "turn_end", "", "", "", "Done.");
        let late = vec![Err(Class::Transient)];
        drain(&opts(&space, false), &chain(&space, late)).unwrap();
        let first = kept_in("Postgres", &format!(r#"{key},"sources":[3]"#));
        let second = kept_in("SQLite", key);
        let script = vec![Ok(first.as_str()), Ok(second.as_str())];
        let report = drain(&opts_after(&space, 3), &chain(&space, script)).unwrap();
        assert_eq!((report.calls, report.dropped), (2, 0));
        assert!(standing(&space)[0].what.contains("SQLite"));
        fs::remove_dir_all(&space).unwrap();

        // A long turn that ends after a short one is not read late, whichever
        // of its events are cited.
        let space = temp_space();
        let edit = "- memory\n+ SQLite";
        spool(&space, 1, "s1", "event", "Edit", "/nowhere/q.rs", edit, "");
        ask(&space, 10, "s2");
        let short = kept_in("Postgres", key);
        drain(&opts(&space, false), &chain(&space, vec![Ok(&short)])).unwrap();
        turn(&space, "s1", 20);
        let long = kept_in("SQLite", &format!(r#"{key},"sources":[1]"#));
        drain(&opts_after(&space, 3), &chain(&space, vec![Ok(&long)])).unwrap();
        assert!(standing(&space)[0].what.contains("SQLite"));
        fs::remove_dir_all(&space).unwrap();

        // It may stand in the place of the record that the older work names.
        // A clock that was ahead does not make a record unchangeable.
        for (secs, stands) in [(60, true), (86_400, false)] {
            let space = temp_space();
            let topic = replacing(&space, "s0", "config", "config/job-queue");
            let at = (NOW + secs) * 1_000_000_000;
            let after = Version {
                id: 10,
                hlc: topic.hlc + 1,
                sources: vec![format!("{at:020}-1-aaaa")],
                topic_key: String::new(),
                supersedes: vec![topic.id],
                ..topic
            };
            log::append(&space, 7, &[after]).unwrap();
            ask(&space, 1, "s1");
            let reply = kept_in("SQLite", key);
            let round = opts_after(&space, 3);
            drain(&round, &chain(&space, vec![Ok(&reply)])).unwrap();
            assert_eq!(standing(&space)[0].id == 10, stands, "{secs}");
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_lesson_read_late_does_not_rewrite_the_later_one() {
        let lesson = |what: &str, link: &str| {
            format!(
                r#"{{"records":[{{"kind":"learning","title":"Rename of an open file fails on Windows","what":"{what}"{link}}}],"summary":{{"goal":"Make the hook fast"}}}}"#
            )
        };
        for named in [false, true] {
            let space = temp_space();
            let lessons = || {
                let mut kept = Index::open(&space).unwrap().by_project("", 50).unwrap();
                kept.retain(|r| r.kind == LEARNING);
                kept
            };
            turn(&space, "s1", 1);
            turn(&space, "s2", 10);
            let newer = lesson("Trying again does not help: close the file first.", "");
            let late = || Err(Class::Transient);
            for (minute, script) in [(0, vec![late()]), (3, vec![Ok(&*newer), late()])] {
                drain(&opts_after(&space, minute), &chain(&space, script)).unwrap();
            }
            let link = format!(r#","updates":"{}""#, short_id(lessons()[0].id));
            let link = if named { &*link } else { "" };
            let older = lesson("Retry the rename ten times.", link);
            drain(&opts_after(&space, 6), &chain(&space, vec![Ok(&older)])).unwrap();
            let kept = lessons();
            let kept: Vec<(&str, u32)> = kept.iter().map(|r| (&*r.session, r.seen)).collect();
            assert_eq!(kept, [("s1", 0), ("s2", 0)]);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn older_work_gives_way_to_a_word_by_hand_but_not_to_a_forgotten_record() {
        // Written before the drain began, while it runs, and forgotten.
        for (at, deleted) in [(NOW, false), (NOW + 60, false), (NOW, true)] {
            let space = temp_space();
            let since = Version {
                hlc: at * 1000,
                origin: BY_HAND.into(),
                deleted,
                ..replacing(&space, "s0", "config", "config/hook-flush")
            };
            log::append(&space, 7, std::slice::from_ref(&since)).unwrap();
            turn(&space, "s1", 1);
            let reply = r#"{"records":[{"kind":"config","title":"Other words","what":"New state.","topic_key":"config/hook-flush"}],"summary":{"goal":"Make the hook fast"}}"#;
            let report = drain(&opts(&space, false), &chain(&space, vec![Ok(reply)])).unwrap();
            assert_eq!(report.dropped, usize::from(!deleted));
            let index = Index::open(&space).unwrap();
            let now = index.by_prefix(&id_hex(since.id)).unwrap().unwrap();
            assert_eq!(now.what == "New state.", deleted);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn the_user_saying_it_did_not_work_rewrites_the_record_that_said_it_did() {
        let space = temp_space();
        turn(&space, "s1", 1);
        drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        let fix = Index::open(&space)
            .unwrap()
            .search(&Query {
                text: "fsync",
                kind: Some("decision"),
                ..Query::default()
            })
            .unwrap()[0]
            .record
            .id;

        // Words only, and a short answer: before, this turn cost no call.
        spool(&space, 10, "s1", "prompt", "", "", "it is still slow", "");
        spool(&space, 11, "s1", "turn_end", "", "", "", "Looking.");
        let next = format!(
            r#"{{"records":[{{"kind":"decision","title":"Dropping the flush did not make the hook fast","what":"The flush was removed; the user reported it is still slow.","updates":"{}"}}],"summary":{{"goal":"Make the hook fast","next_steps":["Find the real cost"]}}}}"#,
            short_id(fix)
        );
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(&next)])).unwrap();
        assert_eq!((report.calls, report.failed), (1, 0));
        let index = Index::open(&space).unwrap();
        assert_eq!(
            index.by_prefix(&id_hex(fix)).unwrap().unwrap().title,
            "Dropping the flush did not make the hook fast"
        );
        assert!(!titles(&space).contains(&"Hook does not fsync".to_string()));
        fs::remove_dir_all(&space).unwrap();
    }
}
