use std::cell::Cell;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::*;
use crate::log::Policy;
use crate::stats::Lcg;

thread_local! {
    /// Steps left before the next one is a kill.
    pub(super) static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
}

const SECRET: &str = "Kestrel-Umbra-77";
const TITLE: &str = "The staging router asks for a second password";
const TARGET: u128 = 0xabcd_0000_0000_0000_0000_0000_0000_0001;
const TOLD: u128 = 0xabcd_0000_0000_0000_0000_0000_0000_0002;
const OTHERS: u64 = 30;

fn version(id: u128, hlc: u64, machine: u64, kind: &str, title: &str, what: &str) -> Version {
    Version {
        id,
        hlc,
        machine,
        kind: kind.into(),
        origin: "captured".into(),
        project: "github.com/acme/app".into(),
        session: "s1".into(),
        title: title.into(),
        what: what.into(),
        ..Version::default()
    }
}

fn machine_of(space: &Path) -> u64 {
    space::read_config(space).unwrap().machine_id
}

/// A space with one record to erase in several versions and places, and
/// others that share its segments.
fn filled(name: &str) -> PathBuf {
    let space = space::init_in(&newfile::scratch(name), "personal").unwrap();
    let me = machine_of(&space);
    let what = format!("The person at the desk gave {SECRET} for the router in the staging rack.");
    let mut one = version(TARGET, 100, me, "config", TITLE, &what);
    one.sources = vec!["00000000000000000007-1-aaaa".into()];
    let other = |n: u64| {
        let title = format!("Unrelated fact number {n}");
        let what = format!("Service {n} listens on port {}.", 4000 + n);
        version(u128::from(n) + 1, 1000 + n, me, "decision", &title, &what)
    };
    log::append(&space, me, &[other(0), one.clone(), other(1)]).unwrap();
    let mut second = one.clone();
    (second.hlc, second.why) = (200, "It was changed after the audit.".into());
    // As another machine wrote it.
    second.machine = 7;
    log::append(&space, 7, &[second.clone()]).unwrap();
    let told = format!("User: how do I get in?\n\nAgent: {what} Ask the desk again if it fails.");
    log::append(
        &space,
        me,
        &[version(TOLD, 210, me, EXCHANGE, "how do I get in?", &told)],
    )
    .unwrap();
    for n in (2..OTHERS).step_by(4) {
        let batch: Vec<Version> = (n..(n + 4).min(OTHERS)).map(other).collect();
        log::append(&space, me, &batch).unwrap();
    }
    Index::open(&space).unwrap().maintain().unwrap();
    // A forgotten record keeps its text in the log.
    crate::heads::forget(&space, TARGET).unwrap();

    for (dir, name, text) in [
        ("spool", "00000000000000000009-1-bbbb.json", what.as_str()),
        (
            "spool",
            "00000000000000000010-1-cccc.json",
            "nothing of the kind",
        ),
        (
            "events/2026-01-02",
            "00000000000000000007-1-aaaa.json",
            "cited",
        ),
        (
            "events/2026-01-02",
            "00000000000000000008-1-dddd.json",
            "another event",
        ),
        (
            "state/parked/s1-5",
            "00000000000000000006-1-eeee.json",
            what.as_str(),
        ),
        ("state/answers", "s1", what.as_str()),
        ("state/scratch", "request.json", what.as_str()),
        ("state/agent-backups", "CLAUDE.md", "Be brief."),
    ] {
        fs::create_dir_all(space.join(dir)).unwrap();
        let body = json::to_string(&Value::Obj(vec![(
            "output".into(),
            Value::Str(text.into()),
        )]));
        fs::write(space.join(dir).join(name), body).unwrap();
    }
    space
}

fn everything(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    files_under(dir, 9, &mut files).unwrap();
    files
}

fn holds(dir: &Path, text: &str) -> Vec<PathBuf> {
    let mut files = everything(dir);
    let text = text.as_bytes();
    files.retain(|f| fs::read(f).unwrap().windows(text.len()).any(|w| w == text));
    files
}

/// All versions in the log of the records that are not to be erased.
fn others(space: &Path) -> Vec<String> {
    let mut out = BTreeSet::new();
    log::visit(space, &|_| false, &mut |_, read| {
        let (versions, whole) = log::decode(&read?);
        assert!(whole, "a damaged segment");
        out.extend(
            versions
                .iter()
                .filter(|v| ![TARGET, TOLD].contains(&v.id))
                .map(|v| json::to_string(&v.to_json())),
        );
        Ok(())
    })
    .unwrap();
    out.into_iter().collect()
}

fn request() -> Request {
    Request {
        id: TARGET,
        ..Request::default()
    }
}

fn erase(space: &Path) -> Result<Plan, String> {
    let seen = plan(space, &request())?.seen;
    run(space, &request(), &seen)
}

fn next_start(space: &Path) {
    let _drain = drain::exclusive(space).unwrap().unwrap();
    assert!(caught_up(space, sync::exclusive).unwrap());
}

fn assert_erased(space: &Path) {
    for text in [SECRET, TITLE, "changed after the audit", "how do I get in"] {
        assert_eq!(holds(space, text), Vec::<PathBuf>::new(), "{text}");
    }
    assert!(jobs(space).unwrap().is_empty());
    let index = Index::open(space).unwrap();
    for id in [TARGET, TOLD] {
        assert!(index.by_prefix(&id_hex(id)).unwrap().unwrap().is_mark());
        assert!(
            log::history(space, id)
                .unwrap()
                .iter()
                .all(Version::is_mark)
        );
    }
    for n in 0..OTHERS {
        let found = index.by_prefix(&id_hex(u128::from(n) + 1)).unwrap();
        assert_eq!(found.unwrap().title, format!("Unrelated fact number {n}"));
    }
}

#[test]
fn the_plan_shows_all_that_goes_and_touches_nothing() {
    let space = filled("erase-plan");
    let before = everything(&space);
    let found = plan(&space, &request()).unwrap();
    let ids = |list: &[Found]| list.iter().map(|f| f.record.id).collect::<Vec<_>>();
    assert_eq!(ids(&found.records), [TARGET, TOLD]);
    assert_eq!(found.records[0].versions, 3);
    assert_eq!(found.events.len(), 3, "{:?}", found.events);
    assert_eq!(found.files.len(), 2, "{:?}", found.files);
    assert_eq!(everything(&space), before);

    // One left out stays; one of another kind with the same words is shown.
    let me = machine_of(&space);
    let same = version(0x55, 5000, me, "decision", TITLE, "Kept by hand.");
    log::append(&space, me, &[same]).unwrap();
    let keep = Request {
        keep: HashSet::from([TOLD]),
        ..request()
    };
    let found = plan(&space, &keep).unwrap();
    assert_eq!(ids(&found.records), [TARGET]);
    assert_eq!(ids(&found.beside), [TOLD, 0x55]);
    // A word given by the person goes wherever it is.
    let everywhere = Request {
        phrase: "kept BY hand".into(),
        ..request()
    };
    assert!(ids(&plan(&space, &everywhere).unwrap().records).contains(&0x55));
    let short = Request {
        phrase: "abc".into(),
        ..request()
    };
    assert!(plan(&space, &short).is_err());
}

#[test]
fn a_phrase_is_found_in_the_event_that_ends_a_record() {
    let space = space::init_in(&newfile::scratch("erase-event"), "personal").unwrap();
    let me = machine_of(&space);
    let asked = version(TARGET, 100, me, "config", TITLE, "It is a router.");
    let beside = Version {
        ends_when: format!("{SECRET} is changed"),
        ..version(TOLD, 200, me, "config", "A stand-in", "Use the old rack.")
    };
    log::append(&space, me, &[asked, beside]).unwrap();
    let request = Request {
        phrase: SECRET.into(),
        ..request()
    };
    let plan = plan(&space, &request).unwrap();
    assert_eq!(plan.records.len(), 2);
}

#[test]
fn erased_text_is_nowhere_and_cannot_come_back() {
    let space = filled("erase");
    let kept = others(&space);
    // A process that opened the index before.
    let mut stale = Index::open(&space).unwrap();
    erase(&space).unwrap();
    assert_erased(&space);
    assert_eq!(others(&space), kept);
    assert!(space.join("state/agent-backups/CLAUDE.md").exists());
    assert_eq!(event_files(&space).unwrap().len(), 2);

    stale.maintain().unwrap();
    let me = machine_of(&space);
    let again = version(TARGET, u64::MAX / 4, me, "config", TITLE, SECRET);
    assert!(log::append(&space, me, &[again]).is_err());
    assert!(crate::heads::restore(&space, TARGET, None).is_err());
    assert!(erase(&space).is_err(), "it is erased already");
    fs::remove_dir_all(space.join(index::RUNS_DIR)).unwrap();
    Index::open(&space).unwrap().maintain().unwrap();
    let now = Policy {
        min_inputs: 2,
        min_age_secs: 0,
        ..Policy::default()
    };
    log::compact(&space, &now).unwrap();
    assert_erased(&space);
    assert_eq!(others(&space), kept);
}

#[test]
fn a_topic_and_a_summary_go_on_under_a_new_id() {
    let space = space::init_in(&newfile::scratch("erase-topic"), "personal").unwrap();
    let me = machine_of(&space);
    let id = crate::record::keyed_id(&["", "decision/storage"]);
    let mut topic = version(id, 100, me, "decision", TITLE, "Our own log.");
    (topic.project, topic.topic_key) = (String::new(), "decision/storage".into());
    log::append(&space, me, &[topic]).unwrap();
    let request = Request {
        id,
        ..Request::default()
    };
    let seen = plan(&space, &request).unwrap().seen;
    run(&space, &request, &seen).unwrap();
    let index = Index::open(&space).unwrap();
    let (next, closed) = index.topic("", "decision/storage").unwrap();
    let same_key = index.unerased(&["", "decision/storage"]).unwrap();
    for new in [next, same_key] {
        assert_ne!(new, id);
        let version = version(new, 200, me, "decision", "Storage", "It goes on.");
        log::append(&space, me, &[version]).unwrap();
    }
    assert!(closed.is_empty());
}

#[test]
fn records_that_wait_for_a_translation_and_suggested_permissions_go_too() {
    let space = filled("erase-waiting");
    let me = machine_of(&space);
    let line = |id: u128, title: &str| {
        let waits = version(id, 50, me, "decision", title, "");
        json::to_string(&waits.to_json()) + "\n"
    };
    let kept = line(0x88, "Waits and stays") + "a line that cannot be read\n";
    let gone = line(0x89, &format!("Waits with {SECRET}"));
    // Killed between the log and this file, an import leaves a record in both.
    let both = line(TARGET, TITLE);
    fs::write(space.join(WAITING_FILE), format!("{both}{kept}{gone}")).unwrap();
    let suggested = space.join(PERMISSIONS_DIR);
    fs::create_dir_all(&suggested).unwrap();
    let by_id = suggested.join(format!("{}.json", id_hex(TARGET)));
    fs::write(&by_id, "{\"record\":{\"title\":\"In other words\"}}").unwrap();
    fs::write(
        suggested.join("other.json"),
        "{\"record\":{\"title\":\"Stays\"}}",
    )
    .unwrap();

    let request = Request {
        phrase: SECRET.into(),
        ..request()
    };
    let seen = plan(&space, &request).unwrap();
    assert!(seen.records.iter().any(|f| f.record.id == 0x89));
    {
        let _import = Lock::take(&space.join(IMPORT_LOCK)).unwrap().unwrap();
        assert!(run(&space, &request, &seen.seen).is_err());
        assert!(jobs(&space).unwrap().is_empty());
    }
    run(&space, &request, &seen.seen).unwrap();
    assert_eq!(fs::read_to_string(space.join(WAITING_FILE)).unwrap(), kept);
    assert!(!by_id.exists() && suggested.join("other.json").exists());
    assert_erased(&space);
}

#[test]
fn nothing_goes_when_the_list_changed_or_somebody_works() {
    let space = filled("erase-changed");
    let seen = plan(&space, &request()).unwrap().seen;
    {
        let _drain = drain::exclusive(&space).unwrap().unwrap();
        assert!(run(&space, &request(), &seen).is_err());
    }
    {
        let _sync = sync::exclusive(&space).unwrap().unwrap();
        assert!(run(&space, &request(), &seen).is_err());
    }
    let me = machine_of(&space);
    let more = version(0x66, 6000, me, SUMMARY, "Session", TITLE);
    log::append(&space, me, &[more]).unwrap();
    assert!(
        run(&space, &request(), &seen)
            .unwrap_err()
            .contains("changed")
    );
    assert!(!holds(&space, SECRET).is_empty());
    assert!(log::erased(&space).unwrap().is_empty());
}

#[test]
fn a_suggested_permission_goes_with_its_record_whatever_its_file_is_called() {
    let space = filled("erase-suggested");
    let me = machine_of(&space);
    let suggest = |id: u128, title: &str| {
        let record = version(id, 220, me, "preference", title, "Said at the desk.");
        let index = Index::open(&space).unwrap();
        assert!(crate::permission::hold(&space, &index, &record, true, false, 1).unwrap());
    };
    suggest(TARGET, "Told in other words");
    suggest(0x91, "Another one");
    erase(&space).unwrap();
    assert_eq!(crate::permission::kept_ids(&space).unwrap(), [0x91]);
    assert_erased(&space);
}

#[test]
fn a_record_that_appears_beside_the_list_stops_the_erasure() {
    let space = filled("erase-beside");
    let me = machine_of(&space);
    for (id, kind, title) in [(0x67, "decision", TITLE), (0x68, SUMMARY, "Session")] {
        let seen = plan(&space, &request()).unwrap();
        log::append(&space, me, &[version(id, 6000, me, kind, title, "New.")]).unwrap();
        let now = plan(&space, &request()).unwrap();
        assert_eq!(now.records.len(), seen.records.len(), "it stays");
        let refused = run(&space, &request(), &seen.seen).unwrap_err();
        assert!(refused.contains("changed"), "{refused}");
    }
    assert!(!holds(&space, SECRET).is_empty());
}

#[test]
fn the_whole_list_is_printed_and_no_title_can_move_the_cursor() {
    let found: Vec<Found> = (0..90)
        .map(|n| Found {
            record: version(n, 1, 1, "config", "One\n\u{1b}[2Jtwo <b>", ""),
            versions: 2,
        })
        .collect();
    let lines = ask::lines(&found);
    assert_eq!(lines.len(), 90);
    for line in lines {
        assert!(line.contains("two &lt;b>"), "{line}");
        assert!(!line.contains(char::is_control), "{line}");
    }
}

#[test]
fn the_last_good_copy_of_a_damaged_part_stays_in_the_index() {
    let space = filled("erase-last-copy");
    let path = log::segments(&space)
        .unwrap()
        .into_iter()
        .find(|path| {
            let (versions, _) = log::read_segment(path).unwrap();
            versions.iter().any(|v| v.title.ends_with("number 9"))
        })
        .unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(Index::open(&space).unwrap().damaged == 0, "a run covers it");
    erase(&space).unwrap();
    assert_erased(&space);
}

#[test]
fn a_damaged_segment_keeps_what_cannot_be_read() {
    let space = filled("erase-damaged");
    let me = machine_of(&space);
    let versions = [
        version(TARGET, 300, me, "config", TITLE, SECRET),
        version(0x77, 301, me, "decision", "Kept", "Kept as it is."),
        version(0x78, 302, me, "decision", "Torn", "Cannot be read."),
    ];
    let path = log::append(&space, me, &versions).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let at = bytes.len() - 20;
    bytes[at] ^= 1;
    fs::write(&path, &bytes).unwrap();
    let tail = bytes[bytes.len() - 150..].to_vec();
    erase(&space).unwrap();
    assert!(holds(&space, SECRET).is_empty());
    assert!(fs::read(&path).unwrap().ends_with(&tail));
    assert_eq!(log::read_segment(&path).unwrap().0, versions[1..2]);
    assert!(status(&space).unwrap().is_empty());

    // The erased record itself in the part that cannot be read: said.
    let path = log::segments(&space).unwrap().pop().unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let torn = log::encode(&versions[..1]);
    bytes.extend_from_slice(&torn.as_bytes()[20..torn.len() - 9]);
    fs::write(&path, bytes).unwrap();
    assert!(status(&space).unwrap()[0].contains("damaged"));
}

#[test]
fn a_kill_at_each_step_leaves_the_old_state_or_a_job_that_is_finished() {
    let mut steps = 0;
    loop {
        let space = filled("erase-step");
        let kept = others(&space);
        let seen = plan(&space, &request()).unwrap().seen;
        LEFT.set(steps);
        let done = run(&space, &request(), &seen);
        LEFT.set(usize::MAX);
        assert_eq!(others(&space), kept, "step {steps}");
        if done.is_ok() {
            assert_erased(&space);
            break;
        }
        if jobs(&space).unwrap().is_empty() {
            assert_eq!(steps, 0, "only the first step leaves the old state");
            assert_eq!(log::history(&space, TARGET).unwrap().len(), 3);
        } else {
            // Killed a second time while it is finished, one step further.
            LEFT.set(1);
            {
                let _drain = drain::exclusive(&space).unwrap().unwrap();
                let _ = caught_up(&space, sync::exclusive);
            }
            LEFT.set(usize::MAX);
            assert_eq!(others(&space), kept, "step {steps}, second kill");
            next_start(&space);
            assert_erased(&space);
        }
        assert_eq!(others(&space), kept, "step {steps}, finished");
        steps += 1;
    }
    assert!(steps > 12, "only {steps} steps were tried");
}

const CHILD: &str = "QUIPU_TEST_ERASE_IN";

/// Not a test of its own: the process that
/// [`kills_at_random_lose_no_other_record`] kills.
#[test]
fn child_that_is_killed() {
    let Some(space) = std::env::var_os(CHILD).map(PathBuf::from) else {
        return;
    };
    let seen = plan(&space, &request()).unwrap().seen;
    println!("\nready");
    run(&space, &request(), &seen).unwrap();
    println!("\ndone");
}

#[test]
fn kills_at_random_lose_no_other_record() {
    let start = |space: &Path| {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "erase::tests::child_that_is_killed",
                "--nocapture",
            ])
            .env(CHILD, space)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap() == "ready"));
        (child, lines)
    };
    // How long an erasure takes on this machine.
    let space = filled("erase-kill");
    let (mut child, mut lines) = start(&space);
    let begun = std::time::Instant::now();
    assert!(lines.any(|line| line.unwrap() == "done"));
    let whole = begun.elapsed().as_micros() as usize;
    child.wait().unwrap();
    assert_erased(&space);

    let mut rng = Lcg(20_261_226);
    let (mut old, mut jobs_left, mut finished) = (0, 0, 0);
    // More of them with QUIPU_TEST_KILLS=200.
    let rounds = std::env::var("QUIPU_TEST_KILLS").map_or(6, |n| n.parse().unwrap());
    for round in 0..rounds {
        let space = filled("erase-kill");
        let me = machine_of(&space);
        let mut kept = others(&space);
        let (mut child, _lines) = start(&space);
        // Every other kill falls after the job is written.
        while round % 2 == 0
            && jobs(&space).unwrap().is_empty()
            && log::erased(&space).unwrap().is_empty()
        {
            std::thread::sleep(Duration::from_micros(200));
        }
        let stop = std::time::Instant::now() + Duration::from_micros(rng.next(whole) as u64);
        // Somebody else writes meanwhile. What was acknowledged stays.
        for n in 0.. {
            if std::time::Instant::now() >= stop {
                break;
            }
            let new = version(
                0x9000 + n,
                9000 + round,
                me,
                "decision",
                "Written meanwhile",
                "",
            );
            log::append(&space, me, std::slice::from_ref(&new)).unwrap();
            kept.push(json::to_string(&new.to_json()));
            std::thread::sleep(Duration::from_millis(1));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        kept.sort();
        assert_eq!(others(&space), kept, "round {round}");
        if !jobs(&space).unwrap().is_empty() {
            jobs_left += 1;
            next_start(&space);
            assert_erased(&space);
        } else if log::erased(&space).unwrap().is_empty() {
            old += 1;
            assert_eq!(log::history(&space, TARGET).unwrap().len(), 3);
            erase(&space).unwrap();
            assert_erased(&space);
        } else {
            finished += 1;
            assert_erased(&space);
        }
        assert_eq!(others(&space), kept, "round {round}, finished");
    }
    println!("old state {old}, job left {jobs_left}, finished {finished}");
    assert!(rounds < 40 || jobs_left > 0, "no kill hit the erasure");
}
