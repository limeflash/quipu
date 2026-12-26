//! The spool: one file per captured event (docs/DESIGN.md §2.2).
//!
//! Each event is written to a temporary name and renamed into place. There is
//! no shared file, so parallel sessions need no lock, and a reader never sees
//! half an event. Names sort by time.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::{newfile, time};

const EXT: &str = "json";

/// No fsync: this runs on every tool call, and a flush would cost more than
/// one event lost to a power cut is worth (DESIGN.md §2.2).
pub fn write(dir: &Path, body: &str) -> io::Result<()> {
    write_named(dir, &newfile::stem(time::now_nanos()), body)
}

/// [`write`] under a name of the caller's choice (see [`newfile::stem`]).
pub fn write_named(dir: &Path, stem: &str, body: &str) -> io::Result<()> {
    newfile::create(dir, stem, EXT, |tmp| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(tmp)?.write_all(body.as_bytes())
    })
    .map(|_| ())
}

/// The event files in `dir`, oldest first; none if there is no such
/// directory.
pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == EXT))
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_whole_files_and_leaves_no_temporaries() {
        let dir = std::env::temp_dir().join(format!(
            "quipu-spool-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        fs::create_dir_all(&dir).unwrap();
        write(&dir, "{\"n\":1}").unwrap();
        write(&dir, "{\"n\":2}").unwrap();
        let mut bodies: Vec<String> = list(&dir)
            .unwrap()
            .iter()
            .map(|path| fs::read_to_string(path).unwrap())
            .collect();
        bodies.sort();
        assert_eq!(bodies, ["{\"n\":1}", "{\"n\":2}"]);
        let left = fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, 2, "temporary files left behind");
        fs::remove_dir_all(&dir).unwrap();
    }
}
