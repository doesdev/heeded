//! What a session owes: the pure part of the gate, with no files and no
//! git, so that every rule here can be tested from a table.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::consts::{MARKER, SCRATCH_DAYS};
use crate::paths::{resolve, within};
use crate::snapshot::Snapshot;

pub const OUTSIDE: &str = "outside";
pub const UNTRACKED: &str = "untracked";

const ASK: &str = "Rewrite it before stopping, using the heeded:handoff skill: \
what this session did, what it left open, and what comes next. `heeded handoff` writes \
it, from a file (`--from <file>`) or stdin, also where an edit tool is kept out of that folder.";
const LISTED: usize = 20;
const AGENT_TTL: f64 = 6.0 * 60.0 * 60.0 * 1000.0;

/// One move: a tool call that changed the repo.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Entry {
    pub tool: String,
    pub what: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub handoff: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct State {
    pub stamped: bool,
    pub last: Snapshot,
    pub pending: Vec<Entry>,
    pub blocks: u64,
    pub agents: BTreeMap<String, f64>,
    pub sides: BTreeMap<String, Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    /// Has this session been told it shares its checkout.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub warned: bool,
    /// Set while the session is read only in its checkout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<Reading>,
}

/// A session that is read only: it owes no handoff while it leaves the
/// checkout as it found it. What it changes is held here and not
/// journaled, to be put back or, once it switches to write, handed off.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Reading {
    /// The folder its throwaway files go in, which git does not see.
    pub scratch: String,
    pub changed: Vec<Entry>,
    /// How the checkout looked before the first of `changed`, while it
    /// can still be seen put back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clean: Option<Clean>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Clean {
    pub head: Option<String>,
    pub tree: Option<String>,
}

impl State {
    /// Read only, with nothing changed that is still to be put back.
    pub fn reads(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|reading| reading.changed.is_empty())
    }

    /// Ends reading. What the session changed while read only is owed a
    /// handoff from here on, as any other move is.
    pub fn writes(&mut self) -> Vec<Entry> {
        let held = self
            .reading
            .take()
            .map_or_else(Vec::new, |reading| reading.changed);
        self.pending.extend(held.clone());

        held
    }
}

pub fn open(now: &Snapshot) -> State {
    State {
        stamped: now.handoff.is_some(),
        last: now.clone(),
        ..State::default()
    }
}

fn text(input: &Value, key: &str) -> String {
    input
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn relative(root: &str, file: &str) -> String {
    if file.is_empty() {
        return String::new();
    }

    let here = std::env::current_dir().unwrap_or_default();

    within(Path::new(root), &resolve(&here, file))
}

// the program a command starts, past any `NAME=value` before it, and only
// when it looks like a program name and not like a value
fn program_of(command: &str) -> Option<String> {
    let word = command
        .split_whitespace()
        .find(|word| !word.contains('='))?;
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let plain = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));

    (plain && !name.is_empty() && name.len() <= 32).then(|| format!("{name} ..."))
}

// commands can carry secrets, so only the description is kept, or with
// none the program's name
pub fn to_move(tool: &str, input: &Value, root: &str) -> Entry {
    let what = match tool {
        "Edit" | "Write" => relative(root, &text(input, "file_path")),
        "NotebookEdit" => relative(root, &text(input, "notebook_path")),
        "Bash" | "PowerShell" => Some(text(input, "description"))
            .filter(|said| !said.trim().is_empty())
            .or_else(|| program_of(&text(input, "command")))
            .unwrap_or_default(),
        _ => String::new(),
    };

    Entry {
        tool: tool.to_string(),
        what,
        ..Entry::default()
    }
}

/// Compares a snapshot with the last one; a change is one journal entry.
/// `now.side` is a worktree a subagent is in: work there is this
/// session's too. `moved` is HEAD moving onto commits with work in them.
/// A checkout that changed branch has another stream's handoff: a
/// different file is neither a write to the old one nor its loss.
/// A read-only session's change is held and makes no entry: with the
/// checkout back as it was, it was never made.
pub fn track(state: &State, now: &Snapshot, mv: Entry, moved: bool) -> (State, Option<Entry>) {
    let last = &state.last;
    let same = now.file == last.file;
    let wrote = same && now.handoff.is_some() && now.handoff != last.handoff;
    let lost = same && now.handoff.is_none() && last.handoff.is_some();
    let aside = now
        .side
        .as_ref()
        .is_some_and(|side| state.sides.get(&side.root) != Some(&side.tree));
    let worked = lost || now.tree != last.tree || moved || aside;
    let stamped = state.stamped || wrote || (!same && now.handoff.is_some());
    let mut next = State {
        stamped,
        last: now.clone(),
        ..state.clone()
    };

    if let Some(side) = &now.side {
        next.sides.insert(side.root.clone(), side.tree.clone());
    }
    if !stamped || (!wrote && !worked) {
        return (next, None);
    }

    let entry = Entry {
        handoff: wrote,
        ..mv
    };
    if wrote {
        next.pending.clear();
        return (next, Some(entry));
    }
    if entry.tool == OUTSIDE {
        return (next, Some(entry));
    }
    let Some(reading) = next.reading.as_mut() else {
        next.pending.push(entry.clone());
        return (next, Some(entry));
    };

    // a lost handoff or work in a side worktree cannot be seen put back
    let seen = !lost && !aside;
    if reading.changed.is_empty() {
        reading.clean = seen.then(|| Clean {
            head: last.head.clone(),
            tree: last.tree.clone(),
        });
    } else if !seen {
        reading.clean = None;
    }
    let back = seen
        && reading
            .clean
            .as_ref()
            .is_some_and(|clean| clean.head == now.head && clean.tree == now.tree);
    if back {
        reading.changed.clear();
        reading.clean = None;
    } else {
        reading.changed.push(entry);
    }

    (next, None)
}

/// Subagents still out, ignoring any whose stop was never seen.
pub fn live(agents: &BTreeMap<String, f64>, at: f64) -> usize {
    agents.values().filter(|ts| at - **ts < AGENT_TTL).count()
}

pub fn decide(state: &State, now: &Snapshot, out: usize) -> (bool, &'static str) {
    if !state.stamped {
        return (false, "unstamped");
    }
    if now.notes.is_none() {
        return (true, "marker-missing");
    }
    if now.handoff.is_none() {
        return (true, "handoff-missing");
    }
    let strayed = state.reading.is_some() && !state.reads();
    if (!state.pending.is_empty() || strayed) && out > 0 {
        return (false, "agents-out");
    }
    if !state.pending.is_empty() {
        return (true, "handoff-stale");
    }
    if strayed {
        return (true, "read-only");
    }

    (false, "current")
}

/// The moves as a list, newest twenty, with a count of the rest.
pub fn list<'a>(moves: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let moves: Vec<_> = moves.into_iter().collect();
    let start = moves.len().saturating_sub(LISTED);
    let mut lines: Vec<String> = Vec::new();

    if start > 0 {
        lines.push(format!("- ({start} earlier)"));
    }
    for (tool, what) in &moves[start..] {
        let sep = if what.is_empty() { "" } else { " " };
        lines.push(format!("- {tool}{sep}{what}"));
    }

    lines.join("\n")
}

pub fn listed(entries: &[Entry]) -> String {
    list(
        entries
            .iter()
            .map(|entry| (entry.tool.as_str(), entry.what.as_str())),
    )
}

/// Journal lines as a list; where more than one session made them, each
/// says whose it is.
pub fn listed_values(entries: &[Value]) -> String {
    let field = |entry: &'_ Value, key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let first = entries.first().map(|entry| field(entry, "session"));
    let mixed = entries
        .iter()
        .any(|entry| Some(field(entry, "session")) != first);
    let tool = |entry: &Value| {
        let tool = field(entry, "tool");
        let session = field(entry, "session");
        let short: String = session.chars().take(8).collect();

        match (mixed, short.is_empty()) {
            (false, _) => tool,
            (true, true) => format!("[no session] {tool}"),
            (true, false) => format!("[session {short}] {tool}"),
        }
    };
    let pairs: Vec<(String, String)> = entries
        .iter()
        .map(|entry| (tool(entry), field(entry, "what")))
        .collect();

    list(
        pairs
            .iter()
            .map(|(tool, what)| (tool.as_str(), what.as_str())),
    )
}

/// `stamp` is the checkout whose marker is, or was, in force.
pub fn reason_for(why: &str, stamp: &str, file: &str, pending: &[Entry]) -> String {
    match why {
        "marker-missing" => format!(
            "{} is gone, and it is what opts this repo in to heeded. Put it back \
before stopping, unless the owner asked for this repo to opt out.",
            Path::new(stamp).join(MARKER).display()
        ),
        "handoff-missing" => format!("{file} is gone. {ASK}"),
        _ => format!(
            "This session changed the repo after the last write to {file}. {ASK}\nMoves since:\n{}",
            listed(pending)
        ),
    }
}

const SWITCH: &str = "`heeded stream write` to go on in this checkout, or `heeded stream \
start <branch>` for a worktree of its own, which is the one to take while another session \
is at work here";

/// What a read-only session is refused with at stop, having changed the
/// repo: put it back, or own it.
pub fn strayed_reason(reading: &Reading) -> String {
    format!(
        "This session is read only here, and it changed the repo. Put back what it changed; \
anything worth keeping for now goes in {}, which git does not see. Or, if the user wants the \
change kept, switch to write and hand it off: {SWITCH}.\nChanged:\n{}",
        reading.scratch,
        listed(&reading.changed)
    )
}

/// What a session is told when it becomes read only, and at each start
/// while it is.
pub fn reading_note(scratch: &str) -> String {
    format!(
        "heeded: this session is read only in this checkout: it is here to look, to run \
things and to answer, and it owes no handoff so long as it leaves the checkout as it found \
it. Anything it writes goes in {scratch}, which git does not see and heeded throws away \
once it has gone {SCRATCH_DAYS} days unwritten. Edits anywhere else in the repo are refused, \
and so is a commit. A change one of its commands makes is asked for at stop: put it back. To \
change the repo, when the user asks for that, switch to write first: {SWITCH}. From then on \
the session owes a handoff as any other does."
    )
}

/// What a read-only session is refused an edit or a commit with.
pub fn reading_refusal(what: &str, scratch: &str) -> String {
    format!(
        "heeded: this session is read only here, and that rules out {what}. What it needs \
to write goes in {scratch}. To change the repo, when the user asks for that, switch to \
write first: {SWITCH}."
    )
}

/// Told at each stop to the user of a session whose worktree was removed
/// and that has no other checkout to go back to.
pub fn homeless_note(tree: &str, owed: usize) -> String {
    let owing = match owed {
        0 => String::new(),
        1 => " It had not handed off 1 move.".to_string(),
        n => format!(" It had not handed off {n} moves."),
    };

    format!(
        "heeded: the worktree this session was started in, {tree}, was removed.{owing} \
Nothing it does from here on is logged or asked for. Start a session in a checkout that is \
still there to go on."
    )
}

/// What a refusal adds when the one before it changed nothing: the session
/// may be unable to do what is asked, and saying it again will not help.
/// `left` is how many refusals are still to come after this one.
pub fn again_note(left: u64) -> String {
    let until = match left {
        0 => "This is the last refusal".to_string(),
        1 => "heeded lets go after 1 more refusal".to_string(),
        n => format!("heeded lets go after {n} more refusals"),
    };

    format!(
        "Refused again. If something keeps you from doing this, do not \
work around it: tell the user what it was and what it said. {until}."
    )
}

const RECORDS: &str = "decisions/ holds one record per decision; `heeded decision \"<title>\"` \
starts the next one, numbered past every branch's, and `--from <file>` gives it its text.";

pub fn notes_note(notes: &str, private: Option<&str>, oracle: &str) -> String {
    let Some(private) = private else {
        return format!(
            "heeded: this repo's working notes are in {notes}. Before anything else read \
handoff.md there (what the last session did and left open) and plan.md (current \
intent). {RECORDS} `{oracle}` is the oracle."
        );
    };

    format!(
        "heeded: this repo's working notes are in {notes}, its private notes in {private}. \
Before anything else read handoff.md in the private notes (what the last session did and \
left open) and plan.md in the notes (current intent). {RECORDS} The private notes never go \
into git; what must not be published goes there. `{oracle}` is the oracle."
    )
}

/// What a session in a linked worktree is told in place of `notes_note`:
/// which handoff is its own, and that the project's is only to be read.
pub fn stream_note(now: &Snapshot, fresh: bool, oracle: &str) -> String {
    let said = |text: &Option<String>| text.clone().unwrap_or_default();
    let (name, file) = (said(&now.stream), said(&now.file));
    let on = match &now.branch {
        Some(branch) => format!("on branch {branch}"),
        None => "on no branch".to_string(),
    };
    let first = if fresh {
        format!(
            "No session has handed off here yet: {file} is a blank heeded just wrote. \
Before anything else read {} for where the project stood when this stream began",
            said(&now.trunk)
        )
    } else {
        format!(
            "Before anything else read {file} (what the last session of this stream did \
and left open)"
        )
    };

    format!(
        "heeded: this checkout is a stream of its own, `{name}`, {on}: one line of work, \
with its own handoff, beside whatever else is under way in this repo. {first}, and plan.md \
in {} (current intent). Write this stream's handoff, with `heeded handoff`, and never the \
project's ({}); that one is the main checkout's, and takes this stream's open ends when its branch is merged. \
{RECORDS} `{oracle}` is the oracle.",
        said(&now.notes),
        said(&now.trunk)
    )
}

/// Said once to a session that shares its checkout with one at work.
pub fn shared_note(others: &[String]) -> String {
    let who: Vec<String> = others
        .iter()
        .map(|id| id.chars().take(8).collect())
        .collect();

    format!(
        "heeded: another session ({}) is at work in this checkout right now. Two sessions \
changing one checkout cannot tell their work apart, and neither can trust the oracle's \
answer. Reading here is fine. To change anything, do it in a worktree of your own (`git \
worktree add <folder> -b <branch>`, or Claude Code's `--worktree`): each worktree is a \
stream with its own handoff, and `heeded streams` lists them.",
        who.join(", ")
    )
}

/// The owner's own additions, from config; one line stays inline.
pub fn directives_note(directives: &[(String, String)]) -> String {
    if directives.is_empty() {
        return String::new();
    }

    let items: Vec<String> = directives
        .iter()
        .map(|(name, said)| {
            let sep = if said.contains('\n') { "\n" } else { " " };
            format!("- **{name}**:{sep}{said}")
        })
        .collect();

    format!(
        "heeded: the owner's standing directives, from their config. A repo's own \
instructions can add to these, not loosen them.\n{}",
        items.join("\n")
    )
}

pub fn leftover_note(file: &str, moves: &[Value]) -> String {
    format!(
        "heeded: earlier sessions changed this repo after {file} was last written, so \
it may not describe the current state. Moves since:\n{}",
        listed_values(moves)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Side;

    fn at(handoff: Option<&str>, tree: &str) -> Snapshot {
        Snapshot {
            handoff: handoff.map(str::to_string),
            tree: Some(tree.to_string()),
            notes: Some("n".to_string()),
            ..Snapshot::default()
        }
    }

    fn edit() -> Entry {
        Entry {
            tool: "Edit".into(),
            what: "a.js".into(),
            ..Entry::default()
        }
    }

    fn human() -> Entry {
        Entry {
            tool: OUTSIDE.into(),
            ..Entry::default()
        }
    }

    #[test]
    fn track_turns_snapshot_changes_into_journal_entries() {
        let cases = [
            (
                "nothing changed",
                at(Some("a"), "x"),
                at(Some("a"), "x"),
                edit(),
                None,
                0,
            ),
            (
                "work is owed a handoff",
                at(Some("a"), "x"),
                at(Some("a"), "y"),
                edit(),
                Some(false),
                1,
            ),
            (
                "a handoff write settles up",
                at(Some("a"), "x"),
                at(Some("b"), "x"),
                edit(),
                Some(true),
                0,
            ),
            (
                "both at once settles up",
                at(Some("a"), "x"),
                at(Some("b"), "y"),
                edit(),
                Some(true),
                0,
            ),
            (
                "losing the handoff is work",
                at(Some("a"), "x"),
                at(None, "x"),
                edit(),
                Some(false),
                1,
            ),
            (
                "human work is not owed",
                at(Some("a"), "x"),
                at(Some("a"), "y"),
                human(),
                Some(false),
                0,
            ),
            (
                "unstamped repos stay quiet",
                at(None, "x"),
                at(None, "y"),
                edit(),
                None,
                0,
            ),
            (
                "a new handoff stamps the repo",
                at(None, "x"),
                at(Some("a"), "x"),
                edit(),
                Some(true),
                0,
            ),
        ];

        for (name, last, now, mv, handoff, owed) in cases {
            let (state, entry) = track(&open(&last), &now, mv, false);

            assert_eq!(entry.map(|entry| entry.handoff), handoff, "{name}");
            assert_eq!(state.pending.len(), owed, "{name}");
            assert_eq!(state.last, now, "{name}");
        }
    }

    #[test]
    fn track_clears_what_was_owed_once_the_handoff_is_written() {
        let steps = [
            (at(Some("a"), "y"), 1),
            (at(Some("a"), "z"), 2),
            (at(Some("b"), "z"), 0),
            (at(Some("b"), "w"), 1),
        ];
        let mut state = open(&at(Some("a"), "x"));

        for (now, owed) in steps {
            state = track(&state, &now, edit(), false).0;
            assert_eq!(state.pending.len(), owed);
        }
    }

    #[test]
    fn track_owes_a_handoff_for_commits_with_work_in_them() {
        let state = open(&at(Some("a"), "x"));
        let (state, entry) = track(&state, &at(Some("a"), "x"), edit(), true);

        assert_eq!(entry.map(|entry| entry.handoff), Some(false));
        assert_eq!(state.pending.len(), 1);
        assert_eq!(
            track(&state, &at(Some("b"), "x"), edit(), true)
                .0
                .pending
                .len(),
            0
        );
    }

    #[test]
    fn track_sees_work_in_a_side_worktree() {
        let side = |tree: &str| {
            Some(Side {
                root: "w".into(),
                tree: Some(tree.into()),
            })
        };
        let mut now = at(Some("a"), "x");
        let state = open(&now);

        now.side = side("1");
        let (state, entry) = track(&state, &now, edit(), false);
        assert!(entry.is_some());

        let (state, entry) = track(&state, &now, edit(), false);
        assert!(entry.is_none());

        now.side = side("2");
        assert_eq!(track(&state, &now, edit(), false).0.pending.len(), 2);
    }

    fn reader(last: &Snapshot) -> State {
        State {
            reading: Some(Reading {
                scratch: "s".into(),
                ..Reading::default()
            }),
            ..open(last)
        }
    }

    #[test]
    fn track_holds_a_readers_change_until_it_is_put_back() {
        let held = |state: &State| state.reading.as_ref().map(|reading| reading.changed.len());
        let state = reader(&at(Some("a"), "x"));
        assert!(state.reads());

        // held, not journaled, and not owed a handoff
        let (state, entry) = track(&state, &at(Some("a"), "y"), edit(), false);
        assert_eq!(
            (entry, held(&state), state.pending.len()),
            (None, Some(1), 0)
        );
        assert!(!state.reads());
        assert_eq!(decide(&state, &at(Some("a"), "y"), 0), (true, "read-only"));
        assert_eq!(
            decide(&state, &at(Some("a"), "y"), 1),
            (false, "agents-out")
        );

        // further off, then back as it was found: it was never made
        let (state, _) = track(&state, &at(Some("a"), "z"), edit(), false);
        assert_eq!(held(&state), Some(2));
        let (back, entry) = track(&state, &at(Some("a"), "x"), edit(), false);
        assert_eq!((entry, held(&back)), (None, Some(0)));
        assert_eq!(decide(&back, &at(Some("a"), "x"), 0), (false, "current"));

        // the human's change is the human's, and journaled as ever
        let (after, entry) = track(&back, &at(Some("a"), "h"), human(), false);
        assert!(entry.is_some() && after.reads());

        // switched to write, what it changed is owed like any other move
        let mut writer = state.clone();
        assert_eq!(writer.writes().len(), 2);
        assert_eq!((writer.pending.len(), writer.reading.clone()), (2, None));
        assert_eq!(
            decide(&writer, &at(Some("a"), "z"), 0),
            (true, "handoff-stale")
        );

        // a commit is a change too, and only the old HEAD undoes it
        let on = |head: &str| Snapshot {
            head: Some(head.to_string()),
            ..at(Some("a"), "x")
        };
        let (moved, _) = track(&reader(&on("1")), &on("2"), edit(), true);
        assert_eq!(held(&moved), Some(1));
        assert!(track(&moved, &on("1"), edit(), true).0.reads());
    }

    #[test]
    fn track_cannot_see_a_side_worktree_put_back() {
        let mut now = at(Some("a"), "x");
        let state = reader(&now);

        now.side = Some(Side {
            root: "w".into(),
            tree: Some("1".into()),
        });
        let (state, _) = track(&state, &now, edit(), false);
        let reading = state.reading.clone().unwrap();
        assert_eq!((reading.changed.len(), reading.clean), (1, None));

        // the checkout itself changing and changing back settles nothing
        let (state, _) = track(&state, &at(Some("a"), "y"), edit(), false);
        let (state, _) = track(&state, &at(Some("a"), "x"), edit(), false);
        assert_eq!(state.reading.unwrap().changed.len(), 3);
    }

    #[test]
    fn a_reader_with_a_debt_still_settles_it_with_a_handoff() {
        let mut state = reader(&at(Some("a"), "x"));
        state.pending.push(edit());

        assert_eq!(
            decide(&state, &at(Some("a"), "x"), 0),
            (true, "handoff-stale")
        );
        let (state, entry) = track(&state, &at(Some("b"), "x"), edit(), false);
        assert_eq!(entry.map(|entry| entry.handoff), Some(true));
        assert!(state.pending.is_empty() && state.reads());
    }

    #[test]
    fn decide_covers_every_state() {
        let owed = vec![Entry {
            handoff: false,
            ..edit()
        }];
        let state = |stamped: bool, pending: &Vec<Entry>| State {
            stamped,
            pending: pending.clone(),
            ..State::default()
        };
        let none = vec![];
        let missing = Snapshot {
            notes: None,
            ..at(Some("a"), "x")
        };
        let cases = [
            (state(false, &none), at(None, "x"), 0, false, "unstamped"),
            (
                state(true, &none),
                at(None, "x"),
                0,
                true,
                "handoff-missing",
            ),
            (
                state(true, &owed),
                at(Some("a"), "x"),
                0,
                true,
                "handoff-stale",
            ),
            (state(true, &none), at(Some("a"), "x"), 0, false, "current"),
            (
                state(true, &none),
                missing.clone(),
                0,
                true,
                "marker-missing",
            ),
            (state(false, &none), missing, 0, false, "unstamped"),
            (
                state(true, &owed),
                at(Some("a"), "x"),
                1,
                false,
                "agents-out",
            ),
            (state(true, &none), at(Some("a"), "x"), 2, false, "current"),
            (
                state(true, &owed),
                at(None, "x"),
                2,
                true,
                "handoff-missing",
            ),
        ];

        for (state, now, out, block, why) in cases {
            assert_eq!(decide(&state, &now, out), (block, why), "{why}");
        }
    }

    #[test]
    fn live_drops_agents_never_seen_to_stop() {
        let hour = 3_600_000.0;
        let at = 100.0 * hour;
        let agents = |ages: &[f64]| {
            ages.iter()
                .enumerate()
                .map(|(i, age)| (i.to_string(), at - age * hour))
                .collect()
        };

        assert_eq!(live(&BTreeMap::new(), at), 0);
        assert_eq!(live(&agents(&[1.0, 5.0]), at), 2);
        assert_eq!(live(&agents(&[1.0, 7.0]), at), 1);
    }

    #[test]
    fn to_move_names_files_and_never_keeps_a_command() {
        let root = if cfg!(windows) { "C:\\root" } else { "/root" };
        let file = format!("{root}/lib/a.js");
        let cases = [
            ("Edit", serde_json::json!({ "file_path": file }), "lib/a.js"),
            (
                "Write",
                serde_json::json!({ "file_path": file }),
                "lib/a.js",
            ),
            (
                "NotebookEdit",
                serde_json::json!({ "notebook_path": file }),
                "lib/a.js",
            ),
            (
                "Bash",
                serde_json::json!({ "command": "TOKEN=abc curl", "description": "Fetch it" }),
                "Fetch it",
            ),
            (
                "Bash",
                serde_json::json!({ "command": "TOKEN=abc curl" }),
                "curl ...",
            ),
            (
                "PowerShell",
                serde_json::json!({ "command": "x", "description": "Run it" }),
                "Run it",
            ),
            (
                "Bash",
                serde_json::json!({ "command": "TOKEN=abc /usr/bin/git commit -m x" }),
                "git ...",
            ),
            (
                "PowerShell",
                serde_json::json!({ "command": "C:\\tools\\npm.cmd test", "description": " " }),
                "npm.cmd ...",
            ),
            (
                "Bash",
                serde_json::json!({ "command": "$(cat key) | curl" }),
                "",
            ),
            ("SomethingNew", serde_json::json!({ "anything": 1 }), ""),
            ("Edit", Value::Null, ""),
        ];

        for (tool, input, what) in cases {
            assert_eq!(to_move(tool, &input, root).what, what, "{tool}");
        }
    }

    #[test]
    fn list_shows_the_newest_twenty() {
        let moves: Vec<(String, String)> = (0..22)
            .map(|i| ("Edit".to_string(), format!("{i}.txt")))
            .collect();
        let shown = list(moves.iter().map(|(a, b)| (a.as_str(), b.as_str())));

        assert!(shown.starts_with("- (2 earlier)\n- Edit 2.txt"));
        assert!(shown.ends_with("- Edit 21.txt"));
        assert_eq!(list([("Bash", "")]), "- Bash");
    }

    #[test]
    fn listed_values_says_whose_moves_once_sessions_mix() {
        let mv = |session: &str, what: &str| serde_json::json!({ "session": session, "tool": "Edit", "what": what });
        let cases = [
            (vec![mv("aaaaaaaa-1", "a.js")], "- Edit a.js"),
            (
                vec![mv("aaaaaaaa-1", "a.js"), mv("bbbbbbbb-2", "b.js")],
                "- [session aaaaaaaa] Edit a.js\n- [session bbbbbbbb] Edit b.js",
            ),
            (
                vec![
                    mv("aaaaaaaa-1", "a.js"),
                    serde_json::json!({ "tool": "Bash" }),
                ],
                "- [session aaaaaaaa] Edit a.js\n- [no session] Bash",
            ),
            (vec![], ""),
        ];

        for (entries, shown) in cases {
            assert_eq!(listed_values(&entries), shown);
        }
    }
}
