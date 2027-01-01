//! Quipu memory. See README.md and docs/DESIGN.md.

mod access;
mod agent_eval;
mod agents;
mod allowed;
mod answer;
mod antigravity;
mod arrival;
mod attacks;
mod bucket;
mod capture;
mod chain;
mod clean;
mod cli;
mod context;
mod coverage;
mod drain;
mod erase;
mod eval;
mod explorer;
mod freeze;
mod grounding;
mod harness;
mod heads;
mod helper_commands;
mod hook;
mod import;
mod index;
mod json;
mod kept_answer;
mod keywords;
mod language;
mod limit;
mod log;
mod lookup;
mod mcp;
mod newfile;
mod note;
mod old_sessions;
mod opencode;
mod outdated;
mod pace;
mod permission;
mod project;
mod prompt;
mod quality;
mod questions;
mod readonly;
mod receipt;
mod record;
mod redact;
mod remind;
mod run;
mod seal;
mod search;
mod space;
mod spool;
mod start_block;
mod stats;
mod store;
mod stress;
mod sync;
mod telegram;
mod temporary_eval;
mod time;
mod trust;
mod ui;
mod view;
mod worth;
mod writer;

const USAGE: &str = "\
usage: quipu <command>

  init --space <name>              create a space
  hook <claude|codex|opencode|vibe|antigravity> --space <name>
                                   capture one hook payload from stdin
  remind claude|codex --space <name>  UserPromptSubmit hook: a hint to search the memory, only
                                   with `remind = on` in the space's config (an experiment)
  add --space <name> --kind <kind> --title <text> --what <text>
      [--why <text>] [--where <text>] [--project <key>] [--topic <family/name>]
                                   write one record by hand (redacted like any other)
  search --space <name> [--project <key>] [--strict] [--limit N] [--json] <query>
                                   search records; says how each hit was found
  get --space <name> [--json] <id> print one record in full
  session --space <name> [--limit N] [--cursor C] [--json] <session-id>
                                   the records of one session, oldest first
  history --space <name> <id>      every version of a record, newest first
  restore --space <name> <id> [--version <number>]
                                   make an earlier version current again; nothing is removed
  forget --space <name> <id>       take a record out of every answer, on every machine;
                                   restore brings it back
  erase --space <name> <id> [--keep <id>,<id>]
                                   remove a record's text for good, with the exchanges, summaries
                                   and stored events that hold it, here, in the shared store and
                                   on the other machines; shows all of it and asks, at a terminal
  move --space <name> --project <host/owner/repo> <session|#record>...
                                   put records those sessions wrote with no project into it,
                                   and records named by id from whatever project they are in
  reindex --space <name>           rebuild the search index from the log
  drain --space <name> [--dry-run] turn spooled events into records (dry run: show, write nothing)
  reopen --space <name> <session>  give a closed session the memory back (`status` lists them);
                                   for the owner of the memory: asks at a terminal
  permissions --space <name> [<id>]
                                   what an agent may do without asking, as captured: list it, or
                                   answer one with yes or no; for the owner: asks at a terminal
  probe --space <name>             send one tiny request to every model backend
  status --space <name>            what is waiting, what was written, which models are ready
  context --space <name>           SessionStart hook: print the memory block for a new session
  mcp --space <name>               MCP server (stdio) with the memory's read tools
  install <agent> --space <name>   connect an agent (claude-code, codex, opencode, vibe,
                                antigravity):
                                   hooks, the MCP server and a paragraph in its instructions
  uninstall <agent> --space <name> take exactly those out again
  agents --space <name>            which agents are connected
  setup --space <name>             print the settings that connect an agent; changes nothing
  import sessions claude --space <name> [--since DATE] [--project KEY] [--dry-run]
  import engram <export.json> --space <name> [--map FILE] [--dry-run] [--force] [--reproject]
                                   take the old memory in from its own export
  import quipu <file> --space <name> [--own] [--dry-run]
                                   take the records of an export in; --own: it is your own export,
                                   and what you wrote by hand stays so
  import recallium --space <name> [--map FILE] [--port N] [--dry-run]
                                   take over the memories of a Recallium that runs on this machine
  import translate --space <name> --next <n> | --apply <file> | --keep <id>…
                                   records in another language wait: give a batch, take translations,
                                   or let records in as they are
  export --space <name> --out <file>
                                   write the current records to a file, one per line, in plain text
  rotate --space <name> --yes      a new key for the space; the other machines take the new pairing string
  store check --space <name>       try the space's store: reach, keys, write, read, list, delete
  pair show --space <name>         print the string that lets another machine join this space
  pair join --space <name>         join a space: reads that string from stdin
  sync --space <name> [--quiet]    publish this machine's records and take the others'
                                   (needs a line in the config: sync = folder <path>)
  ui --space <name> [--port N] [--assets DIR] [--no-open]
                                   open the memory in the browser: see it, search it, install agents; local only
  eval hook-latency [--runs N]     measure the hook per event class
  eval redaction                   check that seeded secrets never reach disk
  eval freeze <transcript> [--out DIR]
                                   turn a Claude Code transcript into hook payloads
  eval replay <frozen.jsonl>       run frozen payloads through the hook in a sandbox
  eval helpers <frozen.jsonl>      events and model calls per `helper_commands` value
  eval quality --backend '<kind> <model> [effort]' [--judge '<backend>'] [--keep DIR | --store DIR]
               [--corpus DIR] [--sessions N] [--keys <space>]
                                   replay the frozen corpus; measure cost, record quality, recall.
                                   --judge: another backend answers and grades. --keep: leave the
                                   written store in DIR. --store: judge a kept store, write nothing.
  eval questions --judge '<backend>' [--windows N]
                                   write and freeze the question set for the corpus (never overwrites)
  eval label --store DIR --judge '<backend>'
                                   mark which records of a kept store hold each answer
  eval rank --store DIR            score search against those marks; calls no model
  eval cost --store DIR            what the agent is given to find an answer, in tokens; calls no model
  eval agent-cost --store DIR --agent <backend> --judge <backend> [--arms files,memory,both] [--max N]
                                   an agent with tools answers the questions: tokens and correct answers
  eval answer-cost --store DIR --judge <backend> [--limits 5,10] [--max N]
                                   the same, answered by a model: tokens against correct answers
  eval search-latency [--records N] [--per-segment N]
                                   build, open and search a synthetic store
  eval store-stress [--writers N] [--rounds N] [--compact]
                                   writers killed at random; nothing acknowledged may be lost
  eval said <cases.jsonl> --backend <backend> [--keys <space>]
                                   the check on records about the user against labelled cases
  eval compare <receipts-A> <receipts-B>
                                   two runs over the same questions: the difference, its 95%
                                   interval and a verdict (better, worse, no measurable difference).
                                   quality, rank, cost, answer-cost and agent-cost take
                                   --split dev|holdout|all and write the receipts it reads
  version";

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();

    // The hook runs on every tool call, so it is dispatched before anything
    // else and always exits 0.
    if args.first().is_some_and(|a| a == "hook") {
        hook::run(&args[1..]);
        return;
    }
    // So does the prompt reminder, on every prompt.
    if args.first().is_some_and(|a| a == "remind") {
        remind::run(&args[1..]);
        return;
    }

    let code = match args.first().map(String::as_str) {
        Some("init") => match (args.get(1).map(String::as_str), args.get(2)) {
            (Some("--space"), Some(name)) => match space::init(name) {
                Ok(dir) => {
                    println!("{}", dir.display());
                    0
                }
                Err(e) => {
                    eprintln!("quipu init: {e}");
                    1
                }
            },
            _ => {
                eprintln!("{USAGE}");
                2
            }
        },
        Some("add") => cli::add(&args[1..]),
        Some("search") => cli::search(&args[1..]),
        Some("get") => cli::get(&args[1..]),
        Some("session") => lookup::run(&args[1..]),
        Some("history") => cli::history(&args[1..]),
        Some("restore") => cli::restore(&args[1..]),
        Some("forget") => cli::forget(&args[1..]),
        Some("erase") => erase::command(&args[1..]),
        Some("move") => cli::move_records(&args[1..]),
        Some("install") => cli::agent_change(&args[1..], true),
        Some("uninstall") => cli::agent_change(&args[1..], false),
        Some("agents") => cli::agents(&args[1..]),
        Some("reindex") => cli::reindex(&args[1..]),
        Some("drain") => cli::drain(&args[1..]),
        Some("reopen") => cli::reopen(&args[1..]),
        Some("permissions") => cli::permissions(&args[1..]),
        Some("probe") => cli::probe(&args[1..]),
        Some("status") => cli::status(&args[1..]),
        Some("setup") => cli::setup(&args[1..]),
        Some("mcp") => mcp::run(&args[1..]),
        // Started by the program itself, as the drain is.
        Some("telegram") => telegram::run(&args[1..]),
        Some("sync") => cli::sync(&args[1..]),
        Some("pair") => cli::pair(&args[1..]),
        Some("store") => cli::store(&args[1..]),
        Some("rotate") => cli::rotate(&args[1..]),
        Some("export") => import::backup::export(&args[1..]),
        Some("import") => import::run(&args[1..]),
        Some("ui") => ui::run(&args[1..]),
        Some("context") => {
            context::run(&args[1..]);
            0
        }
        Some("eval") => eval::run(&args[1..]),
        Some("version" | "--version" | "-V") => {
            println!("quipu {}", env!("CARGO_PKG_VERSION"));
            0
        }
        _ => {
            eprintln!("{USAGE}");
            2
        }
    };
    std::process::exit(code);
}
