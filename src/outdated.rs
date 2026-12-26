//! Whether what `quipu install` once put into an agent is still what it would
//! put there now. An update of the program and a changed setting rewrite
//! nothing in the agents' files; `quipu status`, `quipu agents` and the page
//! say what is behind and name the command that repairs it.

use std::path::PathBuf;

use crate::agents::{self, Roots};
use crate::{note, opencode, space};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// The program that the hooks run is gone from there: nothing is captured.
    Program(PathBuf),
    /// The OpenCode plugin is another text.
    Plugin,
    /// So is the paragraph in the agent's instructions.
    Paragraph,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outdated {
    pub agent: &'static str,
    pub what: What,
    /// The space it was installed for, when it still says.
    pub space: Option<String>,
}

impl Outdated {
    /// The command that writes it anew; `space` is used when the install does
    /// not say its own.
    pub fn repair(&self, space: &str) -> String {
        let space = self.space.as_deref().unwrap_or(space);
        format!("quipu install {} --space {space}", self.agent)
    }

    pub fn says(&self) -> String {
        match &self.what {
            What::Program(path) => format!(
                "its hooks run {}, which is not there, so nothing is captured",
                path.display()
            ),
            What::Plugin => "the plugin is not the one this program installs".into(),
            What::Paragraph => {
                "the paragraph in its instructions is not the one that fits this program and the \
                 space's settings"
                    .into()
            }
        }
    }
}

/// The first thing that is behind in what is installed for `agent`; `None`
/// when all of it is current, or nothing is there.
pub fn of(agent: &str, roots: &Roots) -> Option<Outdated> {
    of_with(agent, roots, &|name| {
        space::open(name).is_some_and(|dir| note::offered_in(&dir))
    })
}

/// Like [`of`]; `notes` tells of a space whether its agent may write notes.
fn of_with(agent: &str, roots: &Roots, notes: &dyn Fn(&str) -> bool) -> Option<Outdated> {
    let (agent, ..) = *agents::AGENTS.iter().find(|(id, ..)| *id == agent)?;
    // A bare name is looked up by the agent's shell: not ours to judge.
    let gone = agents::hook_programs(agent, roots)
        .into_iter()
        .find(|program| program.is_absolute() && !program.is_file());
    if let Some(program) = gone {
        return Some(Outdated {
            agent,
            what: What::Program(program),
            space: agents::spaces(agent, roots).into_iter().next(),
        });
    }
    if agent == "opencode"
        && let Some(outdated) = opencode::outdated(&roots.opencode_plugin())
    {
        return Some(outdated);
    }
    let space = agents::spaces(agent, roots).into_iter().next();
    let notes = space.as_deref().is_some_and(notes);
    let behind = agents::installed_paragraph(agent, roots)
        .is_some_and(|text| text != agents::paragraph(agent, notes));
    behind.then_some(Outdated {
        agent,
        what: What::Paragraph,
        space,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn installed(name: &str, agent: &str) -> Roots {
        let home = crate::newfile::scratch(name);
        let roots = Roots {
            home: home.clone(),
            use_cli: false,
            claude_dir: None,
        };
        let binary = home.join("quipu");
        fs::write(&binary, "").unwrap();
        agents::install(agent, &roots, &binary, "personal", &home.join("backups")).unwrap();
        roots
    }

    #[test]
    fn hooks_whose_program_is_gone_are_named_for_every_agent() {
        for (agent, ..) in agents::AGENTS {
            let roots = installed(&format!("outdated-gone-{agent}"), agent);
            assert_eq!(of(agent, &roots), None, "{agent}");
            fs::remove_file(roots.home.join("quipu")).unwrap();
            let gone = of(agent, &roots).unwrap();
            assert!(matches!(gone.what, What::Program(_)), "{agent}");
            let repair = format!("quipu install {agent} --space personal");
            assert_eq!(gone.repair("work"), repair);
        }
    }

    #[test]
    fn a_paragraph_that_does_not_fit_the_writer_is_outdated() {
        for (agent, ..) in agents::AGENTS {
            let roots = installed(&format!("outdated-{agent}"), agent);
            assert_eq!(of_with(agent, &roots, &|_| false), None, "{agent}");
            // Only Claude Code is offered `mem_note`.
            let behind = of_with(agent, &roots, &|space| space == "personal");
            assert_eq!(behind.is_some(), agent == "claude-code", "{agent}");
            if let Some(behind) = behind {
                assert_eq!(behind.what, What::Paragraph);
                let repair = "quipu install claude-code --space personal";
                assert_eq!(behind.repair("work"), repair);
            }
        }
        assert!(agents::paragraph("claude-code", true).contains("mem_note"));
        assert!(!agents::paragraph("claude-code", true).contains("nothing to save"));
        assert!(!agents::paragraph("codex", true).contains("mem_note"));
    }

    #[test]
    fn a_paragraph_of_another_version_is_outdated_whatever_its_line_ends() {
        let roots = installed("outdated-old", "codex");
        let file = roots.home.join(".codex/AGENTS.md");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, text.replace('\n', "\r\n")).unwrap();
        assert_eq!(of("codex", &roots), None);
        fs::write(&file, text.replace("two to four", "a few")).unwrap();
        assert_eq!(of("codex", &roots).unwrap().what, What::Paragraph);
    }
}
