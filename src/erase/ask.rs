//! `quipu erase`: shows what would go and asks the person at the terminal.

use std::io::IsTerminal;

use super::*;
use crate::clean::one_line;
use crate::cli::{fail, open_space, parse};
use crate::record::short_id;

/// The records of a list, all of them: what is not shown cannot be agreed to.
pub(super) fn lines(found: &[Found]) -> Vec<String> {
    let one = |f: &Found| {
        // A title may hold what a terminal would obey.
        let mut title = one_line(&f.record.title);
        title.retain(|c| !c.is_control());
        format!(
            "  #{} [{}] {title} ({} version(s))",
            short_id(f.record.id),
            one_line(&f.record.kind),
            f.versions
        )
    };
    found.iter().map(one).collect()
}

fn list(head: &str, found: &[Found]) {
    if !found.is_empty() {
        println!("\n{head}\n{}", lines(found).join("\n"));
    }
}

fn read_line(question: &str) -> Option<String> {
    println!("{question}");
    let mut answer = String::new();
    io::stdin().read_line(&mut answer).ok()?;
    Some(answer.trim().to_string())
}

/// `quipu erase --space <name> <id> [--keep <id>,<id>]`. Only at a terminal:
/// an agent must not erase the memory it works with.
pub fn command(args: &[String]) -> i32 {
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
    if !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        return fail("this is for the owner of the memory, by hand: run it in a terminal");
    }
    let mut index = match Index::open(&dir) {
        Ok(index) => index,
        Err(e) => return fail(&format!("cannot read the log: {e}")),
    };
    let mut one = |wanted: &str| {
        let wanted = wanted.trim().trim_start_matches('#');
        match index.ask(|index| index.by_prefix(wanted)) {
            Ok(Some(record)) => Ok(record.id),
            Ok(None) => Err(fail(&format!("no single record matches {wanted:?}"))),
            Err(e) => Err(fail(&format!("cannot read the record: {e}"))),
        }
    };
    let mut request = Request::default();
    match one(wanted) {
        Ok(id) => request.id = id,
        Err(code) => return code,
    }
    for id in args.get("keep").unwrap_or("").split(',') {
        if id.trim().is_empty() {
            continue;
        }
        match one(id) {
            Ok(id) => request.keep.insert(id),
            Err(code) => return code,
        };
    }
    // Asked for here and not a flag: a password would stay in the shell's
    // history.
    let Some(phrase) = read_line(
        "A word or phrase that must go wherever it is, such as a leaked password (Enter for none):",
    ) else {
        return 1;
    };
    request.phrase = phrase;
    let plan = match plan(&dir, &request) {
        Ok(plan) => plan,
        Err(why) => return fail(&why),
    };
    list(
        "Erased for good, here, in the shared store and on the other machines:",
        &plan.records,
    );
    println!("  {} stored event(s)", plan.events.len());
    for file in &plan.files {
        println!("  {file}");
    }
    list("These hold the same text and stay:", &plan.beside);
    list(
        "Of the same session; they may say the same in other words, and stay:",
        &plan.session,
    );
    println!("\nTo leave a record out: --keep <id>,<id>. {OUT_OF_REACH}");
    if read_line("\nThis cannot be undone. Type `erase` to erase:").as_deref() != Some("erase") {
        println!("Nothing was erased.");
        return 1;
    }
    match run(&dir, &request, &plan.seen) {
        Ok(done) => {
            println!(
                "Erased: {} record(s), {} stored event(s), {} other file(s).",
                done.records.len(),
                done.events.len(),
                done.files.len()
            );
            sync::start_detached(&dir, args.get("space").unwrap_or(""));
            0
        }
        Err(why) => fail(&why),
    }
}
