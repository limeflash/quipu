//! What an agent may read of the records that are there. The MCP tools, the
//! session start, the arrival in another project and the terminal's `search`,
//! `get`, `history` and `session` all ask here. A record can be older than the
//! rule of `deny_remotes` that refuses its project. The person's own page,
//! `quipu restore` and `forget` still reach it.

use std::io;
use std::path::Path;

use crate::index::{Hit, Index};
use crate::record::Version;
use crate::search::{DEFAULT_LIMIT, Query};
use crate::{project, space};

pub struct Allowed {
    remotes: Vec<String>,
    /// The project of the folder that asks, when that is not refused. A
    /// project without a remote may have got a refused one since, see
    /// [`project::key_refused`]; of this one the folder itself has told.
    here: Option<String>,
}

impl Allowed {
    /// By the rules of now. `here` is the project the caller is in, already
    /// judged by its folder.
    pub fn read(space_dir: &Path, here: Option<&str>) -> Result<Allowed, String> {
        match space::read_config(space_dir) {
            Ok(config) => Ok(Allowed::of(&config, here)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                Ok(Allowed::of(&space::Config::default(), here))
            }
            Err(e) => Err(format!("the space's config cannot be read: {e}")),
        }
    }

    pub fn of(config: &space::Config, here: Option<&str>) -> Allowed {
        Allowed {
            remotes: config.deny_remotes.clone(),
            here: here.map(str::to_string),
        }
    }

    /// The same for a command run in the current folder.
    pub fn here(space_dir: &Path) -> Result<Allowed, String> {
        let config = space::read_config(space_dir)
            .map_err(|e| format!("the space's config cannot be read: {e}"))?;
        let project = std::env::current_dir()
            .ok()
            .filter(|dir| !project::fenced(dir, &config.deny_remotes, &config.deny_paths))
            .map(|dir| project::key_for(&dir).project(config.machine_id));
        Ok(Allowed::of(&config, project.as_deref()))
    }

    pub fn project(&self, key: &str) -> bool {
        !project::key_refused(key, &self.remotes)
            || key.starts_with(project::LOCAL) && self.here.as_deref() == Some(key)
    }

    pub fn by_prefix(&self, index: &Index, prefix: &str) -> io::Result<Option<Version>> {
        let found = index.by_prefix(prefix)?;
        Ok(found.filter(|r| self.project(&r.project)))
    }

    /// The search without the records that are refused. They take no place:
    /// when some were found, more is asked for.
    pub fn search(&self, index: &Index, query: &Query) -> io::Result<Vec<Hit>> {
        let wanted = match query.limit {
            0 => DEFAULT_LIMIT,
            limit => limit,
        };
        let mut limit = wanted;
        loop {
            let mut hits = index.search(&Query { limit, ..*query })?;
            let all = hits.len() < limit;
            hits.retain(|h| self.project(&h.record.project));
            if all || hits.len() >= wanted {
                hits.truncate(wanted);
                return Ok(hits);
            }
            limit *= 4;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_older_than_the_rule_is_served_to_no_agent_and_kept_for_the_person() {
        let base = crate::newfile::scratch("allowed");
        let space = space::init_in(&base, "personal").unwrap();
        let keys = [
            "github.com/acme/api",
            "local/01/me/here",
            "local/01/me/there",
            "",
        ];
        let records: Vec<Version> = (1u128..)
            .zip(keys)
            .map(|(n, key)| Version {
                id: n << 100,
                hlc: n as u64,
                machine: 1,
                kind: "decision".into(),
                project: key.into(),
                title: "The hook does not flush".into(),
                ..Version::default()
            })
            .collect();
        crate::log::append(&space, 1, &records).unwrap();
        let index = Index::open(&space).unwrap();
        let query = Query {
            text: "hook flush",
            limit: 2,
            ..Query::default()
        };
        let served = || {
            let allowed = Allowed::read(&space, Some(keys[1])).unwrap();
            let one = |r: &Version| allowed.by_prefix(&index, &crate::record::id_hex(r.id));
            let opened: Vec<bool> = records.iter().map(|r| one(r).unwrap().is_some()).collect();
            (allowed.search(&index, &query).unwrap(), opened)
        };
        assert_eq!(served().1, [true; 4]);
        let config = space.join(space::CONFIG_FILE);
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, text + "deny_remotes = github.com/acme/*\n").unwrap();
        let (hits, opened) = served();
        assert_eq!(opened, [false, true, false, true]);
        let mut found: Vec<&str> = hits.iter().map(|h| &*h.record.project).collect();
        found.sort_unstable();
        assert_eq!(found, ["", keys[1]], "the refused ones took no place");
        assert!(crate::heads::forget(&space, records[0].id).unwrap().deleted);
    }
}
