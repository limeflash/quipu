//! The part of an index that lives in memory: the versions of the log that
//! no run on disk covers yet (docs/DESIGN.md §4.1).
//!
//! It keeps the newest version of every record it was given. The same
//! version given twice, or versions in any order, give the same result.

use std::collections::HashMap;
use std::io;

use crate::record::Version;
use crate::search::{Meta, Part, Posting, index_fields};

#[derive(Default)]
pub struct Store {
    records: Vec<Version>,
    by_id: HashMap<u128, u32>,
    metas: Vec<Meta>,
    words: HashMap<String, Vec<Posting>>,
    trigrams: HashMap<u64, Vec<u32>>,
    supers: Vec<(u128, u128)>,
    live: u64,
    sum_len: f64,
    /// The highest clock value seen; a writer continues after it.
    pub max_hlc: u64,
}

impl Store {
    pub fn from_versions(versions: Vec<Version>) -> Store {
        let mut store = Store::default();
        for version in versions {
            store.max_hlc = store.max_hlc.max(version.hlc);
            match store.by_id.get(&version.id) {
                Some(&at) => {
                    if version.newer_than(&store.records[at as usize]) {
                        store.records[at as usize] = version;
                    }
                }
                None => {
                    store.by_id.insert(version.id, store.records.len() as u32);
                    store.records.push(version);
                }
            }
        }
        for (doc, record) in store.records.iter().enumerate() {
            let doc = doc as u32;
            let (terms, grams, len) = index_fields(record);
            for (term, tf) in terms {
                store.words.entry(term).or_default().push((doc, tf));
            }
            for gram in grams {
                store.trigrams.entry(gram).or_default().push(doc);
            }
            if !record.deleted {
                store.live += 1;
                store.sum_len += f64::from(len);
                store
                    .supers
                    .extend(record.supersedes.iter().map(|old| (*old, record.id)));
            }
            store.metas.push(Meta::of(record, len));
        }
        store
    }

    /// The newest version of every record, tombstones included.
    pub fn records(&self) -> &[Version] {
        &self.records
    }

    pub fn version(&self, doc: u32) -> Option<&Version> {
        self.records.get(doc as usize)
    }
}

impl Part for Store {
    fn docs(&self) -> u64 {
        self.live
    }

    fn sum_len(&self) -> f64 {
        self.sum_len
    }

    fn metas(&self) -> io::Result<&[Meta]> {
        Ok(&self.metas)
    }

    fn postings(&self, term: &str) -> io::Result<Vec<Posting>> {
        Ok(self.words.get(term).cloned().unwrap_or_default())
    }

    fn gram_docs(&self, gram: u64) -> io::Result<Vec<u32>> {
        Ok(self.trigrams.get(&gram).cloned().unwrap_or_default())
    }

    fn find(&self, id: u128) -> io::Result<Option<u32>> {
        Ok(self.by_id.get(&id).copied())
    }

    fn supers(&self) -> io::Result<Vec<(u128, u128)>> {
        Ok(self.supers.clone())
    }

    fn terms_with_prefix(&self, prefix: &str) -> io::Result<Vec<String>> {
        Ok(self
            .words
            .keys()
            .filter(|term| term.starts_with(prefix))
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Query, Stage, search};

    fn record(id: u128, title: &str, what: &str) -> Version {
        Version {
            id,
            hlc: 100 + id as u64,
            machine: 1,
            kind: "decision".into(),
            origin: "captured".into(),
            project: "p".into(),
            title: title.into(),
            what: what.into(),
            ..Version::default()
        }
    }

    fn store() -> Store {
        Store::from_versions(vec![
            record(
                1,
                "Hook does not fsync",
                "The capture hook renames the spool file without a flush.",
            ),
            record(
                2,
                "Sync uses per-machine packs",
                "Each machine uploads encrypted packs under its own prefix.",
            ),
            record(
                3,
                "Redaction before disk",
                "Secrets are removed in the hook, before the spool file is written.",
            ),
            Version {
                topic_key: "decision/storage".into(),
                keywords: vec!["sqlite".into()],
                ..record(
                    4,
                    "Storage is our own log",
                    "Append-only segments; the system database was rejected.",
                )
            },
            Version {
                project: "other".into(),
                ..record(
                    5,
                    "Hook latency on Windows",
                    "Process start dominates the hook.",
                )
            },
            record(
                6,
                "Пароль хранится в связке ключей",
                "Ключ пространства лежит в Keychain, не в файле.",
            ),
        ])
    }

    fn run(s: &Store, query: Query) -> Vec<(String, Stage)> {
        search(&[s as &dyn Part], &query)
            .unwrap()
            .into_iter()
            .map(|f| (s.version(f.doc).unwrap().title.clone(), f.stage))
            .collect()
    }

    fn titles(hits: &[(String, Stage)]) -> Vec<&str> {
        hits.iter().map(|h| h.0.as_str()).collect()
    }

    #[test]
    fn a_doubted_record_is_found_but_ranks_below_its_equal() {
        let doubted = Version {
            weak: true,
            ..record(1, "Router load", "The router CPU stayed low.")
        };
        let plain = record(2, "Router load", "The router CPU stayed low.");
        let s = Store::from_versions(vec![doubted, plain]);
        let found = search(
            &[&s as &dyn Part],
            &Query {
                text: "router load",
                ..Query::default()
            },
        )
        .unwrap();
        let weak: Vec<bool> = found
            .iter()
            .map(|f| s.version(f.doc).unwrap().weak)
            .collect();
        assert_eq!(weak, [false, true]);
    }

    #[test]
    fn all_words_first_then_any_word() {
        let s = store();
        let hits = run(
            &s,
            Query {
                text: "hook spool",
                ..Query::default()
            },
        );
        assert!(hits.len() >= 2 && hits[..2].iter().all(|h| h.1 == Stage::AllWords));
        assert!(titles(&hits[..2]).contains(&"Hook does not fsync"));

        // No record has both words: the ladder falls to "any word".
        let hits = run(
            &s,
            Query {
                text: "packs fsync",
                ..Query::default()
            },
        );
        assert!(hits.iter().all(|h| h.1 == Stage::AnyWord) && hits.len() == 2);
        // Strict search does not fall.
        assert!(
            run(
                &s,
                Query {
                    text: "packs fsync",
                    strict: true,
                    ..Query::default()
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn title_and_keywords_outweigh_the_body() {
        let s = store();
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "hook",
                    project: Some("p"),
                    ..Query::default()
                }
            ))[0],
            "Hook does not fsync"
        );
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "sqlite",
                    ..Query::default()
                }
            )),
            ["Storage is our own log"]
        );
    }

    #[test]
    fn fragments_catch_inflection_and_typos() {
        let s = store();
        let hits = run(
            &s,
            Query {
                text: "паролем",
                ..Query::default()
            },
        );
        assert_eq!(
            hits,
            [(
                "Пароль хранится в связке ключей".to_string(),
                Stage::Trigrams
            )]
        );
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "redacton",
                    ..Query::default()
                }
            )),
            ["Redaction before disk"]
        );
        assert!(
            run(
                &s,
                Query {
                    text: "zzzqqq",
                    ..Query::default()
                }
            )
            .is_empty()
        );
        // One close word is enough, whatever the other words are.
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "флаги redactio нет",
                    ..Query::default()
                }
            )),
            ["Redaction before disk"]
        );
    }

    #[test]
    fn small_words_do_not_decide_and_a_title_match_beats_a_mention() {
        let s = Store::from_versions(vec![
            record(1, "Hooks skip fsync", "Rename alone is enough."),
            record(
                2,
                "Record log segments",
                "There is no hook here, and why would there be: the log does fsync, no hook does, why not.",
            ),
            record(
                3,
                "One binary decided",
                "A separate capture binary was dropped.",
            ),
            record(
                4,
                "Windows run",
                "One or two of the tests, one after the other, or two at once.",
            ),
        ]);
        // "why" and "no" are in record 2 several times; they must not count.
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "why no fsync hook",
                    ..Query::default()
                }
            ))[0],
            "Hooks skip fsync"
        );
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "one binary or two",
                    ..Query::default()
                }
            ))[0],
            "One binary decided"
        );
        // Singular finds plural and the other way round.
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "hook",
                    strict: true,
                    ..Query::default()
                }
            ))[0],
            "Hooks skip fsync"
        );
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "segment logs",
                    strict: true,
                    ..Query::default()
                }
            )),
            ["Record log segments"]
        );
        // A query of small words only is still a query.
        assert!(
            !run(
                &s,
                Query {
                    text: "why not",
                    ..Query::default()
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn exact_id_and_topic_key() {
        let s = store();
        let hits = run(
            &s,
            Query {
                text: "decision/storage",
                ..Query::default()
            },
        );
        assert_eq!(
            hits[0],
            ("Storage is our own log".to_string(), Stage::Exact)
        );
        let hits = run(
            &s,
            Query {
                text: &crate::record::id_hex(6),
                ..Query::default()
            },
        );
        assert_eq!(hits[0].1, Stage::Exact);
        // A prefix shared by every id names none of them.
        assert!(
            run(
                &s,
                Query {
                    text: "000000",
                    ..Query::default()
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn project_and_kind_filters() {
        let s = store();
        assert_eq!(
            titles(&run(
                &s,
                Query {
                    text: "hook",
                    project: Some("other"),
                    ..Query::default()
                }
            )),
            ["Hook latency on Windows"]
        );
        assert!(
            run(
                &s,
                Query {
                    text: "hook",
                    kind: Some("bugfix"),
                    ..Query::default()
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn newest_version_wins_whatever_the_order() {
        let old = record(1, "Old title", "old");
        let new = Version {
            hlc: 999,
            title: "New title".into(),
            what: "fresh".into(),
            ..old.clone()
        };
        let gone = record(2, "Gone", "gone");
        let tomb = Version {
            hlc: 1000,
            deleted: true,
            ..gone.clone()
        };
        for versions in [
            vec![old.clone(), new.clone(), gone.clone(), tomb.clone()],
            vec![
                tomb.clone(),
                new.clone(),
                gone.clone(),
                old.clone(),
                new.clone(),
            ],
        ] {
            let s = Store::from_versions(versions);
            assert_eq!((s.docs(), s.max_hlc), (1, 1000));
            assert_eq!(
                titles(&run(
                    &s,
                    Query {
                        text: "title",
                        ..Query::default()
                    }
                )),
                ["New title"]
            );
            assert!(
                run(
                    &s,
                    Query {
                        text: "gone",
                        ..Query::default()
                    }
                )
                .is_empty()
            );
            assert!(
                run(
                    &s,
                    Query {
                        text: "old",
                        ..Query::default()
                    }
                )
                .is_empty()
            );
        }
    }

    #[test]
    fn superseded_records_sink_and_say_what_replaced_them() {
        let old = record(1, "Database is postgres", "We use postgres for storage.");
        let new = Version {
            supersedes: vec![1],
            ..record(
                2,
                "Database is sqlite now",
                "We moved storage from postgres.",
            )
        };
        let s = Store::from_versions(vec![old, new]);
        let found = search(
            &[&s as &dyn Part],
            &Query {
                text: "postgres",
                ..Query::default()
            },
        )
        .unwrap();
        assert_eq!(s.version(found[0].doc).unwrap().id, 2);
        let older = found
            .iter()
            .find(|f| s.version(f.doc).unwrap().id == 1)
            .unwrap();
        assert_eq!(older.superseded_by, Some(2));
    }

    #[test]
    fn a_record_replaced_twice_leads_to_the_one_that_stands() {
        let replaced = |id, title, old: &[u128]| Version {
            supersedes: old.to_vec(),
            ..record(id, title, "text")
        };
        let s = Store::from_versions(vec![
            replaced(1, "Database is postgres", &[]),
            replaced(2, "Storage is sqlite", &[1]),
            replaced(3, "All is kept in plain files", &[2]),
        ]);
        let query = Query {
            text: "postgres",
            ..Query::default()
        };
        let found: Vec<u128> = search(&[&s as &dyn Part], &query)
            .unwrap()
            .iter()
            .map(|f| s.version(f.doc).unwrap().id)
            .collect();
        assert_eq!(found, [3, 1], "the one between says no more");
    }

    #[test]
    fn a_newer_version_in_another_part_hides_the_older_one() {
        let old = Store::from_versions(vec![
            record(1, "Database is postgres", "old text"),
            record(2, "Cache is redis", "kept"),
        ]);
        let newer = Store::from_versions(vec![
            Version {
                hlc: 5000,
                title: "Database is sqlite".into(),
                ..record(1, "", "new text")
            },
            Version {
                hlc: 5000,
                deleted: true,
                ..record(2, "Cache is redis", "kept")
            },
        ]);
        let parts: [&dyn Part; 2] = [&old, &newer];
        // The old title is no longer findable, in either order of the parts.
        for parts in [parts, [parts[1], parts[0]]] {
            assert!(
                search(
                    &parts,
                    &Query {
                        text: "postgres",
                        ..Query::default()
                    }
                )
                .unwrap()
                .is_empty()
            );
            assert!(
                search(
                    &parts,
                    &Query {
                        text: "redis",
                        ..Query::default()
                    }
                )
                .unwrap()
                .is_empty(),
                "a tombstone in one part must hide the record in another"
            );
            assert_eq!(
                search(
                    &parts,
                    &Query {
                        text: "sqlite",
                        ..Query::default()
                    }
                )
                .unwrap()
                .len(),
                1
            );
        }
    }
}
