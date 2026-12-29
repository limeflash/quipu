//! Commands a person runs by hand: `add`, `search`, `get`.

use std::path::PathBuf;

use crate::index::Index;
use crate::record::{self, BY_HAND, Version, id_hex, short_id};
use crate::search::Query;
use crate::{log, redact, space, time};

/// Flags (`--name value`) and the remaining words of a command line.
pub(crate) struct Args {
    pub(crate) flags: Vec<(String, String)>,
    pub(crate) rest: Vec<String>,
}

/// Flags that take no value.
const SWITCHES: &[&str] = &[
    "yes",
    "force",
    "own",
    "reproject",
    "strict",
    "dry-run",
    "quiet",
    "paced",
    "cancel",
    "json",
    "retry-parked",
    "no-open",
];

pub(crate) fn parse(args: &[String]) -> Option<Args> {
    let mut parsed = Args {
        flags: Vec::new(),
        rest: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].strip_prefix("--") {
            Some(name) if SWITCHES.contains(&name) => {
                parsed.flags.push((name.to_string(), String::new()))
            }
            Some(name) => {
                parsed
                    .flags
                    .push((name.to_string(), args.get(i + 1)?.clone()));
                i += 1;
            }
            None => parsed.rest.push(args[i].clone()),
        }
        i += 1;
    }
    Some(parsed)
}

impl Args {
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == name)
    }
}

pub(crate) fn fail(message: &str) -> i32 {
    eprintln!("quipu: {message}");
    1
}

pub(crate) fn open_space(args: &Args) -> Result<PathBuf, i32> {
    let name = args
        .get("space")
        .ok_or_else(|| fail("--space <name> is required; there is no default space"))?;
    space::open(name).ok_or_else(|| {
        fail(&format!(
            "no space named {name:?}; create it with: quipu init --space {name}"
        ))
    })
}

pub fn add(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    if ["kind", "title", "what"].iter().any(|f| !args.has(f)) {
        return fail("--kind, --title and --what are required");
    }
    let machine = match space::read_config(&dir) {
        Ok(config) if config.machine_id != 0 => config.machine_id,
        Ok(_) => return fail("the space's config has no machine_id"),
        Err(e) => return fail(&format!("the space's config cannot be read: {e}")),
    };
    let mut store = match Index::open(&dir) {
        Ok(store) => store,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    // Housekeeping is best effort: the index is correct without it.
    let _ = store.maintain();
    let version = match by_hand(&args, &mut store, machine) {
        Ok(version) => version,
        Err(e) => return fail(&format!("cannot read the record: {e}")),
    };
    let id = version.id;
    match log::append(&dir, machine, &[version]) {
        Ok(_) => {
            println!("{}", id_hex(id));
            0
        }
        Err(e) => fail(&format!("cannot write the record: {e}")),
    }
}

/// The record that the flags of `quipu add` describe.
fn by_hand(args: &Args, store: &mut Index, machine: u64) -> std::io::Result<Version> {
    // Every door into the log goes through the redactor (DESIGN.md §2.3).
    let clean = |text: Option<&str>| redact::redact(text.unwrap_or(""));
    let project = args.get("project").unwrap_or("").to_lowercase();
    let topic_key = args.get("topic").unwrap_or("").to_lowercase();
    // Under a topic key this replaces the record that is there, knowingly.
    // What that one replaced stays replaced.
    let (id, closed, old) = if topic_key.is_empty() {
        (record::random_id(), Vec::new(), None)
    } else {
        store.ask(|store| {
            let (id, closed) = store.topic(&project, &topic_key)?;
            Ok((id, closed, store.by_prefix(&id_hex(id))?))
        })?
    };
    let based_on = old.as_ref().map(Version::identity);
    let live = old.filter(|old| !old.deleted);
    let supersedes = live.map_or(closed, |old| old.supersedes);
    Ok(Version {
        id,
        based_on,
        hlc: store.next_hlc(time::now_ms(), based_on),
        machine,
        kind: args.get("kind").unwrap_or("").to_lowercase(),
        origin: BY_HAND.to_string(),
        project,
        title: clean(args.get("title")),
        what: clean(args.get("what")),
        why: clean(args.get("why")),
        place: clean(args.get("where")),
        topic_key,
        supersedes,
        ..Version::default()
    })
}

/// An origin as a person is told it. The stored word for a record written
/// with `quipu add` is `agent`; everywhere a person reads, it is "by hand".
fn origin_label(origin: &str) -> &str {
    if origin == BY_HAND { "by hand" } else { origin }
}

pub fn search(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let text = args.rest.join(" ");
    if text.trim().is_empty() {
        return fail("nothing to search for");
    }
    let mut store = match Index::open(&dir) {
        Ok(store) => store,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    // Housekeeping is best effort: the index is correct without it.
    let _ = store.maintain();
    let project = args.get("project").map(str::to_lowercase);
    let query = Query {
        without: None,
        text: &text,
        project: project.as_deref(),
        kind: args.get("kind"),
        strict: args.has("strict"),
        limit: match args.get("limit").map(|n| n.parse()) {
            None => 0,
            Some(Ok(limit)) => limit,
            Some(Err(_)) => return fail("--limit takes a number"),
        },
        now_ms: time::now_ms(),
    };
    let allowed = match crate::allowed::Allowed::here(&dir) {
        Ok(allowed) => allowed,
        Err(why) => return fail(&why),
    };
    let hits = match store.ask(|store| allowed.search(store, &query)) {
        Ok(hits) => hits,
        Err(e) => return fail(&format!("cannot search: {e}")),
    };
    if store.damaged > 0 {
        eprintln!(
            "quipu: {} damaged log segment(s) were read only in part",
            store.damaged
        );
    }
    if args.has("json") {
        let views: Vec<crate::view::View> = hits
            .iter()
            .map(|h| crate::view::View {
                record: &h.record,
                found_by: Some(h.stage.label()),
                replaced_by: h.superseded_by,
            })
            .collect();
        println!(
            "{}",
            crate::json::to_string(&crate::view::search_json(&text, query.project, &views))
        );
        return 0;
    }
    if hits.is_empty() {
        println!(
            "nothing found for {text:?}{}",
            if query.strict {
                " (strict: all words must match)"
            } else {
                ""
            }
        );
        return 0;
    }
    for (n, hit) in hits.iter().enumerate() {
        let r = &hit.record;
        let date = time::local_day(r.hlc / 1000);
        let project = if r.project.is_empty() {
            "no project"
        } else {
            &r.project
        };
        println!(
            "[{}] #{} ({}) {}{} — {date}, {project}, {}, found by: {}",
            n + 1,
            short_id(r.id),
            r.kind,
            r.title,
            crate::context::temporary_mark(r),
            origin_label(&r.origin),
            hit.stage.label()
        );
        if let Some(newer) = hit.superseded_by {
            println!("    superseded by #{}", short_id(newer));
        }
        let body = r.body();
        let preview: String = body.chars().take(300).collect();
        if !preview.is_empty() {
            let marker = if body.chars().count() > 300 {
                " … [preview]"
            } else {
                ""
            };
            println!("    {}{marker}", preview.replace('\n', " "));
        }
    }
    0
}

pub fn get(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let Some(wanted) = args.rest.first() else {
        return fail("which record? give an id or the start of one");
    };
    let mut store = match Index::open(&dir) {
        Ok(store) => store,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    // Housekeeping is best effort: the index is correct without it.
    let _ = store.maintain();
    let allowed = match crate::allowed::Allowed::here(&dir) {
        Ok(allowed) => allowed,
        Err(why) => return fail(&why),
    };
    let r = match store.ask(|store| allowed.by_prefix(store, wanted)) {
        Ok(Some(r)) => r,
        Ok(None) => return no_record(wanted),
        Err(e) => return fail(&format!("cannot read the record: {e}")),
    };
    if args.has("json") {
        let replaced_by = store
            .superseded()
            .ok()
            .and_then(|map| map.get(&r.id).copied());
        println!(
            "{}",
            crate::json::to_string(
                &crate::view::View {
                    record: &r,
                    found_by: None,
                    replaced_by
                }
                .json()
            )
        );
        return 0;
    }
    println!(
        "#{} ({}) {}{}",
        id_hex(r.id),
        r.kind,
        r.title,
        crate::context::temporary_mark(&r)
    );
    println!(
        "{}, {}, {}{}",
        time::iso_local(r.hlc / 1000),
        if r.project.is_empty() {
            "no project"
        } else {
            &r.project
        },
        origin_label(&r.origin),
        if r.deleted { ", DELETED" } else { "" }
    );
    for (label, text) in [
        ("What", &r.what),
        ("Why", &r.why),
        ("Where", &r.place),
        ("Learned", &r.learned),
        ("Topic", &r.topic_key),
        ("Ends when", &r.ends_when),
    ] {
        if !text.is_empty() {
            println!("{label}: {text}");
        }
    }
    if !r.keywords.is_empty() {
        println!("Keywords: {}", r.keywords.join(", "));
    }
    0
}

/// `quipu reindex --space <name>`: drops the derived index; it is rebuilt
/// from the log on the next use.
pub fn reindex(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let removed = match crate::index::clear(&dir) {
        Ok(n) => n,
        Err(e) => return fail(&format!("cannot remove the index: {e}")),
    };
    match Index::open(&dir).and_then(|mut index| index.maintain().map(|()| index.shape())) {
        Ok((runs, tail)) => {
            println!(
                "removed {removed} index file(s); rebuilt: {runs} on disk, {tail} log segment(s) still read directly"
            );
            0
        }
        Err(e) => fail(&format!("cannot rebuild the index: {e}")),
    }
}

/// The space's state, with configuration problems printed.
fn health_of(dir: &std::path::Path) -> crate::drain::Health {
    let health = crate::drain::Health::of(dir);
    for problem in &health.problems {
        eprintln!("quipu: {problem}");
    }
    health
}

/// `quipu drain --space <name> [--dry-run]`: compress what is in the spool.
pub fn drain(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    if args.has("retry-parked") {
        match crate::drain::waiting::unpark(&dir) {
            Ok(count) => println!("{count} parked session(s) put back in the queue"),
            Err(e) => return fail(&format!("cannot read the parked sessions: {e}")),
        }
    }
    let health = health_of(&dir);
    let chain = &health.chain;
    let mut opts = match health.options(&dir, args.has("dry-run"), time::now_secs()) {
        Ok(opts) => opts,
        Err(why) => return fail(why),
    };
    opts.pace.waits = args.has("paced");
    // A dry run writes nothing and so needs no lock.
    let outcome = if opts.dry_run {
        crate::drain::drain(&opts, chain).map(Some)
    } else {
        crate::drain::run_locked(&opts, chain)
    };
    let report = match outcome {
        Ok(Some(report)) => report,
        Ok(None) => {
            if !args.has("quiet") {
                println!("another drain of this space is running; nothing to do");
            }
            return 0;
        }
        Err(e) => return fail(&format!("drain failed: {e}")),
    };
    // What was just written goes to the other machines.
    if report.records > 0 && !opts.dry_run {
        crate::sync::start_detached(&dir, args.get("space").unwrap_or(""));
    }
    if args.has("quiet") {
        if let Ok(mut index) = Index::open(&dir) {
            let _ = index.maintain();
        }
        return i32::from(report.no_model.is_some());
    }
    // Index what was written; best effort.
    if let Ok(mut index) = Index::open(&dir) {
        let _ = index.maintain();
    }
    println!(
        "{}{} session(s), {} model call(s), {} record(s), {} dropped, {} sent back, {} parked",
        if opts.dry_run { "dry run: " } else { "" },
        report.sessions,
        report.calls,
        report.records,
        report.dropped,
        report.failed,
        report.parked
    );
    for r in &report.preview {
        println!(
            "  [{}] {} — {}",
            r.kind,
            r.title,
            r.what
                .chars()
                .take(160)
                .collect::<String>()
                .replace('\n', " ")
        );
    }
    match report.no_model {
        Some(why) if chain.rest(opts.now).is_some() => {
            println!("the rest waits for the limit of the models: {why}");
            0
        }
        Some(why) => {
            eprintln!("quipu: no model could answer; the events stay queued ({why})");
            1
        }
        None => 0,
    }
}

/// `quipu probe --space <name>`: one tiny request to every backend.
pub fn probe(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let health = health_of(&dir);
    let chain = health.chain;
    if chain.is_empty() {
        if let Some(line) = health.writer.status() {
            return fail(&format!("nothing to probe: writer = {line}"));
        }
        return fail(
            "no usable backend in this space's config (add lines like: backend = claude <model>)",
        );
    }
    let mut failed = 0;
    for (name, result) in chain.probe(&|reply| crate::prompt::parse(reply, false, 0).map(|_| ())) {
        match result {
            Ok(call) => println!(
                "{name}: ok, {} ms, {} tokens in ({} from cache), {} out",
                call.ms, call.input_tokens, call.cached_tokens, call.output_tokens
            ),
            Err(why) => {
                println!("{name}: FAILED — {why}");
                failed += 1;
            }
        }
    }
    // The second opinion too, with one real question about a sample record.
    if let Ok(config) = crate::space::read_config(&dir)
        && !config.second_opinion.trim().is_empty()
    {
        let started = std::time::Instant::now();
        let sample = record::Version {
            kind: "config".into(),
            title: "The staging server listens on port 8443".into(),
            what: "It was moved there when the proxy changed, and the deploy script now reads the port from the environment.".into(),
            ..record::Version::default()
        };
        match crate::worth::from_config(&config.second_opinion, &dir) {
            Ok(Some(judge)) => match judge.try_doubts(&sample) {
                Ok((doubted, opinion)) => println!(
                    "second opinion {}: ok, {} ms, {} tokens in, useful {:.2} ({})",
                    judge.name,
                    started.elapsed().as_millis(),
                    opinion.input_tokens,
                    opinion.useful,
                    if doubted {
                        "would be doubted"
                    } else {
                        "would be kept"
                    }
                ),
                Err(why) => {
                    println!("second opinion {}: FAILED — {why}", judge.name);
                    failed += 1;
                }
            },
            Ok(None) => {}
            Err(why) => {
                println!("second opinion: FAILED — {why}");
                failed += 1;
            }
        }
    }
    i32::from(failed > 0)
}

/// `quipu status --space <name>`: is memory being written, and is anything
/// stuck? Health is records written, not "a process is up".
pub fn status(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let now = time::now_secs();
    let health = health_of(&dir);
    let (waiting, parked, chain) = (health.waiting, health.parked, &health.chain);
    println!("capture: {waiting} event(s) waiting in the spool, {parked} session(s) parked");
    if let Some(line) = crate::old_sessions::status(&dir) {
        println!("{line}");
    }
    for line in crate::pace::Queue::of(&dir, &health, now).lines(now) {
        println!("{line}");
    }
    if health.pace.minutes > 0 {
        println!(
            "pace: a round every {} min; the end of a session, a compaction and `quipu drain` do not wait",
            health.pace.minutes
        );
    }
    let config = space::read_config(&dir).ok();
    if let Some(line) = config
        .as_ref()
        .and_then(crate::helper_commands::status_line)
    {
        println!("{line}");
    }
    // Recent sessions the agents wrote but the space never got, or got in
    // part; nothing when all of them arrived whole.
    for line in crate::coverage::lines(&dir, args.get("space").unwrap_or("")) {
        println!("{line}");
    }

    let roots = crate::agents::Roots {
        home: crate::agents::user_home(),
        use_cli: false,
        claude_dir: None,
    };
    for (id, name, _) in crate::agents::AGENTS {
        if let Some(outdated) = crate::outdated::of(id, &roots) {
            println!(
                "agents: {name}: {}; run `{}`",
                outdated.says(),
                outdated.repair(args.get("space").unwrap_or(""))
            );
        }
    }
    if let Some(line) = crate::arrival::status_line(&dir) {
        println!("{line}");
    }

    for line in closed_lines(&crate::hook::closed(&dir)) {
        println!("{line}");
    }
    if let Some(line) = crate::import::translate::status_line(&dir, args.get("space").unwrap_or(""))
    {
        println!("{line}");
    }
    if let Some(line) = crate::antigravity::status_line(&dir) {
        println!("{line}");
    }
    match crate::erase::status(&dir) {
        Ok(lines) => lines.iter().for_each(|line| println!("{line}")),
        Err(e) => println!("erasing: cannot tell whether an erasure is unfinished: {e}"),
    }
    if let Some(line) = crate::telegram::status_line(&dir) {
        println!("{line}");
    }

    let day = crate::drain::calls_since(&dir, &time::iso_utc(now.saturating_sub(86_400)));
    println!(
        "models, last 24 h: {} call(s), {} input tokens ({} from cache), {} failed round(s)",
        day.calls, day.input_tokens, day.cached_tokens, day.failed
    );
    if let Some(line) = day.unknown_openings() {
        println!("prompts: {line}");
    }
    if let Some(line) = crate::drain::Calls::lost_rules(&dir, now) {
        println!("rules: {line}");
    }
    if let Some(judge) = &health.judge {
        println!(
            "second opinion: {} — {} record(s) judged in the last 24 h, {} doubted",
            judge.name, day.judged, day.doubted
        );
    }
    if let Some(check) = &health.user_check {
        println!("records about you: also checked by {}", check.name);
    }
    for line in permission_lines(&dir) {
        println!("{line}");
    }
    let (searches, followed) = crate::mcp::recall_days(&dir, now, 7)
        .iter()
        .fold((0, 0), |a, d| (a.0 + d.0, a.1 + d.1));
    if searches > 0 {
        println!(
            "recall, last 7 days: {searches} search(es) found something, {followed} were followed by opening a record they found"
        );
    }
    if let Some(line) = health.writer.status() {
        println!("writer: {line}");
    } else if chain.is_empty() {
        println!("models: none configured — capturing, not compressing");
    }
    if health.writer == crate::writer::Writer::Labels
        && let Some(line) = crate::keywords::status_line(&dir)
    {
        println!("{line}");
    }
    for line in chain.status(now) {
        println!("models: {line}");
    }
    if health.writer.needs_model() && chain.has_provider(crate::chain::local::KIND) {
        println!("models: {}", crate::chain::local::LESS_EXACT);
    }
    if let Ok(config) = space::read_config(&dir)
        && let Some(line) = config.start_chars_note()
    {
        println!("{line}");
    }
    match Index::open(&dir) {
        Ok(index) => {
            if let Ok(open) = crate::heads::open(&dir, &index)
                && !open.is_empty()
            {
                println!(
                    "sync: {} record(s) were edited on two machines at once; the later edit is current: {}",
                    open.len(),
                    open.iter()
                        .map(|p| format!("#{}", short_id(p.id)))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
            match index.written_since(now.saturating_sub(86_400) * 1000) {
                Ok(n) => println!("records, last 24 h: {n} written or changed"),
                Err(e) => println!("records, last 24 h: cannot be read — {e}"),
            }
            let (runs, tail) = index.shape();
            println!(
                "store: {runs} index file(s), {tail} log segment(s) not yet indexed, {} damaged",
                index.damaged
            );
        }
        Err(e) => println!("store: cannot be read — {e}"),
    }
    i32::from(health.stuck())
}

/// What `quipu status` says of permissions. Like [`closed_lines`] it names
/// no command: agents read this too.
fn permission_lines(dir: &std::path::Path) -> Vec<String> {
    use crate::permission::State;
    let listed = match Index::open(dir).and_then(|i| crate::permission::list(dir, &i)) {
        Ok(listed) => listed,
        Err(e) => return vec![format!("permissions: cannot be read — {e}")],
    };
    let mut out = Vec::new();
    for (state, says) in [
        (
            State::Waiting,
            "wait for the owner's yes or no on the page of `quipu ui` and are NOT in force",
        ),
        (
            State::InForce,
            "are in force though the owner was never asked; the page of `quipu ui` asks",
        ),
    ] {
        let count = listed.count(state);
        if count == 0 {
            continue;
        }
        out.push(format!("permissions: {count} {says}"));
        let of_state = listed.permissions.iter().filter(|p| p.state == state);
        out.extend(of_state.take(PERMISSIONS_SHOWN).map(|p| {
            let (id, title) = (short_id(p.id), crate::view::inert(&p.record.title));
            format!("permissions:   #{id} {title}")
        }));
        if count > PERMISSIONS_SHOWN {
            out.push(format!(
                "permissions:   and {} more",
                count - PERMISSIONS_SHOWN
            ));
        }
    }
    if listed.damaged > 0 {
        out.push(format!(
            "permissions: {} file(s) cannot be read, in state/permissions",
            listed.damaged
        ));
    }
    out
}

/// `quipu permissions --space <name> [<id>]`: lists what agents may do
/// without asking, or takes the owner's answer to one. Like `reopen` it asks
/// at a terminal and takes no answer from a flag or a pipe.
pub fn permissions(args: &[String]) -> i32 {
    use std::io::IsTerminal;
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let index = match Index::open(&dir) {
        Ok(index) => index,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    let listed = match crate::permission::list(&dir, &index) {
        Ok(listed) => listed,
        Err(e) => return fail(&format!("cannot read the permissions: {e}")),
    };
    let Some(wanted) = args.rest.first() else {
        for p in &listed.permissions {
            let title = crate::view::inert(&p.record.title);
            println!("#{} {}: {title}", short_id(p.id), p.state.name());
        }
        println!("{} permission(s)", listed.permissions.len());
        if listed.damaged > 0 {
            println!("{} file(s) cannot be read", listed.damaged);
        }
        return 0;
    };
    let wanted = wanted.trim_start_matches('#').to_lowercase();
    let mut found = listed
        .permissions
        .iter()
        .filter(|p| wanted.len() >= 6 && crate::record::id_hex(p.id).starts_with(&wanted));
    let (Some(found), None) = (found.next(), found.next()) else {
        return fail(&format!("no single permission matches {wanted:?}"));
    };
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        return fail("this is for the owner of the memory, by hand: run it in a terminal");
    }
    println!("{}", crate::view::inert(&found.record.title));
    let words = crate::permission::words(&found.record);
    println!("{}", crate::view::inert(&words));
    match crate::permission::replaces(&index, &found.record) {
        Ok(titles) => {
            for title in titles {
                println!("It replaces: {}", crate::view::inert(&title));
            }
        }
        Err(e) => return fail(&format!("cannot read what it replaces: {e}")),
    }
    let project = &found.record.project;
    let place = if project == crate::record::USER_SCOPE {
        "in every project".to_string()
    } else {
        format!("as a record of {}", crate::view::inert(project))
    };
    println!("With a yes every agent reads this {place}. Type `yes` or `no`:");
    let mut answer = String::new();
    let read = std::io::stdin().read_line(&mut answer);
    let yes = match (read, answer.trim()) {
        (Ok(_), "yes") => true,
        (Ok(_), "no") => false,
        _ => {
            println!("Nothing changed.");
            return 1;
        }
    };
    match crate::permission::answer(&dir, found.id, yes, time::now_secs()) {
        Ok(_) => {
            println!("{}", if yes { "In force." } else { "Refused." });
            crate::sync::start_detached(&dir, args.get("space").unwrap_or(""));
            0
        }
        Err(why) => fail(&why),
    }
}

/// Permissions of one state that `quipu status` names; the rest are counted.
const PERMISSIONS_SHOWN: usize = 5;
/// Closed sessions `quipu status` names; the rest are counted.
const CLOSED_SHOWN: usize = 10;

/// What `quipu status` says of the sessions the fence has closed. It does not
/// name the command that opens one: agents read this too.
fn closed_lines(closed: &[crate::hook::Closed]) -> Vec<String> {
    if closed.is_empty() {
        return Vec::new();
    }
    let mut out = vec![format!(
        "closed: {} session(s) get nothing from this memory and are not recorded; a new session does. \
         Opening one again is the owner's decision, on the Security page of `quipu ui`",
        closed.len()
    )];
    for c in closed.iter().take(CLOSED_SHOWN) {
        out.push(format!(
            "closed: {} since {} — {}",
            c.session,
            time::iso_local(c.at),
            why_closed(&c.why)
        ));
    }
    if closed.len() > CLOSED_SHOWN {
        out.push(format!("closed: and {} older", closed.len() - CLOSED_SHOWN));
    }
    out
}

fn why_closed(why: &crate::hook::Why) -> String {
    use crate::hook::Why;
    match why {
        Why::Refused(rule) => format!("it touched what the space refuses: {rule}"),
        Why::Unknown => "closed by a version before 0.2.5, which did not keep the reason: a \
                         refused folder, or a check that ran out of time"
            .to_string(),
        Why::Checking => "a call is still being checked; it opens by itself if clean".to_string(),
        Why::Unfinished => {
            "a call could not be checked: the check was ended or the disk did not answer"
                .to_string()
        }
    }
}

/// `quipu reopen --space <name> <session>`: takes the fence's mark off one
/// session. Only at a terminal, and the owner types the word: an agent whose
/// session was closed must not open it for itself.
pub fn reopen(args: &[String]) -> i32 {
    use std::io::IsTerminal;
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let Some(wanted) = args.rest.first().filter(|w| w.len() >= 6) else {
        return fail("which session? give its id, or at least 6 characters of its start");
    };
    let closed = crate::hook::closed(&dir);
    let mut found = closed
        .iter()
        .filter(|c| c.session.starts_with(wanted.as_str()));
    let (Some(session), None) = (found.next(), found.next()) else {
        return fail(&format!("no single closed session matches {wanted:?}"));
    };
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        return fail("this is for the owner of the memory, by hand: run it in a terminal");
    }
    println!(
        "{} was closed {}: {}.",
        session.session,
        time::iso_local(session.at),
        why_closed(&session.why)
    );
    println!(
        "Opened, it reads this memory again and what it does from now on is recorded, also what it \
         still knows from a refused folder. What it did while closed is not taken in."
    );
    println!("Type `open` to open it:");
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() || answer.trim() != "open" {
        println!("Left closed.");
        return 1;
    }
    match crate::hook::reopen(&dir, &session.session) {
        Ok(()) => {
            println!("Opened.");
            0
        }
        Err(e) => fail(&format!("cannot take the mark off: {e}")),
    }
}

/// The one record an id or the start of one names, or the failure to print.
/// Also for one that is refused: that it is there is not told either.
fn no_record(wanted: &str) -> i32 {
    fail(&format!("no single record matches {wanted:?}"))
}

fn one_record(index: &Index, wanted: &str) -> Result<Version, i32> {
    match index.by_prefix(wanted) {
        Ok(Some(record)) => Ok(record),
        Ok(None) => Err(no_record(wanted)),
        Err(e) => Err(fail(&format!("cannot read the record: {e}"))),
    }
}

/// `quipu history --space <name> <id>`: every version of a record the log
/// holds, newest first, with what names each for `quipu restore`.
pub fn history(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let Some(wanted) = args.rest.first() else {
        return fail("which record? give an id or the start of one");
    };
    let index = match Index::open(&dir) {
        Ok(index) => index,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    let allowed = match crate::allowed::Allowed::here(&dir) {
        Ok(allowed) => allowed,
        Err(why) => return fail(&why),
    };
    let head = match one_record(&index, wanted) {
        Ok(head) if allowed.project(&head.project) => head,
        Ok(_) => return no_record(wanted),
        Err(code) => return code,
    };
    let versions = match log::history(&dir, head.id) {
        Ok(versions) => versions,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    let machine = space::read_config(&dir).map_or(0, |c| c.machine_id);
    println!(
        "#{} ({}) — {} version(s)",
        id_hex(head.id),
        head.kind,
        versions.len()
    );
    for v in &versions {
        println!(
            "{}  {}  {}{}{}  {}",
            v.hlc,
            time::iso_local(v.hlc / 1000),
            if v.machine == machine {
                "this machine".to_string()
            } else {
                format!("machine {:.4}", format!("{:016x}", v.machine))
            },
            if v.identity() == head.identity() {
                ", current"
            } else {
                ""
            },
            if v.deleted { ", deleted" } else { "" },
            v.title
        );
    }
    if crate::heads::open(&dir, &index).is_ok_and(|open| open.iter().any(|p| p.id == head.id)) {
        println!(
            "Two of these were written without knowledge of each other. The later one is current; to make another current: quipu restore --space {} {} --version <number>",
            args.get("space").unwrap_or(""),
            short_id(head.id)
        );
    }
    0
}

/// `quipu restore --space <name> <id> [--version <number>]`: makes an
/// earlier version current again, as a new version. Nothing is removed.
pub fn restore(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let Some(wanted) = args.rest.first() else {
        return fail("which record? give an id or the start of one");
    };
    let hlc = match args.get("version").map(str::parse::<u64>) {
        None => None,
        Some(Ok(hlc)) => Some(hlc),
        Some(Err(_)) => return fail("--version takes the number quipu history prints first"),
    };
    let head = match Index::open(&dir) {
        Ok(index) => match one_record(&index, wanted) {
            Ok(head) => head,
            Err(code) => return code,
        },
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    match crate::heads::restore(&dir, head.id, hlc) {
        Ok(restored) => {
            println!("#{} is again: {}", short_id(restored.id), restored.title);
            for id in &restored.supersedes {
                println!("  in place of #{}", short_id(*id));
            }
            crate::sync::start_detached(&dir, args.get("space").unwrap_or(""));
            0
        }
        Err(why) => fail(&why),
    }
}

/// `quipu forget --space <name> <id>`: takes a record out of every answer,
/// on every machine after its next sync. `restore` brings it back.
pub fn forget(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let Some(wanted) = args.rest.first() else {
        return fail("which record? give an id or the start of one");
    };
    let head = match Index::open(&dir) {
        Ok(index) => match one_record(&index, wanted) {
            Ok(head) => head,
            Err(code) => return code,
        },
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    match crate::heads::forget(&dir, head.id) {
        Ok(tomb) => {
            println!(
                "#{} forgotten: {} (quipu restore --space {} {} brings it back)",
                short_id(tomb.id),
                tomb.title,
                args.get("space").unwrap_or(""),
                short_id(tomb.id)
            );
            crate::sync::start_detached(&dir, args.get("space").unwrap_or(""));
            0
        }
        Err(why) => fail(&why),
    }
}

/// The project a person names: a git address, or the key as Quipu writes it
/// (`host/owner/repo`). That of a repository without a remote ends with its
/// folder, on Windows `c:/…`, and is no address.
fn project_key(text: &str) -> Option<String> {
    let bare = text.trim().trim_matches('/');
    let is_key = |text: &str| text.split('/').filter(|p| !p.is_empty()).count() >= 3;
    let local = bare.starts_with(crate::project::LOCAL);
    let address = || crate::project::normalize_remote(text).filter(|_| !local);
    address()
        .or_else(|| (is_key(bare) && (local || !bare.contains(':'))).then(|| bare.to_lowercase()))
}

/// `quipu move --space <name> --project <key> <session|#record>...`: puts the
/// records those sessions wrote without a project, and the records named by
/// id wherever they are, into `key`.
pub fn move_records(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let Some(project) = args.get("project").and_then(project_key) else {
        return fail("--project takes a repository address, as host/owner/repo");
    };
    if args.rest.is_empty() {
        return fail("which sessions or records? give their ids");
    }
    let mut total = 0;
    for id in &args.rest {
        // A record's id is hex (`#3d60030e`); a session's has dashes or a
        // prefix (`e0ec6491-dc07-…`, `ses_…`).
        let bare = id.trim_start_matches('#');
        let record = id.starts_with('#')
            || (bare.len() >= crate::record::MIN_ID_PREFIX
                && bare.len() <= 32
                && bare.chars().all(|c| c.is_ascii_hexdigit()));
        let moved = if record {
            crate::heads::move_record(&dir, bare, &project).map(|_| 1)
        } else {
            crate::heads::move_session(&dir, id, &project).map(|m| m.len())
        };
        match moved {
            Ok(n) => total += n,
            Err(why) => return fail(&why),
        }
    }
    println!("{total} record(s) moved into {project}");
    if total > 0 {
        crate::sync::start_detached(&dir, args.get("space").unwrap_or(""));
    }
    0
}

/// `quipu install|uninstall <agent> --space <name>`: what the page's
/// Install and Uninstall buttons do, from a terminal or an agent's shell.
/// `quipu agents --space <name>` lists the agents and how each stands.
pub fn agent_change(args: &[String], put_in: bool) -> i32 {
    let (agent, rest) = match args.split_first() {
        Some((a, rest)) if !a.starts_with("--") => (a.as_str(), rest),
        _ => return fail("which agent? one of: claude-code, codex, opencode, vibe, antigravity"),
    };
    if !crate::agents::AGENTS.iter().any(|(id, ..)| *id == agent) {
        return fail("unknown agent; one of: claude-code, codex, opencode, vibe, antigravity");
    }
    let Some(args) = parse(rest) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let space = args.get("space").unwrap_or("");
    let roots = crate::agents::Roots {
        home: crate::agents::user_home(),
        use_cli: true,
        claude_dir: None,
    };
    let backups = dir.join("state/agent-backups");
    let done = if put_in {
        match std::env::current_exe() {
            Ok(binary) => crate::agents::install(agent, &roots, &binary, space, &backups),
            Err(e) => Err(e.to_string()),
        }
    } else {
        crate::agents::uninstall(agent, &roots, &backups)
    };
    match done {
        Ok(()) => {
            let what = if put_in { "installed" } else { "uninstalled" };
            println!(
                "{agent}: {what} for the space {space}; changed files are copied to {}",
                backups.display()
            );
            if put_in {
                println!("Start a new {agent} session to pick it up.");
            }
            0
        }
        Err(why) => fail(&why),
    }
}

pub fn agents(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    if let Err(code) = open_space(&args) {
        return code;
    }
    let space = args.get("space").unwrap_or("");
    let roots = crate::agents::Roots {
        home: crate::agents::user_home(),
        use_cli: false,
        claude_dir: None,
    };
    for (id, name, _) in crate::agents::AGENTS {
        let s = crate::agents::standing(id, &roots);
        let state = if let Some(outdated) = crate::outdated::of(id, &roots) {
            format!(
                "outdated: {}; run `{}`",
                outdated.says(),
                outdated.repair(space)
            )
        } else if s.installed() {
            "installed".into()
        } else if s.any() {
            "partly installed".into()
        } else {
            "not installed".into()
        };
        println!("{id:<12} {name:<14} {state}");
    }
    0
}

/// `quipu sync --space <name> [--quiet]`: publish what this machine wrote
/// and take what the others published.
pub fn sync(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    if !args.has("quiet") {
        crate::sync::show_progress(true);
    }
    let report = match crate::sync::cycle(&dir) {
        Ok(Some(report)) => report,
        Ok(None) => {
            if !args.has("quiet") {
                println!("another sync of this space is running; nothing to do");
            }
            return 0;
        }
        Err(why) => return fail(&why),
    };
    // Index what arrived; best effort.
    if report.versions_received > 0
        && let Ok(mut index) = Index::open(&dir)
    {
        let _ = index.maintain();
    }
    for refused in &report.refused {
        eprintln!("quipu: a pack was not taken — {refused}");
    }
    if report.two_heads > 0 {
        eprintln!(
            "quipu: {} record(s) were edited on two machines at once; the later edit is current, both are kept. See: quipu status --space {}",
            report.two_heads,
            args.get("space").unwrap_or("")
        );
    }
    if report.set_aside > 0 {
        eprintln!(
            "quipu: {} version(s) dated more than a day ahead were not applied yet; check the other machine's clock",
            report.set_aside
        );
    }
    if !args.has("quiet") {
        println!(
            "sent {} version(s) in {} pack(s); received {} version(s) in {} pack(s)",
            report.versions_sent,
            report.packs_sent,
            report.versions_received,
            report.packs_received
        );
    }
    i32::from(!report.refused.is_empty())
}

/// `quipu rotate --space <name> --yes`: a new key for the space. It writes
/// everything again under the new key and deletes the packs of the old one
/// from the store, so it asks for `--yes`; the other machines must take the
/// new pairing string afterwards.
pub fn rotate(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    if !args.has("yes") {
        eprintln!(
            "quipu rotate makes a new key for this space, writes everything again under it and deletes the packs sealed with the old key from the store.\nThe other machines stop syncing until each takes the new pairing string (quipu pair show here, quipu pair join there).\nRun it again with --yes to do it."
        );
        return 2;
    }
    match crate::sync::rotate(&dir) {
        Ok(done) => {
            println!(
                "rotated: key {}; {} pack(s) with {} version(s) written, {} old pack(s) deleted.\nNow on each other machine: quipu pair join --space {}, with the string from quipu pair show here.",
                done.epoch,
                done.packs_written,
                done.versions,
                done.old_deleted,
                args.get("space").unwrap_or("<name>")
            );
            if done.left > 0 {
                eprintln!(
                    "quipu: {} pack(s) do not open with the old key and were left in the store; what they hold was not written again",
                    done.left
                );
            }
            0
        }
        Err(why) => fail(&why),
    }
}

/// `quipu store check --space <name>` tries the space's store the way a
/// cycle uses it and prints one line for each step. It takes no keys: a
/// bucket's keys are in the space already.
pub fn store(args: &[String]) -> i32 {
    let (Some("check"), Some(args)) = (
        args.first().map(String::as_str),
        parse(args.get(1..).unwrap_or(&[])),
    ) else {
        return fail("usage: quipu store check --space <name>");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let line = match crate::space::read_config(&dir) {
        Ok(config) => config.sync,
        Err(e) => return fail(&format!("the space's config cannot be read: {e}")),
    };
    let remote = match crate::sync::remote(&dir, &line) {
        Ok(Some(remote)) => remote,
        Ok(None) => return fail("this space has no store"),
        Err(why) => return fail(&why),
    };
    let space_id = crate::sync::Keys::load(&dir)
        .ok()
        .flatten()
        .map_or("0".repeat(32), |keys| keys.space_hex());
    let check = crate::bucket::check(&*remote, &space_id);
    for line in &check.lines {
        println!("{} {}", if line.ok { "ok  " } else { "FAIL" }, line.detail);
    }
    i32::from(!check.passed())
}

/// `quipu pair show --space <name>` prints the string that lets another
/// machine join the space; `quipu pair join --space <name>` reads one from
/// stdin. The string is the key: it is printed only when asked for.
pub fn pair(args: &[String]) -> i32 {
    let (Some(action), Some(args)) = (args.first(), parse(args.get(1..).unwrap_or(&[]))) else {
        return fail("usage: quipu pair show|join --space <name>");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    match action.as_str() {
        "show" => match crate::sync::pair_show(&dir) {
            Ok(string) => {
                eprintln!(
                    "quipu: this string is the key to the whole space. Anyone who has it can read this memory.\nMove it through your password manager, not a chat. On the other machine: quipu pair join --space {}",
                    args.get("space").unwrap_or("")
                );
                println!("{string}");
                0
            }
            Err(why) => fail(&why),
        },
        "join" => match join_pairing(&dir) {
            Ok(()) => {
                println!(
                    "joined; now: quipu sync --space {}",
                    args.get("space").unwrap_or("")
                );
                0
            }
            Err(why) => fail(&why),
        },
        _ => fail("usage: quipu pair show|join --space <name>"),
    }
}

/// `quipu setup --space <name>`: prints what to add to an agent's settings
/// to connect it. It changes nothing itself.
pub fn setup(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let name = args.get("space").unwrap_or("");
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "quipu".to_string());
    let quoted = crate::json::to_string(&crate::json::Value::Str(exe.clone()));
    let quoted = quoted.trim_matches('"');
    let hook = |event: &str, matcher: &str, command: &str, sync: bool| {
        let matcher = if matcher.is_empty() {
            String::new()
        } else {
            format!("\"matcher\": \"{matcher}\", ")
        };
        let mode = if sync {
            "\"timeout\": 5"
        } else {
            "\"async\": true, \"timeout\": 5"
        };
        format!(
            "    \"{event}\": [{{ {matcher}\"hooks\": [{{ \"type\": \"command\", \"command\": \"{quoted} {command} --space {name}\", {mode} }}] }}]"
        )
    };
    println!("Space: {}\n", dir.display());
    println!(
        "1. Claude Code — add to the \"hooks\" object of its settings.json (~/.claude/settings.json, or the settings of the instance this space belongs to):\n"
    );
    println!("{{\n  \"hooks\": {{");
    for event in ["PostToolUse", "PostToolUseFailure"] {
        println!(
            "{},",
            hook(event, crate::agents::TOOLS, "hook claude", false)
        );
    }
    println!("{},", hook("UserPromptSubmit", "", "hook claude", false));
    println!("{},", hook("Stop", "", "hook claude", false));
    // Other ways a turn ends: an API error, Esc (Claude Code 2.1 and later).
    println!("{},", hook("StopFailure", "", "hook claude", false));
    println!("{},", hook("Interrupt", "", "hook claude", false));
    println!("{}", hook("SessionStart", "", "context", true));
    println!("  }}\n}}\n");
    println!("2. The memory's read tools, as an MCP server:\n");
    println!("   claude mcp add --scope user quipu -- {exe} mcp --space {name}\n");
    println!(
        "3. A model to write the records — add one or more lines to {}, main first:\n",
        dir.join(space::CONFIG_FILE).display()
    );
    println!("   backend = ollama deepseek-v4.1-flash");
    println!("   backend = codex gpt-6.1-terra low hourly=20\n");
    println!(
        "4. Its secret, where a drain started by a hook can find it — a file only you can read:\n"
    );
    println!(
        "   {}   (lines NAME=value: OLLAMA_API_KEY, QUIPU_CLAUDE_TOKEN; chmod 600)\n",
        dir.join(crate::chain::CREDENTIALS_FILE).display()
    );
    println!(
        "Then check: quipu probe --space {name}   and, after a session:   quipu status --space {name}"
    );
    0
}

/// Reads the pairing string from the terminal or a pipe and joins with it.
/// On a terminal it says what it waits for: it used to sit silent.
fn join_pairing(dir: &std::path::Path) -> Result<(), String> {
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        eprintln!("Paste the pairing string and press Enter:");
    }
    crate::sync::pair_join(dir, &mut std::io::stdin().lock())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_project_is_named_by_its_address_or_its_key() {
        for (text, key) in [
            ("git@github.com:Acme/App.git", Some("github.com/acme/app")),
            ("github.com/Acme/App", Some("github.com/acme/app")),
            (
                "local/00ab/C:/Users/me/App",
                Some("local/00ab/c:/users/me/app"),
            ),
            ("local/00ab/users/me/app/", Some("local/00ab/users/me/app")),
            ("c:/users/me/app", None),
            ("app", None),
        ] {
            assert_eq!(super::project_key(text).as_deref(), key, "{text}");
        }
    }

    #[test]
    fn a_switch_never_takes_the_next_flag_as_its_value() {
        let words: Vec<String> = ["x.json", "--force", "--map", "m.txt", "--dry-run"]
            .map(String::from)
            .to_vec();
        let args = super::parse(&words).unwrap();
        assert!(args.has("force") && args.has("dry-run"));
        assert_eq!(args.get("map"), Some("m.txt"));
        assert_eq!(args.rest, ["x.json"]);
    }

    #[test]
    fn a_record_revised_by_hand_keeps_what_it_replaced() {
        let dir = crate::newfile::scratch("cli-add");
        let words = ["--topic", "store", "--title", "Files"].map(String::from);
        let args = super::parse(&words).unwrap();
        let open = || crate::index::Index::open(&dir).unwrap();
        let revised = || super::by_hand(&args, &mut open(), 1).unwrap();
        let write = |version: &super::Version| {
            crate::log::append(&dir, 1, std::slice::from_ref(version)).unwrap();
        };
        let first = super::Version {
            supersedes: vec![9],
            ..revised()
        };
        write(&first);
        let second = revised();
        assert_eq!((second.id, &second.supersedes), (first.id, &vec![9]));

        // Replaced by another record, the topic goes on beside that one.
        write(&super::Version {
            id: 10,
            supersedes: vec![first.id],
            ..first.clone()
        });
        for id in [11, 12] {
            write(&super::Version {
                id,
                ..Default::default()
            });
        }
        open().maintain().unwrap();
        crate::index::damage_runs(&dir);
        let third = revised();
        assert_ne!(third.id, first.id, "also from a damaged index");
        assert_eq!(third.supersedes, [first.id]);
        write(&third);
        assert_eq!(revised().id, third.id);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
