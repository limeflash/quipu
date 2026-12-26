//! What was erased leaves the shared store (docs/DESIGN.md §6.6, "Erased
//! records"). A machine cleans the packs under its own name only.

use super::*;

/// Opens this machine's packs that were not looked at since the last
/// erasure, and replaces each that holds an erased version by one without
/// it. The rest of a pack is in the store under its new number before the
/// old one is deleted. The caller holds the sync lock.
pub(super) fn own_packs(
    space_dir: &Path,
    store: &dyn Remote,
    keys: &Keys,
    machine: u64,
    report: &mut Report,
) -> Result<(), String> {
    let file = space_dir.join(erase::STORE_FILE);
    if !file.exists() {
        return Ok(());
    }
    let erased = log::erased(space_dir).map_err(io_text)?;
    // Listed again: this cycle has stored packs since the first listing.
    let names = store
        .list(&format!("{}/", hex(&keys.space_id)))
        .map_err(io_text)?;
    let listed = listed_packs(&names, keys, machine);
    let mut clean = read_taken(&file).map_err(io_text)?;
    let mut all = true;
    for &seq in listed.difference(&clean.clone()) {
        let name = pack_name(&keys.space_id, machine, seq);
        let versions = match fetch(store, &name)
            .map_err(io_text)?
            .and_then(|bytes| unpack(keys, machine, seq, &bytes))
        {
            Ok(versions) => versions,
            Err(why) => {
                all = false;
                report.refused.push(format!(
                    "{name}: cannot tell whether it holds an erased record: {why}"
                ));
                continue;
            }
        };
        let gone = |v: &Version| erased.contains(&v.id) && !v.is_mark();
        if versions.iter().any(gone) {
            let mut packer = own_packer(space_dir, store, keys, machine, &listed)?;
            let mut stored = Vec::new();
            for version in versions.into_iter().filter(|v| !gone(v)) {
                stored.extend(packer.add(version)?);
            }
            stored.extend(packer.send()?);
            let mut pushed = read_pushed(space_dir).map_err(io_text)?;
            for packs in pushed.values_mut().filter(|packs| packs.contains(&seq)) {
                packs.retain(|pack| *pack != seq);
                packs.extend(&stored);
            }
            write_pushed(space_dir, &pushed).map_err(io_text)?;
            store.delete(&name).map_err(io_text)?;
            clean.extend(stored);
        }
        clean.insert(seq);
        write_taken(&file, &clean).map_err(io_text)?;
    }
    if all {
        fs::remove_file(&file).map_err(io_text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{machine, pair, write};
    use super::*;
    use crate::index::Index;
    use crate::record::id_hex;

    const APP: &str = "github.com/acme/app";
    const TITLE: &str = "The staging router asks for a second password";

    fn erase_one(dir: &Path, id: u128) {
        let request = erase::Request {
            id,
            ..erase::Request::default()
        };
        let seen = erase::plan(dir, &request).unwrap().seen;
        erase::run(dir, &request, &seen).unwrap();
    }

    /// The titles of all versions in the store that the key opens.
    fn stored(dir: &Path) -> Vec<String> {
        let config = space::read_config(dir).unwrap();
        let store = remote(dir, &config.sync).unwrap().unwrap();
        let keys = Keys::load(dir).unwrap().unwrap();
        let names = store.list(&format!("{}/", hex(&keys.space_id))).unwrap();
        let mut out = Vec::new();
        for author in listed_machines(&names) {
            for seq in listed_packs(&names, &keys, author) {
                let bytes = store.get(&pack_name(&keys.space_id, author, seq)).unwrap();
                let versions = unpack(&keys, author, seq, &bytes).unwrap();
                out.extend(versions.into_iter().map(|v| v.title));
            }
        }
        out.sort();
        out
    }

    fn sync(dir: &Path) -> Report {
        cycle(dir).unwrap().unwrap()
    }

    fn title_of(dir: &Path, id: u128) -> String {
        let index = Index::open(dir).unwrap();
        index.by_prefix(&id_hex(id)).unwrap().unwrap().title
    }

    #[test]
    fn what_one_machine_erases_leaves_the_store_and_the_other_machine() {
        let (a, b, _store) = pair();
        write(&a, 1, 100, APP, TITLE);
        write(&a, 2, 101, APP, "Kept by the first");
        sync(&a);
        sync(&b);
        // The other machine has a version of its own and an event with the
        // same words.
        write(&b, 1, 200, APP, TITLE);
        write(&b, 3, 102, APP, "Kept by the second");
        sync(&b);
        sync(&a);
        let day = b.join("events/2026-01-02");
        fs::create_dir_all(&day).unwrap();
        fs::write(day.join("1.json"), format!("{{\"output\":\"{TITLE}\"}}")).unwrap();
        assert_eq!(stored(&a).iter().filter(|t| *t == TITLE).count(), 2);

        erase_one(&a, 1);
        sync(&a);
        assert!(!a.join(erase::STORE_FILE).exists());
        // The second machine's pack is its own to clean, also of a version
        // newer than the mark that it had not sent yet.
        write(&b, 1, time::now_ms() + 3_600_000, APP, TITLE);
        sync(&b);
        let rest = ["", "Kept by the first", "Kept by the second"];
        assert_eq!(stored(&a), rest);
        sync(&a);
        for dir in [&a, &b] {
            assert!(log::history(dir, 1).unwrap().iter().all(|v| v.is_mark()));
            assert_eq!(title_of(dir, 2), "Kept by the first");
            assert_eq!(title_of(dir, 3), "Kept by the second");
            let quiet = sync(dir);
            assert_eq!((quiet.packs_sent, quiet.packs_received), (0, 0));
        }
        assert!(!day.join("1.json").exists());
        assert_eq!(stored(&a), rest);
    }

    /// What a version of Quipu that knows no marks does with the packs of
    /// `from`: every version enters the log, and the packs count as taken.
    fn pulled_by_an_older_version(dir: &Path, from: &Path) {
        let author = machine(from);
        let keys = Keys::load(dir).unwrap().unwrap();
        let config = space::read_config(dir).unwrap();
        let store = remote(dir, &config.sync).unwrap().unwrap();
        let names = store.list(&format!("{}/", hex(&keys.space_id))).unwrap();
        let listed = listed_packs(&names, &keys, author);
        for &seq in &listed {
            let bytes = store.get(&pack_name(&keys.space_id, author, seq)).unwrap();
            let versions = unpack(&keys, author, seq, &bytes).unwrap();
            log::append(dir, author, &versions).unwrap();
        }
        let taken = state_file(dir, &format!("{PULLED_PREFIX}{author:016x}"));
        write_taken(&taken, &listed).unwrap();
    }

    #[test]
    fn a_mark_that_an_older_version_took_is_acted_on_after_the_update() {
        for by_drain in [false, true] {
            let (a, b, _store) = pair();
            write(&a, 1, 100, APP, TITLE);
            write(&a, 2, 101, APP, "Kept by the first");
            sync(&a);
            sync(&b);
            write(&b, 1, 200, APP, TITLE);
            sync(&b);
            erase_one(&a, 1);
            sync(&a);
            pulled_by_an_older_version(&b, &a);
            // Newer than the mark, and not sent yet.
            write(&b, 1, time::now_ms() + 3_600_000, APP, TITLE);

            if by_drain {
                let _drain = drain::exclusive(&b).unwrap().unwrap();
                assert!(erase::caught_up(&b, exclusive).unwrap());
                assert!(log::erased(&b).unwrap().contains(&1));
            }
            sync(&b);
            assert!(log::history(&b, 1).unwrap().iter().all(|v| v.is_mark()));
            assert!(log::erased(&b).unwrap().contains(&1));
            assert_eq!(title_of(&b, 2), "Kept by the first");
            assert_eq!(stored(&b), ["", "Kept by the first"]);
        }
    }

    #[test]
    fn a_mark_that_comes_during_a_drain_waits_and_nothing_is_sent_meanwhile() {
        let (a, b, _store) = pair();
        write(&a, 1, 100, APP, TITLE);
        sync(&a);
        sync(&b);
        erase_one(&a, 1);
        sync(&a);
        {
            let _drain = drain::exclusive(&b).unwrap().unwrap();
            sync(&b);
            assert_eq!(cycle(&b).unwrap(), None, "the job is not finished");
        }
        sync(&b);
        assert!(log::history(&b, 1).unwrap().iter().all(|v| v.is_mark()));
    }

    #[test]
    fn an_erased_version_from_a_late_pack_or_a_rotation_is_not_taken() {
        let (a, b, _store) = pair();
        write(&b, 1, 100, APP, TITLE);
        write(&b, 2, 101, APP, "Kept");
        sync(&b);
        sync(&a);
        erase_one(&a, 1);
        // The second machine is away; the first reads its pack once more.
        for entry in fs::read_dir(a.join(STATE_DIR)).unwrap().flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(PULLED_PREFIX)
            {
                fs::remove_file(entry.path()).unwrap();
            }
        }
        assert_eq!(sync(&a).versions_received, 0);
        assert!(stored(&a).contains(&TITLE.to_string()));
        rotate(&a).unwrap();
        assert_eq!(stored(&a), ["", "Kept"]);
        assert_eq!(machine(&a), space::read_config(&a).unwrap().machine_id);
    }

    #[test]
    fn a_pack_replaced_only_in_part_is_cleaned_by_the_next_cycle() {
        let (a, _b, store) = pair();
        write(&a, 1, 100, APP, TITLE);
        write(&a, 2, 101, APP, "Kept");
        sync(&a);
        erase_one(&a, 1);
        // Killed after the rest was stored, before the old pack went: the
        // store holds both, and the old one is not looked at yet.
        let folder = Folder { root: store };
        let keys = Keys::load(&a).unwrap().unwrap();
        let names = folder.list(&format!("{}/", hex(&keys.space_id))).unwrap();
        let listed = listed_packs(&names, &keys, machine(&a));
        let mut packer = own_packer(&a, &folder, &keys, machine(&a), &listed).unwrap();
        for v in log::history(&a, 2).unwrap() {
            packer.add(v).unwrap();
        }
        packer.send().unwrap();
        sync(&a);
        assert_eq!(stored(&a), ["", "Kept", "Kept"]);
        assert!(!a.join(erase::STORE_FILE).exists());
    }
}
