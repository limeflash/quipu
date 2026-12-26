//! The size of the session-start block, set by the `start_chars` line of a
//! space's config, and the part of it that the rules and facts about the
//! user take (docs/DESIGN.md §5.1).

/// Characters of the block without the setting.
pub const DEFAULT: usize = 3200;
/// The most the setting can ask for.
pub const MAX: usize = 9000;
/// Claude Code replaces a hook output of more than 10,000 characters with a
/// notice; what a block may take of it, escapes and all.
pub const HOOK_TEXT: usize = 9800;
/// What the rules get before the project's memory is placed, and the most
/// they get when it leaves room.
pub const RULES_FIRST: usize = 1900;
pub const RULES_MOST: usize = 4000;

/// The block's size for the value of `start_chars`; empty is none.
pub fn chars(setting: &str) -> usize {
    setting
        .parse::<usize>()
        .map_or(DEFAULT, |n| n.clamp(DEFAULT, MAX))
}

/// What `quipu status` says of a `start_chars` that is not used as written.
pub fn note(setting: &str) -> Option<String> {
    let used = chars(setting);
    (!setting.is_empty() && setting.parse() != Ok(used)).then(|| {
        format!(
            "start block: `start_chars = {}` is not a number from {DEFAULT} to {MAX}; {used} is used",
            crate::clean::one_line(setting)
        )
    })
}

/// The section about the user: at most `most` of `lines`, in their order, in
/// at most `cap` characters. A line that does not fit is skipped, and how
/// many are not shown is said.
pub fn rules(lines: &[String], cap: usize, most: usize) -> String {
    const HEADING: &str = "\n## About the user (holds in every project)\n";
    let more = |n: usize| format!("- {n} more: mem_search(query)\n");
    let take = |cap: usize| {
        let (mut out, mut used, mut shown) = (String::new(), HEADING.len(), 0);
        for line in lines {
            let len = line.chars().count();
            if shown < most && used + len <= cap {
                out.push_str(line);
                used += len;
                shown += 1;
            }
        }
        (out, used, shown)
    };
    if lines.is_empty() {
        return String::new();
    }
    let (mut out, _, mut shown) = take(cap);
    if shown < lines.len() {
        // Again, with room for the line that counts the others.
        let (again, used, n) = take(cap.saturating_sub(more(lines.len()).len()));
        (out, shown) = (again, n);
        let line = more(lines.len() - shown);
        if used + line.len() <= cap {
            out.push_str(&line);
        }
    }
    if out.is_empty() {
        return out;
    }
    format!("{HEADING}{out}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_stays_within_its_bounds_and_says_when_it_is_not_used() {
        for (text, size) in [("", 3200), ("5000", 5000), ("9000", 9000)] {
            assert_eq!((chars(text), note(text)), (size, None), "{text}");
        }
        for (text, size) in [("12000", 9000), ("100", 3200), ("big", 3200)] {
            assert_eq!(chars(text), size, "{text}");
            assert!(note(text).unwrap().contains(&format!("{size} is used")));
        }
    }
}
