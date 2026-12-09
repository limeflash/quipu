//! Decides whether a shell command only reads (docs/DESIGN.md §2.1).
//!
//! A read-only command becomes a `touch` (only what was looked at is kept); a
//! write becomes an `event` with its output. The rule taken from
//! docs/engram.md §2.2 is: unknown means write, because capturing a read
//! by mistake costs a few tokens while dropping a write loses the memory.
//!
//! Unlike a first-word check, this tokenizes quotes, so a separator or a
//! redirect inside a quoted string does not split the command, and any
//! command substitution makes the command a write.

/// Programs that never modify state, whatever their arguments.
const READERS: &[&str] = &[
    "ls",
    "cat",
    "head",
    "tail",
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "ag",
    "wc",
    "pwd",
    "echo",
    "printf",
    "which",
    "whereis",
    "file",
    "stat",
    "du",
    "df",
    "ps",
    "printenv",
    "date",
    "uname",
    "whoami",
    "hostname",
    "id",
    "tree",
    "uniq",
    "cut",
    "tr",
    "jq",
    "yq",
    "diff",
    "cmp",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "type",
    "true",
    "false",
    "test",
    "[",
    "column",
    "less",
    "more",
    "nl",
    "od",
    "hexdump",
    "md5",
    "md5sum",
    "shasum",
    "sha256sum",
    "cd",
    "tac",
    "rev",
    "fold",
    "strings",
    "nm",
    "otool",
    "lsof",
    "uptime",
    "sw_vers",
    "sleep",
    "wait",
    "seq",
    "bat",
    "exa",
    "eza",
    "lsd",
    "ripgrep",
    "pgrep",
    "top",
    "free",
    "nproc",
    "arch",
    "locale",
    "tty",
    // PowerShell and cmd
    "get-content",
    "get-childitem",
    "get-item",
    "get-itemproperty",
    "select-string",
    "get-location",
    "set-location",
    "push-location",
    "pop-location",
    "test-path",
    "get-process",
    "measure-object",
    "select-object",
    "sort-object",
    "format-table",
    "format-list",
    "write-output",
    "write-host",
    "get-command",
    "get-date",
    "resolve-path",
    "split-path",
    "join-path",
    "get-filehash",
    "out-string",
    "convertfrom-json",
    "convertto-json",
    "dir",
    "where",
    "findstr",
    "gc",
    "gci",
    "sls",
];

fn git_reads(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" => i += 2,
            a if a.starts_with('-') => i += 1,
            _ => break,
        }
    }
    let Some(sub) = args.get(i) else { return true };
    let rest = &args[i + 1..];
    let only_flags = rest.iter().all(|a| a.starts_with('-'));
    match sub.as_str() {
        "status" | "log" | "diff" | "show" | "rev-parse" | "ls-files" | "ls-tree" | "blame"
        | "describe" | "grep" | "cat-file" | "shortlog" | "reflog" | "rev-list" | "merge-base"
        | "ls-remote" | "show-ref" | "name-rev" | "whatchanged" | "version" | "help"
        | "check-ignore" => true,
        "branch" | "tag" => {
            only_flags
                && !rest
                    .iter()
                    .any(|a| matches!(a.as_str(), "-d" | "-D" | "-m" | "-M" | "--delete"))
        }
        "remote" => rest.is_empty() || rest[0] == "-v" || rest[0] == "show" || rest[0] == "get-url",
        "config" => rest.iter().any(|a| {
            matches!(
                a.as_str(),
                "--get" | "--get-all" | "-l" | "--list" | "--get-regexp"
            )
        }),
        "stash" => rest.first().is_some_and(|a| a == "list" || a == "show"),
        "worktree" => rest.first().is_some_and(|a| a == "list"),
        _ => false,
    }
}

fn subcommand_reads(program: &str, args: &[String]) -> bool {
    let first = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(String::as_str);
    let second = args
        .iter()
        .filter(|a| !a.starts_with('-'))
        .nth(1)
        .map(String::as_str);
    let has = |flags: &[&str]| {
        args.iter().any(|a| {
            flags
                .iter()
                .any(|f| a == f || a.starts_with(&format!("{f}=")))
        })
    };
    match program {
        "git" => git_reads(args),
        // Only a plain print script: `w` writes a file and GNU `e` runs one.
        "sed" => {
            args.iter().any(|a| a == "-n")
                && !args
                    .iter()
                    .any(|a| a.starts_with("-i") || a == "--in-place")
                && first.is_some_and(|script| {
                    script
                        .chars()
                        .all(|c| c.is_ascii_digit() || ",$p;{}! ".contains(c))
                })
        }
        // These run code or write when told to: only their plain forms read.
        "sort" => !has(&["-o", "--output"]) && !args.iter().any(|a| a.starts_with("-o")),
        "xxd" => !args.iter().any(|a| a.starts_with("-r") || a == "--revert"),
        "fd" => !has(&["-x", "--exec", "-X", "--exec-batch"]),
        "awk" => !args.iter().any(|a| {
            a.contains("system") || a.contains('>') || a.contains('|') || a.contains("getline")
        }),
        "env" | "printenv" => {
            args.iter().all(|a| a.starts_with('-') || is_assignment(a)) && !has(&["-S"])
        }
        "command" => first.is_none() || has(&["-v", "-V"]),
        "find" => !has(&[
            "-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprintf", "-fls",
        ]),
        "curl" => !has(&[
            "-X",
            "--request",
            "-d",
            "--data",
            "--data-raw",
            "--data-binary",
            "-F",
            "--form",
            "-T",
            "--upload-file",
            "-o",
            "--output",
            "-O",
            "--remote-name",
        ]),
        "cargo" => {
            matches!(
                first,
                Some(
                    "tree"
                        | "metadata"
                        | "search"
                        | "version"
                        | "help"
                        | "pkgid"
                        | "locate-project"
                )
            ) || has(&["--version", "-V"])
        }
        "npm" | "pnpm" | "yarn" => {
            matches!(
                first,
                Some(
                    "ls" | "list"
                        | "view"
                        | "outdated"
                        | "why"
                        | "info"
                        | "help"
                        | "root"
                        | "bin"
                        | "prefix"
                )
            ) || has(&["--version", "-v"])
        }
        "go" => matches!(first, Some("version" | "env" | "list" | "doc" | "help")),
        "gh" => match (first, second) {
            (
                Some("pr" | "issue" | "run" | "repo" | "release" | "workflow"),
                Some("view" | "list" | "status" | "diff" | "checks"),
            ) => true,
            (Some("api"), _) => !has(&[
                "-X",
                "--method",
                "-f",
                "-F",
                "--field",
                "--raw-field",
                "--input",
            ]),
            (Some("auth"), Some("status")) | (Some("status"), _) => true,
            _ => false,
        },
        "docker" | "podman" => matches!(
            first,
            Some(
                "ps" | "images"
                    | "logs"
                    | "inspect"
                    | "version"
                    | "info"
                    | "top"
                    | "stats"
                    | "port"
            )
        ),
        "kubectl" => matches!(
            first,
            Some("get" | "describe" | "logs" | "version" | "top" | "explain" | "api-resources")
        ),
        "rustc" | "rustup" | "node" | "python" | "python3" | "ruby" | "java" | "brew" => {
            has(&["--version", "-V"])
        }
        _ => false,
    }
}

fn is_assignment(word: &str) -> bool {
    match word.split_once('=') {
        Some((name, _)) => {
            !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !name.starts_with(|c: char| c.is_ascii_digit())
        }
        None => false,
    }
}

fn segment_reads(words: &[String]) -> bool {
    let mut words = words;
    while words.first().is_some_and(|w| is_assignment(w)) {
        words = &words[1..];
    }
    let Some(first) = words.first() else {
        return true;
    };
    let name = first
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(first)
        .to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    READERS.contains(&name) || subcommand_reads(name, &words[1..])
}

const NULL_SINKS: &[&str] = &["/dev/null", "$null", "nul"];

pub fn is_read_only(command: &str) -> bool {
    let chars: Vec<char> = command.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut i = 0;

    macro_rules! end_word {
        () => {
            if in_word {
                words.push(std::mem::take(&mut word));
                in_word = false;
            }
        };
    }

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // Command substitution runs another command we do not inspect.
        if c == '`' && quote != Some('\'') {
            return false;
        }
        if c == '$' && next == Some('(') && quote != Some('\'') {
            return false;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' && q == '"' && next.is_some() {
                word.push(chars[i + 1]);
                i += 1;
            } else {
                word.push(c);
            }
            i += 1;
            continue;
        }
        match c {
            '\'' | '"' => {
                quote = Some(c);
                in_word = true;
            }
            '\\' if next.is_some() => {
                word.push(chars[i + 1]);
                in_word = true;
                i += 1;
            }
            c if c.is_whitespace() && c != '\n' => end_word!(),
            ';' | '\n' | '|' | '&' => {
                end_word!();
                if !segment_reads(&words) {
                    return false;
                }
                words.clear();
                if next == Some(c) && (c == '|' || c == '&') {
                    i += 1;
                }
            }
            '>' => {
                // `2>` and `&>`: the digit or `&` before it is part of the redirect.
                if in_word && word.chars().all(|d| d.is_ascii_digit()) {
                    word.clear();
                    in_word = false;
                }
                end_word!();
                let mut j = i + 1;
                if chars.get(j) == Some(&'>') {
                    j += 1;
                }
                if chars.get(j) == Some(&'&') {
                    // `>&1`, `2>&1`: duplicates a descriptor, writes no file.
                    j += 1;
                    while chars
                        .get(j)
                        .is_some_and(|d| d.is_ascii_digit() || *d == '-')
                    {
                        j += 1;
                    }
                } else {
                    while chars.get(j).is_some_and(|d| *d == ' ' || *d == '\t') {
                        j += 1;
                    }
                    let start = j;
                    while chars
                        .get(j)
                        .is_some_and(|d| !d.is_whitespace() && !matches!(d, ';' | '|' | '&' | '>'))
                    {
                        j += 1;
                    }
                    let target: String = chars[start..j]
                        .iter()
                        .collect::<String>()
                        .to_ascii_lowercase();
                    let target = target.trim_matches(['"', '\'']);
                    if !NULL_SINKS.contains(&target) {
                        return false;
                    }
                }
                i = j;
                continue;
            }
            _ => {
                word.push(c);
                in_word = true;
            }
        }
        i += 1;
    }
    if quote.is_some() {
        // Unbalanced quotes: we did not understand the command.
        return false;
    }
    if in_word {
        words.push(word);
    }
    segment_reads(&words)
}

#[cfg(test)]
mod tests {
    use super::is_read_only;

    #[test]
    fn reads() {
        for cmd in [
            "ls -la src",
            "cd /tmp && cat a.txt | grep -n 'x; rm -rf /' | head -5",
            "git status",
            "git -C /repo log --oneline -5",
            "git branch -a",
            "git config --get remote.origin.url",
            "rg \"a > b\" src 2>/dev/null",
            "FOO=1 grep x file 2>&1",
            "sed -n '1,5p' file",
            "find . -name '*.rs' -type f",
            "curl -s https://example.com/api",
            "Get-Content file.txt | Select-String foo",
            "gh pr view 12 --json title",
            "cargo --version",
            "sort -u names.txt | awk '{print $1}'",
            "env",
            "command -v cargo",
            "xxd file | head",
            "echo hi > /dev/null",
            "Get-ChildItem . > $null",
            "",
        ] {
            assert!(is_read_only(cmd), "should be a read: {cmd}");
        }
    }

    #[test]
    fn writes() {
        for cmd in [
            "rm -rf build",
            "echo hi > out.txt",
            "cat a >> b",
            "ls && rm x",
            "ls; make",
            "git commit -m 'x'",
            "git push",
            "git branch new-feature",
            "git branch -D old",
            "git config user.name x",
            "sed -i 's/a/b/' file",
            "find . -name '*.tmp' -delete",
            "curl -X POST https://example.com",
            "curl -o out.bin https://example.com",
            "cargo build",
            "cargo test",
            "npm install",
            "cat $(which sh)",
            "echo `id`",
            "some-unknown-tool --flag",
            "python3 script.py",
            "echo 'unbalanced",
            "gh pr create --fill",
            "gh api -X DELETE /repos/a/b",
            "env rm -rf x",
            "command rm x",
            "sort -o out.txt in.txt",
            "xxd -r dump bin",
            "fd -x rm",
            "awk '{system(\"rm x\")}' f",
            "sed -n 'w out' f",
            "Get-ChildItem | ForEach-Object { Remove-Item $_ }",
        ] {
            assert!(!is_read_only(cmd), "should be a write: {cmd}");
        }
    }
}
