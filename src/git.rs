use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::paths::{clean, resolve};

/// Runs git in `cwd`. Its output when it succeeds, `None` when it fails
/// or cannot start. Never takes an optional lock: a status refresh that
/// wrote the index could collide with the agent's own git command.
pub fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The top of the repo `dir` is in, or `dir` itself outside one.
pub fn root_of(dir: &Path) -> PathBuf {
    match git(dir, &["rev-parse", "--show-toplevel"]) {
        Some(top) => clean(Path::new(top.trim())),
        None => dir.to_path_buf(),
    }
}

/// The top of the repo `dir` is in, and the git folder its worktrees
/// share, from one git call. `dir` and `None` outside a repo.
pub fn root_and_common(dir: &Path) -> (PathBuf, Option<PathBuf>) {
    let Some(out) = git(dir, &["rev-parse", "--show-toplevel", "--git-common-dir"]) else {
        return (dir.to_path_buf(), None);
    };
    let mut found = out.lines().map(str::trim);
    let top = found
        .next()
        .map_or(dir.to_path_buf(), |top| clean(Path::new(top)));
    let common = found.next().map(|common| resolve(dir, common));

    (top, common)
}

/// The top of the checkout `dir` is in, and the repo's main checkout,
/// which is the same folder unless `dir` is in a linked worktree. `None`
/// for the second outside a repo. One git call.
///
/// A linked worktree is told by its own git folder, which git keeps under
/// the shared one's `worktrees`, and never by comparing what git prints
/// with the path we were given: those differ behind a symlink.
pub fn root_and_main(dir: &Path) -> (PathBuf, Option<PathBuf>) {
    let asked = [
        "rev-parse",
        "--show-toplevel",
        "--git-common-dir",
        "--git-dir",
    ];
    let Some(out) = git(dir, &asked) else {
        return (dir.to_path_buf(), None);
    };
    let mut found = out.lines().map(str::trim);
    let root = found
        .next()
        .map_or(dir.to_path_buf(), |top| clean(Path::new(top)));
    let common = found.next().map(|common| resolve(dir, common));
    let own = found.next().map(|own| resolve(dir, own));
    let named = |path: Option<&Path>, name: &str| {
        path.and_then(Path::file_name)
            .is_some_and(|own| own == name)
    };
    let linked = named(own.as_deref().and_then(Path::parent), "worktrees")
        && named(common.as_deref(), ".git");
    let main = if linked {
        common
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
    } else {
        Some(root.clone())
    };

    (root, main)
}

/// One checkout of a repo, from `git worktree list`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub root: PathBuf,
    pub head: String,
    pub branch: Option<String>,
}

/// Every checkout of the repo `dir` is in, the main one first.
pub fn worktrees(dir: &Path) -> Vec<Tree> {
    let listed = git(dir, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let mut all: Vec<Tree> = Vec::new();

    for line in listed.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));

        match (key, all.last_mut()) {
            ("worktree", _) => all.push(Tree {
                root: clean(Path::new(value)),
                head: String::new(),
                branch: None,
            }),
            ("HEAD", Some(tree)) => tree.head = value.to_string(),
            ("branch", Some(tree)) => {
                tree.branch = Some(value.trim_start_matches("refs/heads/").to_string());
            }
            _ => {}
        }
    }

    all
}

/// The git folder that every worktree of a repo shares.
pub fn common_of(dir: &Path) -> Option<PathBuf> {
    let found = git(dir, &["rev-parse", "--git-common-dir"])?;

    Some(resolve(dir, found.trim()))
}
