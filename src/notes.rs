use std::path::{Path, PathBuf};

use crate::consts::{HANDOFF, MARKER, NOTES, STREAMS};
use crate::paths::{clean, resolve};

// the marker as JSON; `Ok(None)` when there is none
fn marker_of(root: &Path) -> Result<Option<serde_json::Value>, String> {
    let file = root.join(MARKER);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(ex) if ex.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(ex) => return Err(format!("{}: {ex}", file.display())),
    };

    Ok(Some(
        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null),
    ))
}

fn folder(marker: &serde_json::Value, key: &str) -> Option<String> {
    marker
        .get(key)?
        .as_str()
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
}

/// The notes folder a repo's marker names. `Ok(None)` when there is no
/// marker; an error when there is one and it cannot be read.
pub fn notes_of(root: &Path) -> Result<Option<PathBuf>, String> {
    let Some(marker) = marker_of(root)? else {
        return Ok(None);
    };

    match folder(&marker, "notes") {
        Some(notes) => Ok(Some(resolve(root, &notes))),
        None => Err(format!(
            "{} must be JSON like {{ \"notes\": \"{NOTES}\" }}",
            root.join(MARKER).display()
        )),
    }
}

/// Where the handoff and journal live: the marker's `privateNotes`, else
/// the notes folder.
pub fn private_of(root: &Path) -> Result<Option<PathBuf>, String> {
    let Some(notes) = notes_of(root)? else {
        return Ok(None);
    };
    let marker = marker_of(root)?.unwrap_or_default();

    match marker.get("privateNotes") {
        None => Ok(Some(notes)),
        Some(_) => match folder(&marker, "privateNotes") {
            Some(private) => Ok(Some(resolve(root, &private))),
            None => Err(format!(
                "{}: privateNotes must name a folder",
                root.join(MARKER).display()
            )),
        },
    }
}

/// The private folder, when the marker sets one apart from the notes.
pub fn apart_of(root: &Path) -> Option<PathBuf> {
    let notes = notes_of(root).ok().flatten()?;

    private_of(root)
        .ok()
        .flatten()
        .filter(|private| *private != notes)
}

/// A linked worktree's own git folder and the one its repo shares, read
/// from its `.git` file and the `commondir` beside what that names,
/// without starting git. `None` for anything else.
pub fn linked(top: &Path) -> Option<(PathBuf, PathBuf)> {
    let text = std::fs::read_to_string(top.join(".git")).ok()?;
    let own = resolve(top, text.trim().strip_prefix("gitdir:")?.trim());
    let shared = std::fs::read_to_string(own.join("commondir")).ok()?;
    let common = resolve(&own, shared.trim());

    Some((own, common))
}

/// The checkout `dir` is in, and whether it is a linked worktree: the
/// nearest folder at or above it that holds a `.git`. No git.
pub fn checkout_top(dir: &Path) -> Option<(PathBuf, bool)> {
    clean(dir).ancestors().find_map(|at| {
        let own = at.join(".git");

        if own.is_file() {
            Some((at.to_path_buf(), true))
        } else if own.is_dir() {
            Some((at.to_path_buf(), false))
        } else {
            None
        }
    })
}

// the main checkout a linked worktree belongs to
fn main_of(top: &Path) -> Option<PathBuf> {
    let (_, common) = linked(top)?;

    if common.file_name()? != ".git" {
        return None;
    }

    common.parent().map(Path::to_path_buf)
}

/// The stamped folder `dir` belongs to: the nearest one at or above it
/// that holds a marker, or the main checkout that does when `dir` is in a
/// linked worktree, where a hidden marker is never checked out. No git.
pub fn project_of(dir: &Path) -> Option<PathBuf> {
    clean(dir).ancestors().find_map(|at| {
        if at.join(MARKER).exists() {
            return Some(at.to_path_buf());
        }

        main_of(at).filter(|main| main.join(MARKER).exists())
    })
}

/// Is `dir` in a repo that opted in.
pub fn marked(dir: &Path) -> bool {
    project_of(dir).is_some()
}

/// A branch's name as a folder's: anything a path could trip on is a dash.
pub fn slug(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe = safe.trim_matches(['.', '-']);

    if safe.is_empty() {
        "stream".to_string()
    } else {
        safe.to_string()
    }
}

/// Where one checkout keeps what heeded reads and writes.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Place {
    /// The checkout whose marker is in force: this one, else the main one.
    pub stamp: Option<PathBuf>,
    pub notes: Option<PathBuf>,
    /// The folder with the project's own handoff.
    pub base: Option<PathBuf>,
    /// The folder with this checkout's handoff and journal.
    pub home: Option<PathBuf>,
    /// Set in a linked worktree: the stream it is, named for its branch.
    pub stream: Option<String>,
}

/// The main checkout keeps the project's handoff, whatever branch it is
/// on. A linked worktree is a stream: its handoff and journal are in a
/// folder of their own under the project's. That folder is the worktree's
/// own when its branch carries the notes, and the main checkout's when
/// they are hidden or private, which is the only copy there is.
pub fn place_of(root: &Path, main: Option<&Path>, branch: Option<&str>) -> Result<Place, String> {
    let notes = notes_of(root)?;
    let own = private_of(root)?;
    let stamp = notes.as_ref().map(|_| root.to_path_buf());
    let Some(main) = main.filter(|main| *main != root) else {
        return Ok(Place {
            stamp,
            notes,
            base: own.clone(),
            home: own,
            stream: None,
        });
    };

    let theirs = private_of(main).ok().flatten();
    let has = |dir: &Option<PathBuf>| dir.as_ref().is_some_and(|dir| dir.join(HANDOFF).is_file());
    let base = if has(&own) || theirs.is_none() {
        own
    } else if has(&theirs) || own.is_none() {
        theirs
    } else {
        own
    };
    let folder = root.file_name().map(|name| name.to_string_lossy());
    let name = slug(branch.or(folder.as_deref()).unwrap_or_default());

    Ok(Place {
        stamp: stamp.or_else(|| stamp_of(main)),
        notes: notes.or_else(|| notes_of(main).ok().flatten()),
        home: base.as_ref().map(|base| base.join(STREAMS).join(&name)),
        stream: base.as_ref().map(|_| name),
        base,
    })
}

fn stamp_of(root: &Path) -> Option<PathBuf> {
    notes_of(root).ok().flatten().map(|_| root.to_path_buf())
}
