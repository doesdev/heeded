//! Streams: the lines of work under way in one repo. The main checkout
//! is the project's own; every linked worktree a session has started in
//! is a stream, with a handoff and journal of its own.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::clock::{iso, minute, now_ms};
use crate::consts::{HANDOFF, JOURNAL, SCRATCH, SCRATCH_DAYS, STREAM, STREAMS};
use crate::git::{Tree, git, root_and_main, worktrees};
use crate::journal::{Journal, since_handoff};
use crate::notes::{linked, place_of, slug};
use crate::paths::within;
use crate::session::OUTSIDE;
use crate::settings::read_json;
use crate::snapshot::{Snapshot, snapshot, status_of};

/// How many file names a line lists before it counts the rest.
const SHOWN: usize = 8;
const MAIN: &str = "the main checkout";

fn blank(name: &str, branch: Option<&str>) -> String {
    let on = branch.map_or_else(
        || "no branch".to_string(),
        |branch| format!("branch {branch}"),
    );

    format!(
        "# Handoff

Last session: none yet (stream {name}, {on}, opened {})

## Did

- Nothing yet. heeded opened this stream when a session first started
  in its worktree.

## Did not

- Nothing yet.

## Open

- Nothing yet.

## Next

Say what this stream is for, then start on it.
",
        minute(now_ms())
    )
}

/// Is the handoff still the blank a stream is opened with.
pub fn untouched(handoff: &Path) -> bool {
    last_of(handoff).starts_with("none yet")
}

fn create(file: &Path, text: &str) {
    let opened = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file);

    if let Ok(mut out) = opened {
        let _ = out.write_all(text.as_bytes());
    }
}

/// Writes a stream's blank handoff, and beside it which branch it is on
/// and the commit it stood at. Keeps whatever is already there.
pub fn open(handoff: &Path, name: &str, branch: Option<&str>, head: Option<&str>) {
    let Some(home) = handoff.parent() else { return };
    if std::fs::create_dir_all(home).is_err() {
        return;
    }

    let facts = json!({ "branch": branch, "from": head, "opened": iso(now_ms()) });
    create(
        &home.join(STREAM),
        &format!(
            "{}\n",
            serde_json::to_string_pretty(&facts).unwrap_or_default()
        ),
    );
    create(handoff, &blank(name, branch));
}

/// One line of work beside the main checkout's.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stream {
    pub name: String,
    pub branch: Option<String>,
    /// Its worktree, while it has one.
    pub root: Option<PathBuf>,
    pub home: PathBuf,
    /// What its handoff says of its last session.
    pub last: String,
    /// Moves since its handoff was written, and when the newest was.
    pub owed: usize,
    pub moved: Option<String>,
    /// What it changed that the main checkout does not have, and what the
    /// main checkout changed since the two parted.
    pub files: Vec<String>,
    pub behind: Vec<String>,
    /// Its branch is merged into the main checkout's, or no longer exists.
    pub landed: bool,
    pub gone: bool,
    /// It was closed without merging: its owner is done with it. `shut`
    /// is where its branch stood then, and `discard` that the owner said
    /// what it held could be thrown away.
    pub closed: bool,
    pub discard: bool,
    pub shut: Option<String>,
    /// Nobody has handed off in it, so there is nothing to carry over.
    pub blank: bool,
}

fn names(listed: Option<String>) -> Vec<String> {
    listed
        .unwrap_or_default()
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_string)
        .collect()
}

// uncommitted work in a checkout, leaving out what heeded keeps there
fn dirty(root: &Path, home: &Path) -> Vec<String> {
    let ours = format!("{}/", within(root, home));
    let Some(status) = status_of(root) else {
        return vec![];
    };

    status
        .paths
        .into_iter()
        .map(|(_, file)| file)
        .filter(|file| !file.starts_with(&ours) && !file.ends_with('/'))
        .collect()
}

fn merged(mut all: Vec<String>, more: Vec<String>) -> Vec<String> {
    all.extend(more);
    all.sort();
    all.dedup();

    all
}

fn last_of(handoff: &Path) -> String {
    std::fs::read_to_string(handoff)
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("Last session: "))
        .map_or_else(String::new, |said| said.trim().to_string())
}

fn stream_at(
    main: &Path,
    trunk: &Tree,
    name: String,
    home: PathBuf,
    tree: Option<&Tree>,
) -> Stream {
    let facts = read_json(&home.join(STREAM));
    let branch = tree
        .and_then(|tree| tree.branch.clone())
        .or_else(|| facts["branch"].as_str().map(str::to_string));
    let named = branch.as_ref().map(|branch| format!("refs/heads/{branch}"));
    let tip = tree.map(|tree| tree.head.clone()).or_else(|| {
        let found = git(
            main,
            &["rev-parse", "--verify", "--quiet", named.as_deref()?],
        )?;
        Some(found.trim().to_string())
    });
    let journal = Journal::new(Some(home.join(JOURNAL))).read();
    let left: Vec<&Value> = since_handoff(&journal)
        .iter()
        .filter(|entry| entry["tool"].as_str() != Some(OUTSIDE))
        .collect();
    let diff = |from: &str, to: &str| {
        names(git(
            main,
            &["diff", "--name-only", "-z", &format!("{from}...{to}")],
        ))
    };
    let (ahead, behind) = match &tip {
        Some(tip) => (diff(&trunk.head, tip), diff(tip, &trunk.head)),
        None => (vec![], vec![]),
    };
    let own = tree.map_or_else(Vec::new, |tree| dirty(&tree.root, &home));
    let into = tip
        .as_ref()
        .is_some_and(|tip| git(main, &["merge-base", "--is-ancestor", tip, &trunk.head]).is_some());
    let began = facts["from"].as_str().map(str::to_string);

    Stream {
        last: last_of(&home.join(HANDOFF)),
        owed: left.len(),
        moved: left
            .last()
            .and_then(|entry| entry["ts"].as_str())
            .map(|ts| format!("{}Z", &ts[..ts.len().min(16)])),
        landed: into && own.is_empty() && tip != began,
        gone: tip.is_none(),
        closed: facts["closed"].is_string(),
        discard: facts["discard"].as_bool() == Some(true),
        shut: facts["tip"].as_str().map(str::to_string),
        blank: untouched(&home.join(HANDOFF)),
        files: merged(ahead, own),
        behind,
        root: tree.map(|tree| tree.root.clone()),
        name,
        branch,
        home,
    }
}

/// Every stream of the repo whose main checkout is `main`: each linked
/// worktree with a handoff, then each stream folder left with none.
pub fn streams_of(main: &Path) -> Vec<Stream> {
    let trees = worktrees(main);
    let Some((trunk, linked)) = trees.split_first() else {
        return vec![];
    };
    let mut all: Vec<Stream> = linked
        .iter()
        .filter_map(|tree| {
            let place = place_of(&tree.root, Some(main), tree.branch.as_deref()).ok()?;
            let home = place.home.filter(|home| home.join(HANDOFF).is_file())?;

            Some(stream_at(main, trunk, place.stream?, home, Some(tree)))
        })
        .collect();
    let kept = place_of(main, None, None)
        .ok()
        .and_then(|place| place.base)
        .map(|base| base.join(STREAMS));
    let mut left: Vec<PathBuf> = kept
        .and_then(|kept| std::fs::read_dir(kept).ok())
        .map(|found| found.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    left.sort();

    for home in left.into_iter().filter(|home| home.is_dir()) {
        let name = home
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !all.iter().any(|stream| stream.name == name) {
            all.push(stream_at(main, trunk, name, home, None));
        }
    }

    all
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn some(files: &[String]) -> String {
    let shown = files[..files.len().min(SHOWN)].join(", ");

    if files.len() > SHOWN {
        format!("{shown} and {} more", files.len() - SHOWN)
    } else {
        shown
    }
}

fn both(a: &[String], b: &[String]) -> Vec<String> {
    a.iter().filter(|file| b.contains(file)).cloned().collect()
}

fn whereabouts(stream: &Stream) -> String {
    let on = stream.branch.as_ref().map_or_else(
        || "no branch".to_string(),
        |branch| format!("branch {branch}"),
    );

    match &stream.root {
        Some(root) => format!("{on}, in {}", root.display()),
        None if stream.gone => format!("{on}, which is gone"),
        None => format!("{on}, with no worktree"),
    }
}

// what to do with a stream whose work is in the main checkout, or lost
fn fold(stream: &Stream, main: &Path) -> String {
    let kept = place_of(main, None, None)
        .ok()
        .and_then(|place| place.base)
        .map(|base| base.join(STREAMS).join(&stream.name))
        .filter(|kept| kept.join(HANDOFF).is_file())
        .unwrap_or_else(|| stream.home.clone());
    let why = if stream.landed {
        "its branch is merged into the main checkout's"
    } else if stream.closed {
        "it was closed without merging"
    } else {
        "its branch is gone"
    };
    if stream.blank {
        return format!(
            "`{}`: {why}, and nothing was handed off in it. Run `heeded streams --drop {}`.",
            stream.name, stream.name
        );
    }

    format!(
        "`{}`: {why}. Read {}, carry what is still open into the project's handoff, then \
run `heeded streams --drop {}`.",
        stream.name,
        kept.join(HANDOFF).display(),
        stream.name
    )
}

fn over(stream: &Stream) -> bool {
    stream.landed || stream.closed || (stream.gone && stream.root.is_none())
}

/// The streams whose work is done with, for the main checkout to fold in.
pub fn landed(main: &Path, all: &[Stream]) -> Vec<String> {
    all.iter()
        .filter(|stream| over(stream))
        .map(|stream| fold(stream, main))
        .collect()
}

/// The whole board, for `heeded streams`.
pub fn board(main: &Path) -> String {
    let all = streams_of(main);
    let mut lines: Vec<String> = Vec::new();

    if all.is_empty() {
        return "No streams. Every linked worktree a session starts in becomes one \
(`git worktree add <folder> -b <branch>`)."
            .to_string();
    }

    lines.push("Streams:".to_string());
    for stream in &all {
        let moves = match (&stream.moved, stream.owed) {
            (Some(at), owed) if owed > 0 => {
                format!("{} since, the newest at {at}", count(owed, "move"))
            }
            _ => "no moves since".to_string(),
        };
        lines.push(format!("- {}: {}", stream.name, whereabouts(stream)));
        lines.push(format!(
            "  Handoff: {} (last session: {}), {moves}",
            stream.home.join(HANDOFF).display(),
            if stream.last.is_empty() {
                "not said"
            } else {
                &stream.last
            }
        ));
        if !stream.files.is_empty() {
            lines.push(format!(
                "  Changed, and not in the main checkout ({}): {}",
                stream.files.len(),
                some(&stream.files)
            ));
        }
        if over(stream) {
            lines.push(format!("  Done with: {}", fold(stream, main)));
        }
    }

    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for stream in all.iter().filter(|stream| !over(stream)) {
        for file in &stream.files {
            by_file
                .entry(file.clone())
                .or_default()
                .push(stream.name.clone());
        }
    }
    for stream in all.iter().filter(|stream| !over(stream)) {
        for file in both(&stream.files, &stream.behind) {
            let by = by_file.entry(file).or_default();
            if !by.iter().any(|name| name == MAIN) {
                by.push(MAIN.to_string());
            }
        }
    }
    let shared: Vec<String> = by_file
        .into_iter()
        .filter(|(_, by)| by.len() > 1)
        .map(|(file, by)| format!("- {file}: {}", by.join(", ")))
        .collect();
    if !shared.is_empty() {
        lines.push("Changed in more than one place:".to_string());
        lines.extend(shared);
    }

    lines.join("\n")
}

// are there linked worktrees or stream folders at all: two folder reads,
// so that a repo with neither pays for no git
fn any(main: &Path, now: &Snapshot) -> bool {
    let filled =
        |dir: PathBuf| std::fs::read_dir(dir).is_ok_and(|mut found| found.next().is_some());
    let kept = now
        .trunk
        .as_ref()
        .or(now.file.as_ref())
        .and_then(|file| Path::new(file).parent().map(|base| base.join(STREAMS)));

    filled(main.join(".git").join("worktrees")) || kept.is_some_and(filled)
}

/// What a session is told at its start about the other lines of work:
/// who they are, which files it and they have both changed, and, in the
/// main checkout, which are done with. Empty when there are none.
pub fn brief(now: &Snapshot) -> String {
    let Some(main) = now.main.as_deref().map(Path::new) else {
        return String::new();
    };
    if !any(main, now) {
        return String::new();
    }

    let all = streams_of(main);
    let here = now.stream.as_deref();
    let own = all.iter().find(|stream| Some(stream.name.as_str()) == here);
    let others: Vec<&Stream> = all
        .iter()
        .filter(|stream| Some(stream.name.as_str()) != here && !over(stream))
        .collect();
    let done = if here.is_none() {
        landed(main, &all)
    } else {
        vec![]
    };
    if others.is_empty() && done.is_empty() && own.is_none_or(|own| own.behind.is_empty()) {
        return String::new();
    }

    let mut lines: Vec<String> = Vec::new();
    if !others.is_empty() {
        lines.push(
            "heeded: other lines of work under way in this repo, each in a worktree with a \
handoff of its own (`heeded streams` shows them all):"
                .to_string(),
        );
    }
    for stream in &others {
        lines.push(format!(
            "- stream `{}`: {}, {} changed",
            stream.name,
            whereabouts(stream),
            count(stream.files.len(), "file")
        ));
    }

    // the files this checkout and another have both changed
    let mut clashes: Vec<String> = Vec::new();
    match own {
        Some(own) => {
            let trunk = both(&own.files, &own.behind);
            if !trunk.is_empty() {
                clashes.push(format!("- the main checkout: {}", some(&trunk)));
            }
            for stream in &others {
                let shared = both(&own.files, &stream.files);
                if !shared.is_empty() {
                    clashes.push(format!("- stream `{}`: {}", stream.name, some(&shared)));
                }
            }
        }
        None => {
            for stream in &others {
                let shared = both(&stream.behind, &stream.files);
                if !shared.is_empty() {
                    clashes.push(format!("- stream `{}`: {}", stream.name, some(&shared)));
                }
            }
        }
    }
    if !clashes.is_empty() {
        lines.push(
            "heeded: files changed both here and there, which will have to be reconciled \
when the branches meet:"
                .to_string(),
        );
        lines.extend(clashes);
    }
    if !done.is_empty() {
        lines.push("heeded: streams that are done with and not yet folded in:".to_string());
        lines.extend(done.iter().map(|line| format!("- {line}")));
    }

    lines.join("\n")
}

// takes a finished stream away: its worktree and branch, then its folder
// unless there is still something in it to carry over. Nothing is forced
// but what closing checked or the owner gave up: a closed stream's
// worktree goes even with heeded's own files in it, and its branch even
// unmerged, so long as neither has changed since.
fn clear(main: &Path, stream: &Stream, here: &Path, keep: bool) -> Result<Vec<String>, String> {
    let mut gone: Vec<String> = Vec::new();

    if let Some(tree) = &stream.root {
        if root_and_main(here).0 == *tree {
            return Err(format!(
                "This is the worktree \"{}\" would lose. Leave it first: run this from {}.",
                stream.name,
                main.display()
            ));
        }
        let at = tree.display().to_string();
        let since = dirty(tree, &stream.home);
        if stream.closed && !stream.discard && !since.is_empty() {
            return Err(format!(
                "Stream \"{}\" has changed since it was closed: {}. Nothing was removed.",
                stream.name,
                some(&since)
            ));
        }
        let removed = if stream.closed {
            git(main, &["worktree", "remove", "--force", &at])
        } else {
            git(main, &["worktree", "remove", &at])
        };
        if removed.is_none() {
            return Err(format!(
                "git would not remove the worktree {at}: it holds something not committed. \
Nothing was removed."
            ));
        }
        gone.push(at);
    }
    if let Some(branch) = stream.branch.as_ref().filter(|_| !stream.gone) {
        let named = format!("refs/heads/{branch}");
        let tip = git(main, &["rev-parse", "--verify", "--quiet", &named]);
        let still = tip.map(|tip| tip.trim().to_string()) == stream.shut;
        let flag = if stream.closed && (still || stream.discard) {
            "-D"
        } else {
            "-d"
        };
        if git(main, &["branch", flag, branch]).is_some() {
            gone.push(format!("branch {branch}"));
        }
    }

    let kept = place_of(main, None, None)
        .ok()
        .and_then(|place| place.base)
        .map(|base| base.join(STREAMS).join(&stream.name))
        .filter(|kept| kept.is_dir())
        .unwrap_or_else(|| stream.home.clone());
    if !keep && kept.is_dir() {
        std::fs::remove_dir_all(&kept).map_err(|ex| format!("{}: {ex}", kept.display()))?;
        gone.push(kept.display().to_string());
    }

    Ok(gone)
}

/// Removes a stream that is done with: merged, closed, or left with no
/// branch. Its worktree and branch, where git agrees they hold nothing
/// more, then its folder. What was removed, or why not. `here` is where
/// the command was run, which must not be the worktree it would take away.
pub fn drop(main: &Path, name: &str, here: &Path) -> Result<Vec<String>, String> {
    let all = streams_of(main);
    let Some(stream) = all.iter().find(|stream| stream.name == slug(name)) else {
        return Err(format!(
            "No stream \"{name}\". `heeded streams` lists them."
        ));
    };
    if !over(stream) {
        return Err(format!(
            "Stream \"{}\" is not done with: {}, with {} changed that the main \
checkout does not have. Merge its branch (heeded stream land), or close it without \
merging (heeded stream close).",
            stream.name,
            whereabouts(stream),
            count(stream.files.len(), "file")
        ));
    }

    clear(main, stream, here, false)
}

/// What closing did, for the command to say.
pub struct Closed {
    pub name: String,
    /// The command was run in the stream's own worktree, so nothing could
    /// be removed yet and the session has still to leave.
    pub inside: bool,
    /// Its handoff holds something for the project's to carry over.
    pub carries: bool,
    pub removed: Vec<String>,
}

/// Ends a stream whose work is not going to be merged: a review, a trial,
/// something given up. It refuses while the stream holds anything that
/// closing would lose, unless `discard` says the owner has let it go: work
/// not committed, commits that are on no other branch or remote, or moves
/// nobody handed off. From the main checkout it then clears the stream
/// away; from the stream's own worktree it marks it and leaves a pass, and
/// `heeded streams --drop` finishes once the session has left.
pub fn close(
    main: &Path,
    here: &Path,
    name: Option<&str>,
    discard: bool,
) -> Result<Closed, String> {
    let all = streams_of(main);
    let wanted = name.map(slug);
    let found = all.iter().find(|stream| match &wanted {
        Some(name) => stream.name == *name,
        None => stream.root.as_deref() == Some(here),
    });
    let Some(stream) = found else {
        return Err(match name {
            Some(name) => format!("No stream \"{name}\". `heeded streams` lists them."),
            None => "This checkout is not a stream. From the main checkout, name one: \
heeded stream close <name>"
                .to_string(),
        });
    };
    if stream.landed {
        return Err(format!(
            "Stream \"{}\" is merged already. Run: heeded streams --drop {}",
            stream.name, stream.name
        ));
    }

    let loose = stream
        .root
        .as_ref()
        .map_or_else(Vec::new, |tree| dirty(tree, &stream.home));
    let named = stream.branch.as_ref().filter(|_| !stream.gone);
    let tip = named.and_then(|branch| {
        git(
            main,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
    });
    let tip = tip.map(|tip| tip.trim().to_string());
    // commits this branch has that no other branch and no remote here does
    let alone = match (named, &tip) {
        (Some(branch), Some(tip)) => {
            let skip = format!("--exclude={branch}");
            let asked = [
                "rev-list",
                "--count",
                tip,
                "--not",
                "--remotes",
                &skip,
                "--branches",
            ];
            git(main, &asked)
                .and_then(|count| count.trim().parse::<usize>().ok())
                .unwrap_or(0)
        }
        _ => 0,
    };
    if !discard {
        let mut held: Vec<String> = Vec::new();
        if !loose.is_empty() {
            held.push(format!("work not committed ({})", some(&loose)));
        }
        if alone > 0 {
            held.push(format!(
                "{} on no other branch or remote here (they may still be where they were \
fetched from)",
                count(alone, "commit")
            ));
        }
        if !held.is_empty() {
            return Err(format!(
                "Closing stream \"{}\" would lose {}. To keep it, commit and push it, or land \
the stream. To throw it away the owner has to say so; then run: heeded stream close{} --discard",
                stream.name,
                held.join("; and "),
                name.map_or_else(String::new, |name| format!(" {name}"))
            ));
        }
        if stream.owed > 0 {
            return Err(format!(
                "Stream \"{}\" has {} since its handoff was written. Write {} first, with the \
heeded:handoff skill, so that what it found is kept.",
                stream.name,
                count(stream.owed, "move"),
                stream.home.join(HANDOFF).display()
            ));
        }
    }

    let mut facts = read_json(&stream.home.join(STREAM));
    facts["closed"] = json!(iso(now_ms()));
    facts["discard"] = json!(discard);
    facts["tip"] = json!(tip);
    let text = serde_json::to_string_pretty(&facts).unwrap_or_default();
    let _ = std::fs::write(stream.home.join(STREAM), format!("{text}\n"));

    // where the project's handoff will look for what to carry over: with
    // tracked notes a stream's folder is in its own worktree, which is
    // about to go
    let base = place_of(main, None, None).ok().and_then(|place| place.base);
    let kept = base.map(|base| base.join(STREAMS).join(&stream.name));
    if let Some(kept) = kept.filter(|kept| !stream.blank && *kept != stream.home) {
        let _ = std::fs::create_dir_all(&kept);
        for file in [HANDOFF, STREAM] {
            let _ = std::fs::copy(stream.home.join(file), kept.join(file));
        }
    }
    let inside = stream.root.as_deref() == Some(here);
    let marked = Stream {
        closed: true,
        discard,
        shut: tip,
        ..stream.clone()
    };
    let removed = if inside {
        leave_pass(here, LEAVE, None);
        vec![]
    } else {
        clear(main, &marked, here, !stream.blank)?
    };

    Ok(Closed {
        name: stream.name.clone(),
        inside,
        carries: !stream.blank,
        removed,
    })
}

/// What a session owes the project's handoff as it leaves a stream whose
/// handoff is at `handoff`: the landing, or the closing if there is
/// something to carry over. `None` when it closed a stream nobody handed
/// off in, which leaves the project nothing to record.
pub fn leaving(handoff: &Path, name: &str) -> Option<String> {
    let facts = handoff
        .parent()
        .map(|home| read_json(&home.join(STREAM)))
        .unwrap_or_default();

    if !facts["closed"].is_string() {
        Some(format!("Land stream {name}"))
    } else if untouched(handoff) {
        None
    } else {
        Some(format!("Close stream {name}"))
    }
}

// passes: a session is kept in the checkout it was first seen in, and a
// `cd` does not move it. A pass, left in the repo's shared git folder by
// the command that set up the move, lets the next session seen there
// through. It is named for the worktree's own git folder, and soon stale.

const PASS_TTL: u64 = 10 * 60 * 1000;
pub const ENTER: &str = "enter";
pub const LEAVE: &str = "leave";
/// The passes that change what a session is in the checkout it is in,
/// and not which one: read only, and back to writing.
pub const READ: &str = "read";
pub const WRITE: &str = "write";

// a checkout's own git folder and the one its repo shares, which for the
// main checkout are the same folder. No git.
fn git_folders(tree: &Path) -> Option<(PathBuf, PathBuf)> {
    linked(tree).or_else(|| {
        let own = tree.join(".git");

        own.is_dir().then(|| (own.clone(), own))
    })
}

fn pass_file(tree: &Path, kind: &str) -> Option<PathBuf> {
    let (own, common) = git_folders(tree)?;
    let id = own.file_name()?.to_string_lossy().into_owned();

    Some(common.join("heeded").join(format!("{kind}-{id}")))
}

// leaves a pass that holds `said`. Was it left.
fn leave(tree: &Path, kind: &str, said: Value) -> bool {
    let Some(file) = pass_file(tree, kind) else {
        return false;
    };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut pass = said;
    pass["at"] = json!(now_ms());

    std::fs::write(file, pass.to_string()).is_ok()
}

// `was` is how the checkout looked when the pass was left, so that what
// the session does on its way in is counted as its own
fn leave_pass(tree: &Path, kind: &str, was: Option<&Snapshot>) {
    leave(tree, kind, json!({ "was": was }));
}

/// Takes the pass of `kind` for the checkout at `tree`, if a fresh one is
/// there, and gives everything it holds. A pass is used once.
pub fn take(tree: &Path, kind: &str) -> Option<Value> {
    let file = pass_file(tree, kind)?;
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    let pass: Value = serde_json::from_str(&text).ok()?;
    let fresh = pass["at"]
        .as_u64()
        .is_some_and(|at| now_ms() < at + PASS_TTL);

    fresh.then_some(pass)
}

/// Takes the pass of `kind` for the linked worktree at `tree`, and gives
/// how the worktree looked when it was left.
pub fn take_pass(tree: &Path, kind: &str) -> Option<Option<Snapshot>> {
    take(tree, kind).map(|pass| serde_json::from_value(pass["was"].clone()).ok())
}

// read only: a session that is in a checkout to look, and leaves nothing.
// It has no worktree, no branch and no handoff. What it does have is a
// folder for throwaway files, which git does not see.

const SCRATCH_TTL: u64 = SCRATCH_DAYS * 24 * 60 * 60 * 1000;
// what the folder scratch goes under ignores itself with. Its first line
// is how heeded knows the folder for one it made: a private notes folder
// ignores itself too, and must never be swept.
const SCRATCH_IGNORE: &str = "# heeded: scratch from read-only sessions. \
Whatever is in here is thrown away in time.\n*\n";

/// The folder, inside a checkout, that scratch goes under: the owner's
/// `streams.scratch`, else one named for what it holds.
pub fn scratch_folder(said: &str) -> String {
    let said = said.trim().trim_matches(['/', '\\']);

    if said.is_empty() {
        SCRATCH.to_string()
    } else {
        said.replace('\\', "/")
    }
}

fn changed_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as u64)
}

// when anything in `dir` was last written. Links are not followed.
fn newest(dir: &Path) -> u64 {
    let own = std::fs::symlink_metadata(dir).map_or(0, |meta| changed_ms(&meta));
    let Ok(found) = std::fs::read_dir(dir) else {
        return own;
    };

    found
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => newest(&entry.path()),
            _ => entry.metadata().map_or(0, |meta| changed_ms(&meta)),
        })
        .fold(own, u64::max)
}

// is `kept` a folder heeded made for scratch
fn ours(kept: &Path) -> bool {
    std::fs::read_to_string(kept.join(".gitignore"))
        .is_ok_and(|text| text.lines().next() == SCRATCH_IGNORE.lines().next())
}

/// Each scratch folder in the checkout at `tree`, and when it was last
/// written to.
pub fn scratches(tree: &Path, folder: &str) -> Vec<(PathBuf, u64)> {
    let kept = tree.join(folder);
    if !ours(&kept) {
        return vec![];
    }
    let mut all: Vec<(PathBuf, u64)> = std::fs::read_dir(&kept)
        .map(|found| {
            found
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| (entry.path(), newest(&entry.path())))
                .collect()
        })
        .unwrap_or_default();
    all.sort();

    all
}

/// The scratch of every checkout of the repo whose main one is `main`,
/// as lines for `heeded streams`.
pub fn scratch_board(main: &Path, folder: &str) -> Vec<String> {
    worktrees(main)
        .iter()
        .flat_map(|tree| scratches(&tree.root, folder))
        .map(|(scratch, at)| format!("- {}, last written {}", scratch.display(), minute(at)))
        .collect()
}

// throws away every scratch folder in the checkout at `tree` that has
// gone a week unwritten as of `now`, bar `keep`. Which went.
fn sweep(tree: &Path, folder: &str, keep: &Path, now: u64) -> Vec<String> {
    let old = now.saturating_sub(SCRATCH_TTL);

    scratches(tree, folder)
        .into_iter()
        .filter(|(other, at)| other != keep && *at < old)
        .filter(|(other, _)| std::fs::remove_dir_all(other).is_ok())
        .map(|(other, _)| other.display().to_string())
        .collect()
}

/// What `heeded stream read` did, for the command to say.
pub struct Reads {
    pub scratch: PathBuf,
    /// Scratch folders it threw away, each long unwritten.
    pub swept: Vec<String>,
}

/// Makes the session that ran the command read only in the checkout at
/// `tree`: it leaves a pass, which the hook after that command takes. The
/// session's scratch is `name` under `folder`, made by whoever first
/// writes there, in a folder that ignores itself. Scratch left by others
/// and not written to for a week is thrown away.
pub fn read(tree: &Path, folder: &str, name: Option<&str>) -> Result<Reads, String> {
    if Path::new(folder).is_absolute() || folder.split('/').any(|part| part == "..") {
        return Err(format!(
            "streams.scratch must be a folder inside the repo, not \"{folder}\"."
        ));
    }
    let kept = tree.join(folder);
    if kept.exists() && !ours(&kept) {
        return Err(format!(
            "{} is there already and is not a scratch folder heeded made: it has no \
.gitignore of heeded's. Everything in a scratch folder is thrown away in time, so heeded \
will not take one over. Name another with streams.scratch.",
            kept.display()
        ));
    }
    std::fs::create_dir_all(&kept).map_err(|ex| format!("{}: {ex}", kept.display()))?;
    create(&kept.join(".gitignore"), SCRATCH_IGNORE);

    let name = slug(name.unwrap_or(&minute(now_ms())));
    let scratch = kept.join(name);
    let swept = sweep(tree, folder, &scratch, now_ms());

    if !leave(
        tree,
        READ,
        json!({ "scratch": scratch.display().to_string() }),
    ) {
        return Err(format!(
            "{} is not a checkout heeded can leave a note in: it has no git folder of its own.",
            tree.display()
        ));
    }

    Ok(Reads { scratch, swept })
}

/// Lets the read-only session that ran the command write again, in the
/// checkout at `tree`: a pass, as for `read`. Was it left.
pub fn write(tree: &Path) -> bool {
    leave(tree, WRITE, json!({}))
}

// git stops seeing the folder heeded keeps worktrees in, in this clone:
// left visible, a plain `git add -A` stages each one as a repo in a repo
fn hide_worktrees(main: &Path, folder: &str) {
    let inside = format!("{folder}/x");
    if git(main, &["check-ignore", "-q", &inside]).is_some() {
        return;
    }
    let Some(found) = git(main, &["rev-parse", "--git-path", "info/exclude"]) else {
        return;
    };
    let file = crate::paths::resolve(main, found.trim());
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let opened = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file);
    if let Ok(mut out) = opened {
        let _ = writeln!(out, "/{folder}/");
    }
}

/// The folder under the main checkout that streams' worktrees are made
/// in: the owner's `streams.worktrees`, else the one Claude Code keeps its
/// own in when it is Claude Code running the command, else one no harness
/// owns. Inside the repo either way, so that a session whose harness
/// confines it to the project can work there.
pub fn worktrees_folder(said: &str, claude: bool) -> String {
    let said = said.trim().trim_matches(['/', '\\']);

    match (said.is_empty(), claude) {
        (false, _) => said.replace('\\', "/"),
        (true, true) => ".claude/worktrees".to_string(),
        (true, false) => ".worktrees".to_string(),
    }
}

/// Makes a stream ready to work in: a worktree on `branch` in `folder`
/// under the main checkout, or the one the branch already has. A new
/// branch starts at `from`, else at the one remote branch of its name, else
/// where the main checkout stands. Its handoff is written if it has none, and a pass
/// is left so that the session that asked can move into it. The worktree.
pub fn start(
    main: &Path,
    branch: &str,
    folder: &str,
    from: Option<&str>,
) -> Result<PathBuf, String> {
    let named = git(main, &["check-ref-format", "--branch", branch]).is_some();
    if !named || branch.starts_with('-') {
        return Err(format!("\"{branch}\" is not a name a branch can have."));
    }

    let trees = worktrees(main);
    let on = |tree: &&Tree| tree.branch.as_deref() == Some(branch);
    if trees.first().is_some_and(|trunk| on(&trunk)) {
        return Err(format!(
            "The main checkout is on {branch}. A stream needs a branch of its own."
        ));
    }

    let tree = match trees.iter().find(on) {
        Some(tree) => tree.root.clone(),
        None => {
            let inside = Path::new(folder);
            if inside.is_absolute() || folder.split('/').any(|part| part == "..") {
                return Err(format!(
                    "streams.worktrees must be a folder inside the repo, not \"{folder}\"."
                ));
            }
            let made_in = main.join(inside).join(slug(branch));
            if made_in.exists() {
                return Err(format!("{} is in the way.", made_in.display()));
            }
            let at = made_in.display().to_string();
            let has = git(
                main,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{branch}"),
                ],
            )
            .is_some();
            // a branch that is new here starts from what was asked for,
            // else from the one remote branch of that name (someone
            // else's work, fetched to be looked at), else from where the
            // main checkout stands
            let theirs = git(
                main,
                &[
                    "for-each-ref",
                    "--format=%(refname:short)",
                    &format!("refs/remotes/*/{branch}"),
                ],
            )
            .unwrap_or_default();
            let theirs: Vec<&str> = theirs.lines().collect();
            let made = match (has, from, theirs.as_slice()) {
                (true, ..) => git(main, &["worktree", "add", &at, branch]),
                (false, Some(from), _) => git(main, &["worktree", "add", "-b", branch, &at, from]),
                (false, None, [only]) => git(
                    main,
                    &["worktree", "add", "--track", "-b", branch, &at, only],
                ),
                (false, None, _) => git(main, &["worktree", "add", "-b", branch, &at]),
            };
            if made.is_none() {
                return Err(format!(
                    "git would not make a worktree for {branch} at {at}."
                ));
            }
            hide_worktrees(main, folder);

            root_and_main(&made_in).0
        }
    };

    let place = place_of(&tree, Some(main), Some(branch))?;
    let gated = place
        .base
        .as_ref()
        .is_some_and(|base| base.join(HANDOFF).is_file());
    if let Some(home) = place.home.filter(|_| gated) {
        let head = status_of(&tree).map(|status| status.head);
        open(
            &home.join(HANDOFF),
            &slug(branch),
            Some(branch),
            head.as_deref(),
        );
    }
    // a stream that was closed and is wanted again is open again
    if let Some(facts) = stream_home(&tree, main, branch).map(|home| home.join(STREAM)) {
        let mut said = read_json(&facts);
        if let Some(fields) = said
            .as_object_mut()
            .filter(|said| said.contains_key("closed"))
        {
            for key in ["closed", "discard", "tip"] {
                fields.remove(key);
            }
            let text = serde_json::to_string_pretty(&said).unwrap_or_default();
            let _ = std::fs::write(&facts, format!("{text}\n"));
        }
    }
    leave_pass(&tree, ENTER, snapshot(&tree, None).ok().as_ref());

    Ok(tree)
}

fn stream_home(tree: &Path, main: &Path, branch: &str) -> Option<PathBuf> {
    place_of(tree, Some(main), Some(branch)).ok()?.home
}

/// What landing did, for the command to say.
pub struct Landed {
    pub name: String,
    pub branch: String,
    pub onto: String,
    /// The command was run in the stream's own worktree, so the session
    /// has yet to leave it.
    pub inside: bool,
}

/// Brings a finished stream's branch into the main checkout's, by fast
/// forward only: a stream that has fallen behind merges the main branch in
/// first, in its own worktree, where the session that knows the work can
/// settle a conflict and run the oracle. `here` is the checkout the
/// command was run in; `name` is needed from the main checkout.
pub fn land(main: &Path, here: &Path, name: Option<&str>) -> Result<Landed, String> {
    let all = streams_of(main);
    let trees = worktrees(main);
    let wanted = name.map(slug);
    let found = all.iter().find(|stream| match &wanted {
        Some(name) => stream.name == *name,
        None => stream.root.as_deref() == Some(here),
    });
    let Some(stream) = found else {
        return Err(match name {
            Some(name) => format!("No stream \"{name}\". `heeded streams` lists them."),
            None => "This checkout is not a stream. From the main checkout, name one: \
heeded stream land <name>"
                .to_string(),
        });
    };
    let (Some(tree), Some(branch)) = (&stream.root, &stream.branch) else {
        return Err(format!(
            "Stream \"{}\" has no worktree on a branch to land.",
            stream.name
        ));
    };
    let Some(trunk) = trees.first() else {
        return Err("No main checkout found.".to_string());
    };
    let Some(onto) = &trunk.branch else {
        return Err(
            "The main checkout is on no branch, so there is nothing to land on.".to_string(),
        );
    };

    let loose = dirty(tree, &stream.home);
    if !loose.is_empty() {
        return Err(format!(
            "Stream \"{}\" has work that is not committed: {}. Commit it or put it aside first.",
            stream.name,
            some(&loose)
        ));
    }
    if stream.owed > 0 {
        return Err(format!(
            "Stream \"{}\" has {} since its handoff was written. Write {} first, with the \
heeded:handoff skill, so that what it leaves open can be carried over.",
            stream.name,
            count(stream.owed, "move"),
            stream.home.join(HANDOFF).display()
        ));
    }

    let tip = trees
        .iter()
        .find(|other| other.root == *tree)
        .map_or_else(String::new, |tree| tree.head.clone());
    let within =
        |old: &str, new: &str| git(main, &["merge-base", "--is-ancestor", old, new]).is_some();
    if !within(&tip, &trunk.head) {
        if !within(&trunk.head, &tip) {
            return Err(format!(
                "{onto} has moved on since \"{}\" last had it. In {}: `git merge {onto}`, settle \
any conflict, run the oracle, write the handoff, then land again.",
                stream.name,
                tree.display()
            ));
        }
        if git(main, &["merge", "--ff-only", branch]).is_none() {
            return Err(format!(
                "git would not fast-forward {onto} in {}: something not committed there is \
in the way.",
                main.display()
            ));
        }
    }

    let inside = here == tree;
    if inside {
        leave_pass(tree, LEAVE, None);
    }

    Ok(Landed {
        name: stream.name.clone(),
        branch: branch.clone(),
        onto: onto.clone(),
        inside,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::check_handoff;

    #[test]
    fn a_blank_handoff_has_the_fixed_shape() {
        assert!(check_handoff(&blank("side", Some("feature/side"))).is_empty());
        assert!(check_handoff(&blank("side", None)).is_empty());
        assert!(blank("side", None).contains("(stream side, no branch, opened 20"));
    }

    #[test]
    fn lists_count_and_cut_what_they_show() {
        let files: Vec<String> = (0..10).map(|i| format!("{i}.txt")).collect();

        assert_eq!(some(&files[..2]), "0.txt, 1.txt");
        assert!(some(&files).ends_with("7.txt and 2 more"));
        assert_eq!(count(1, "file"), "1 file");
        assert_eq!(count(0, "move"), "0 moves");
        assert_eq!(both(&files[..3], &files[2..]), vec!["2.txt".to_string()]);
    }

    #[test]
    fn scratch_is_swept_once_long_unwritten_and_only_where_heeded_made_it() {
        let tree = std::env::temp_dir().join(format!("heeded-scratch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tree);
        let put = |file: &str| {
            let path = tree.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x\n").unwrap();
        };
        let day = 24 * 60 * 60 * 1000;
        let names = |found: Vec<(PathBuf, u64)>| -> Vec<String> {
            found
                .iter()
                .map(|(dir, _)| dir.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };

        put(".scratch/.gitignore");
        put(".scratch/old/deep/a.txt");
        put(".scratch/mine/b.txt");
        put("kept/theirs/c.txt");
        // a folder with no `.gitignore` of heeded's is not heeded's to
        // list, nor is one that ignores itself as private notes do
        assert!(scratches(&tree, ".scratch").is_empty());
        std::fs::write(tree.join(".scratch/.gitignore"), "*\n").unwrap();
        assert!(scratches(&tree, ".scratch").is_empty());
        std::fs::write(tree.join(".scratch/.gitignore"), SCRATCH_IGNORE).unwrap();
        assert!(scratches(&tree, "kept").is_empty());
        assert_eq!(names(scratches(&tree, ".scratch")), ["mine", "old"]);

        let mine = tree.join(".scratch").join("mine");
        let now = now_ms();
        assert!(sweep(&tree, ".scratch", &mine, now + 6 * day).is_empty());
        assert!(sweep(&tree, "kept", &mine, now + 8 * day).is_empty());
        let gone = sweep(&tree, ".scratch", &mine, now + 8 * day);
        assert_eq!(
            gone,
            [tree.join(".scratch").join("old").display().to_string()]
        );
        assert_eq!(names(scratches(&tree, ".scratch")), ["mine"]);
        assert!(tree.join("kept/theirs/c.txt").is_file());

        assert_eq!(scratch_folder(""), ".scratch");
        assert_eq!(scratch_folder(" tmp/ask/ "), "tmp/ask");
        let _ = std::fs::remove_dir_all(tree);
    }
}
