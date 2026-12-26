//! The OpenCode plugin: the text `quipu install opencode` writes, and whether
//! the installed one is still that text.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::json::{self, Value};

/// The plugin that calls `binary` for `space`.
pub fn plugin(binary: &Path, space: &str) -> String {
    let literal = |text: &str| json::to_string(&Value::Str(text.into()));
    include_str!("data/opencode-plugin.js")
        .replace("__QUIPU_BIN__", &literal(&binary.to_string_lossy()))
        .replace("__QUIPU_SPACE__", &literal(space))
}

/// A plugin that is there and is not the one `install` would write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outdated {
    /// The space it was installed for, when it still says.
    pub space: Option<String>,
}

impl Outdated {
    /// The command that writes the plugin anew; `space` is used when the
    /// plugin does not say its own.
    pub fn repair(&self, space: &str) -> String {
        let space = self.space.as_deref().unwrap_or(space);
        format!("quipu install opencode --space {space}")
    }
}

/// `None` when there is no plugin or it is current. The program path and the
/// space are taken from the plugin itself, as they are the person's choice.
pub fn outdated(path: &Path) -> Option<Outdated> {
    let installed = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(_) => return Some(Outdated { space: None }),
    };
    let constant = |name: &str| {
        let start = format!("const {name} = ");
        let line = installed.lines().find_map(|l| l.strip_prefix(&start))?;
        match json::parse(line.strip_suffix(';')?) {
            Ok(Value::Str(text)) => Some(text),
            _ => None,
        }
    };
    let space = constant("SPACE").filter(|s| crate::space::valid_name(s));
    let current = match (constant("BIN"), &space) {
        (Some(binary), Some(space)) => installed == plugin(Path::new(&binary), space),
        _ => false,
    };
    (!current).then_some(Outdated { space })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_that_install_would_not_write_is_outdated() {
        let dir = crate::newfile::scratch("opencode-outdated");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("quipu.js");
        assert_eq!(outdated(&path), None);
        // A path with what has to be escaped in the plugin, as Windows has.
        let written = plugin(Path::new(r"C:\Program Files\quipu.exe"), "work");
        fs::write(&path, &written).unwrap();
        assert_eq!(outdated(&path), None);

        let of_work = Some(Outdated {
            space: Some("work".into()),
        });
        // Another version's text.
        fs::write(&path, written.clone() + "// old\n").unwrap();
        assert_eq!(outdated(&path), of_work);
        assert_eq!(
            outdated(&path).unwrap().repair("personal"),
            "quipu install opencode --space work"
        );
        // Nothing to read the space from.
        fs::write(&path, "export default 1;\n").unwrap();
        assert_eq!(
            outdated(&path).unwrap().repair("personal"),
            "quipu install opencode --space personal"
        );
    }
}
