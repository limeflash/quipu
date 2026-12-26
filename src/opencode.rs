//! The OpenCode plugin: the text `quipu install opencode` writes, and whether
//! the installed one is still that text.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::json::{self, Value};
use crate::outdated::{Outdated, What};

/// The plugin that calls `binary` for `space`.
pub fn plugin(binary: &Path, space: &str) -> String {
    let literal = |text: &str| json::to_string(&Value::Str(text.into()));
    include_str!("data/opencode-plugin.js")
        .replace("__QUIPU_BIN__", &literal(&binary.to_string_lossy()))
        .replace("__QUIPU_SPACE__", &literal(space))
}

fn plugin_outdated(space: Option<String>) -> Outdated {
    Outdated {
        agent: "opencode",
        what: What::Plugin,
        space,
    }
}

/// A constant of the plugin's text, as `plugin` writes it.
fn constant(installed: &str, name: &str) -> Option<String> {
    let start = format!("const {name} = ");
    let line = installed.lines().find_map(|l| l.strip_prefix(&start))?;
    match json::parse(line.strip_suffix(';')?) {
        Ok(Value::Str(text)) => Some(text),
        _ => None,
    }
}

/// The program an installed plugin's text calls.
pub fn program_of(installed: &str) -> Option<String> {
    constant(installed, "BIN")
}

/// The space an installed plugin's text names.
pub fn space_of(installed: &str) -> Option<String> {
    constant(installed, "SPACE").filter(|s| crate::space::valid_name(s))
}

/// `None` when there is no plugin or it is current. The program path and the
/// space are taken from the plugin itself, as they are the person's choice.
pub fn outdated(path: &Path) -> Option<Outdated> {
    let installed = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(_) => return Some(plugin_outdated(None)),
    };
    let space = space_of(&installed);
    let current = match (program_of(&installed), &space) {
        (Some(binary), Some(space)) => installed == plugin(Path::new(&binary), space),
        _ => false,
    };
    (!current).then(|| plugin_outdated(space))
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

        let of_work = Some(plugin_outdated(Some("work".into())));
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
