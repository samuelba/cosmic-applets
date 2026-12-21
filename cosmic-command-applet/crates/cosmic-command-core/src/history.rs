//! The last runs, kept as one JSON line each under the state folder, so that every instance of
//! the applet, and the next start, sees them.

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::run::Run;

/// How many runs are kept.
pub const KEPT: usize = 100;

/// `~/.local/state/cosmic-command-applet/history.jsonl`.
pub fn default_path() -> Option<PathBuf> {
    directories::BaseDirs::new()
        .and_then(|dirs| dirs.state_dir().map(Path::to_path_buf))
        .map(|dir| dir.join(crate::file::FOLDER).join("history.jsonl"))
}

/// The runs in `path`, newest first. Lines that do not read are skipped.
pub fn load(path: &Path) -> VecDeque<Run> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return VecDeque::new();
    };
    let mut runs: VecDeque<Run> = text
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    runs.truncate(KEPT);
    runs
}

/// Adds `run` to the file, and shortens the file once it holds twice as many as are kept.
pub fn append(path: &Path, run: &Run) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let line = serde_json::to_string(run).map_err(std::io::Error::other)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(format!("{line}\n").as_bytes())?;
    drop(file);
    let text = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > 2 * KEPT {
        let kept = lines[lines.len() - KEPT..].join("\n");
        crate::file::write(path, &format!("{kept}\n")).map_err(std::io::Error::other)?;
        let _ = std::fs::remove_file(path.with_extension("jsonl.bak"));
    }
    Ok(())
}

pub fn clear(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Outcome;

    fn run(n: i64) -> Run {
        Run {
            item_id: "a".into(),
            label: format!("Run {n}"),
            started_ms: n,
            duration_ms: 1,
            outcome: Outcome::Exited(0),
            stdout: String::new(),
            stderr: String::new(),
        }
    }

    #[test]
    fn runs_are_kept_newest_first_and_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/history.jsonl");
        assert!(load(&path).is_empty());
        for n in 0..=(2 * KEPT) {
            append(&path, &run(i64::try_from(n).unwrap())).unwrap();
        }
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"not json\n")
            .unwrap();
        let runs = load(&path);
        assert_eq!(runs.len(), KEPT);
        assert_eq!(runs[0].started_ms, i64::try_from(2 * KEPT).unwrap());
        let lines = std::fs::read_to_string(&path).unwrap().lines().count();
        assert!(lines <= KEPT + 1, "{lines}");
        assert!(!dir.path().join("state/history.jsonl.bak").exists());
        clear(&path).unwrap();
        clear(&path).unwrap();
        assert!(load(&path).is_empty());
        assert!(
            default_path()
                .unwrap()
                .ends_with("cosmic-command-applet/history.jsonl")
        );
    }
}
