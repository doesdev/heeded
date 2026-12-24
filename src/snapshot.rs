//! What the repo looks like right now: where its notes are, a fingerprint
//! of the handoff, and one of everything else that has changed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::consts::{HANDOFF, JOURNAL};
use crate::git::{common_of, git, root_and_main, root_of};
use crate::notes::place_of;
use crate::paths::{clean, within};
use crate::streams::untouched;

pub const SECTIONS: [&str; 4] = ["Did", "Did not", "Open", "Next"];

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Side {
    pub root: String,
    pub tree: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Snapshot {
    pub root: String,
    pub notes: Option<String>,
    pub file: Option<String>,
    pub journal: Option<String>,
    pub handoff: Option<String>,
    pub head: Option<String>,
    pub tree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    /// In a linked worktree: the stream it is, and the branch it is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Nobody has handed off in the stream: its handoff is the blank one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub blank: bool,
    /// The project's own handoff, which a stream reads and never writes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trunk: Option<String>,
    /// The checkout whose marker is in force, and the repo's main one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main: Option<String>,
}

/// FNV-1a, 64 bits, as hex: stable across builds, which a stored
/// fingerprint has to be.
pub fn fingerprint(data: &[u8]) -> String {
    let hash = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });

    format!("{hash:016x}")
}

pub fn hash_file(file: &Path) -> Option<String> {
    if file.is_dir() {
        return None;
    }

    std::fs::read(file).ok().map(|data| fingerprint(&data))
}

// a porcelain v2 record: its status letters, and the path after `skip`
// space-separated fields
fn record(rest: &str, skip: usize) -> (String, String) {
    let parts: Vec<&str> = rest.splitn(skip + 1, ' ').collect();
    let xy = parts.first().copied().unwrap_or("");

    (
        xy.to_string(),
        parts.last().copied().unwrap_or("").to_string(),
    )
}

/// What `git status --porcelain=v2 --branch -z` says: HEAD, the branch
/// it is on, and every changed path.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Status {
    pub head: String,
    pub branch: Option<String>,
    pub paths: Vec<(String, String)>,
}

/// A rename or copy carries its original path in the next field. A
/// detached HEAD is on no branch.
pub fn read_status(status: &str) -> Status {
    let mut fields = status.split('\0').filter(|field| !field.is_empty());
    let mut read = Status::default();

    while let Some(field) = fields.next() {
        let (kind, rest) = field.split_once(' ').unwrap_or((field, ""));

        match kind {
            "#" => {
                if let Some(oid) = rest.strip_prefix("branch.oid ") {
                    read.head = oid.trim().to_string();
                }
                if let Some(name) = rest.strip_prefix("branch.head ") {
                    read.branch = Some(name.trim().to_string()).filter(|name| name != "(detached)");
                }
            }
            "1" => read.paths.push(record(rest, 7)),
            "2" => {
                read.paths.push(record(rest, 8));
                fields.next();
            }
            "u" => read.paths.push(record(rest, 9)),
            "?" => read.paths.push(("??".to_string(), rest.to_string())),
            _ => {}
        }
    }

    read
}

/// The status of the checkout at `root`. One git call.
pub fn status_of(root: &Path) -> Option<Status> {
    git(
        root,
        &["status", "--porcelain=v2", "--branch", "-z", "-uall"],
    )
    .map(|status| read_status(&status))
}

/// One fingerprint of every changed file, leaving out `ours` and any
/// nested repo that shows up as a whole folder.
pub fn tree_of(root: &Path, status: &Status, ours: &[String]) -> String {
    let entries: Vec<_> = status
        .paths
        .iter()
        .filter(|(_, file)| !ours.contains(file) && !file.ends_with('/'))
        .map(|(xy, file)| json!([xy, file, hash_file(&root.join(file))]))
        .collect();

    fingerprint(json!(entries).to_string().as_bytes())
}

/// One fingerprint of HEAD and every changed file.
pub fn hash_tree(root: &Path, ours: &[String]) -> Option<String> {
    let status = status_of(root)?;
    let tree = tree_of(root, &status, ours);

    Some(fingerprint(format!("{} {tree}", status.head).as_bytes()))
}

/// Did HEAD move onto commits that hold more than `ours`. Committing the
/// handoff records no new work, so it must not make the handoff stale.
pub fn moved(root: &Path, from: Option<&str>, to: Option<&str>, ours: &[String]) -> bool {
    let (Some(from), Some(to)) = (from, to) else {
        return false;
    };
    if from == to {
        return false;
    }
    let Some(out) = git(root, &["diff", "--name-only", "-z", from, to]) else {
        return true;
    };

    out.split('\0')
        .filter(|file| !file.is_empty())
        .any(|file| !ours.iter().any(|own| own == file))
}

/// The handoff and journal, relative to the repo: never work of their own.
pub fn ours_of(now: &Snapshot) -> Vec<String> {
    let root = Path::new(&now.root);

    [&now.file, &now.journal]
        .into_iter()
        .flatten()
        .map(|own| within(root, Path::new(own)))
        .collect()
}

// the top of another worktree of the same repo, when `cwd` is in one
fn other_worktree(dir: &Path, root: &Path, cwd: Option<&str>) -> Option<PathBuf> {
    let cwd = clean(Path::new(cwd?));
    if cwd == clean(dir) || cwd == root {
        return None;
    }

    let side = root_of(&cwd);
    if side == root {
        return None;
    }

    let common = common_of(root)?;
    (common_of(&side)? == common).then_some(side)
}

fn side(root: &Path) -> Side {
    Side {
        root: root.display().to_string(),
        tree: hash_tree(root, &[]),
    }
}

// another worktree of the same repo, when that is where the event happened
fn side_of(dir: &Path, root: &Path, cwd: Option<&str>) -> Option<Side> {
    other_worktree(dir, root, cwd).map(|found| side(&found))
}

/// The project's own checkout as a side, for a session kept in a worktree.
pub fn project_side(dir: &Path) -> Side {
    side(&root_of(dir))
}

/// The linked worktree a session that starts in `cwd` is kept in: every
/// one is a stream with a handoff of its own. `None` means the project's
/// main checkout, or a folder that is no part of the project's repo.
pub fn checkout_of(dir: &Path, cwd: Option<&str>) -> Option<PathBuf> {
    let at = cwd.map_or_else(|| clean(dir), |cwd| clean(Path::new(cwd)));
    let (root, main) = root_and_main(&at);
    let main = main.filter(|main| *main != root)?;
    // git's own paths on both sides: the project's folder as we were given
    // it may be the same place by another name
    let ours = at == clean(dir) || root_and_main(dir).1? == main;

    ours.then_some(root)
}

pub fn snapshot(dir: &Path, cwd: Option<&str>) -> Result<Snapshot, String> {
    let (root, main) = root_and_main(dir);
    let status = status_of(&root);
    let branch = status.as_ref().and_then(|status| status.branch.clone());
    let place = place_of(&root, main.as_deref(), branch.as_deref())?;
    let in_home = |name: &str| place.home.as_ref().map(|home| home.join(name));
    let file = in_home(HANDOFF);
    let show = |path: &Option<PathBuf>| path.as_ref().map(|path| path.display().to_string());
    let trunk = place.base.as_ref().map(|base| base.join(HANDOFF));
    let mut now = Snapshot {
        handoff: file.as_ref().and_then(|file| hash_file(file)),
        blank: place.stream.is_some() && file.as_deref().is_some_and(untouched),
        side: side_of(dir, &root, cwd),
        notes: show(&place.notes),
        file: show(&file),
        journal: show(&in_home(JOURNAL)),
        trunk: show(&trunk).filter(|_| place.stream.is_some()),
        stamp: show(&place.stamp),
        main: show(&main),
        branch: branch.filter(|_| place.stream.is_some()),
        stream: place.stream,
        root: root.display().to_string(),
        ..Snapshot::default()
    };
    if let Some(status) = status {
        now.tree = Some(tree_of(&root, &status, &ours_of(&now)));
        now.head = Some(status.head);
    }

    Ok(now)
}

/// What is wrong with a handoff's shape, by name.
pub fn check_handoff(text: &str) -> Vec<&'static str> {
    let heads: Vec<&str> = text
        .lines()
        .filter_map(|line| line.trim_end_matches('\r').strip_prefix("## "))
        .collect();
    let first = text.split('\n').next().unwrap_or("").trim_end_matches('\r');
    let titled = first == "# Handoff" && text.len() > first.len();
    let dated = text.lines().any(|line| {
        line.strip_prefix("Last session: ")
            .is_some_and(|rest| rest.starts_with(|c: char| !c.is_whitespace()))
    });
    let checks = [
        ("title", titled),
        ("last-session", dated),
        ("sections", heads == SECTIONS),
    ];

    checks
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_handoff_holds_the_fixed_shape() {
        let body: Vec<String> = SECTIONS
            .iter()
            .map(|name| format!("## {name}\n\n- x\n"))
            .collect();
        let head = "# Handoff\n\nLast session: 2026-10-09T06:04Z\n";
        let doc = |head: &str, body: &[String]| format!("{head}\n{}", body.join("\n"));
        let mut reversed = body.clone();
        reversed.reverse();
        let mut extra = body.clone();
        extra.push("## Misc\n".to_string());
        let cases: Vec<(String, Vec<&str>)> = vec![
            (doc(head, &body), vec![]),
            (doc(head, &body).replace('\n', "\r\n"), vec![]),
            (doc("# Notes\n\nLast session: x\n", &body), vec!["title"]),
            (doc(&format!("intro\n{head}"), &body), vec!["title"]),
            (doc("# Handoff\n", &body), vec!["last-session"]),
            (doc(head, &body[1..]), vec!["sections"]),
            (doc(head, &reversed), vec!["sections"]),
            (doc(head, &extra), vec!["sections"]),
            (String::new(), vec!["title", "last-session", "sections"]),
        ];

        for (text, problems) in cases {
            assert_eq!(check_handoff(&text), problems, "{text:?}");
        }
    }

    #[test]
    fn read_status_takes_head_and_every_kind_of_change() {
        let status = [
            "# branch.oid abc123",
            "# branch.head main",
            "1 .M N... 100644 100644 100644 h1 h2 b/c d.txt",
            "2 R. N... 100644 100644 100644 h1 h2 R100 new.txt",
            "old.txt",
            "u UU N... 100644 100644 100644 100644 h1 h2 h3 both.txt",
            "? a.txt",
            "? nested/",
        ]
        .join("\0");
        let pair = |xy: &str, path: &str| (xy.to_string(), path.to_string());

        assert_eq!(
            read_status(&status),
            Status {
                head: "abc123".to_string(),
                branch: Some("main".to_string()),
                paths: vec![
                    pair(".M", "b/c d.txt"),
                    pair("R.", "new.txt"),
                    pair("UU", "both.txt"),
                    pair("??", "a.txt"),
                    pair("??", "nested/"),
                ]
            }
        );
        assert_eq!(
            read_status("# branch.oid (initial)\0# branch.head (detached)\0"),
            Status {
                head: "(initial)".to_string(),
                ..Status::default()
            }
        );
    }

    #[test]
    fn fingerprints_are_fnv1a() {
        assert_eq!(fingerprint(b""), "cbf29ce484222325");
        assert_eq!(fingerprint(b"a"), "af63dc4c8601ec8c");
    }
}
