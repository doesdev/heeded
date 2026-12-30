//! The gate, with no idea which harness is asking: an event comes in, and
//! what to say comes out.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::clock::{iso, now_ms};
use crate::consts::{JOURNAL_MAX, MAX_BLOCKS};
use crate::git::{root_and_main, root_of};
use crate::harness::{Event, Outcome};
use crate::journal::{Journal, unhanded};
use crate::notes::checkout_top;
use crate::paths::{clean, within};
use crate::presence::{Calls, Other, Presence};
use crate::session::{
    Entry, OUTSIDE, Reading, State, UNTRACKED, again_note, decide, directives_note, homeless_note,
    leftover_note, listed, live, notes_note, open, reading_note, reason_for, shared_note,
    strayed_reason, stream_note, to_move, track,
};
use crate::settings::{directives_of, oracle_of, settings_for};
use crate::snapshot::{Snapshot, checkout_of, hash_file, moved, ours_of, project_side, snapshot};
use crate::store::Store;
use crate::streams;

fn plain(tool: &str) -> Entry {
    Entry {
        tool: tool.to_string(),
        ..Entry::default()
    }
}

fn saved(store: &Store, id: &str) -> Option<State> {
    store
        .load(id)
        .and_then(|saved| serde_json::from_value(saved).ok())
}

fn line_of(session: Option<&str>, entry: &Entry) -> Value {
    let mut line = Map::new();
    line.insert("ts".into(), json!(iso(now_ms())));
    if let Some(session) = session {
        line.insert("session".into(), json!(session));
    }
    if let Ok(Value::Object(fields)) = serde_json::to_value(entry) {
        line.extend(fields);
    }

    Value::Object(line)
}

fn call_of(event: &Event) -> String {
    event.call.clone().unwrap_or_else(|| "-".to_string())
}

/// One event's view of one session: the repo as it is now, and where the
/// session's state and journal live.
struct Turn<'a> {
    store: &'a Store,
    home: &'a Path,
    id: String,
    session: Option<String>,
    checkout: Option<String>,
    saved: Option<State>,
    calls: Calls,
    journal: Journal,
    now: Snapshot,
    /// Other sessions that may have changed this checkout since this one
    /// last looked.
    others: Vec<Other>,
    /// This event found a stream with no handoff and wrote a blank one.
    fresh: bool,
}

impl Turn<'_> {
    fn load(&self) -> State {
        self.saved.clone().unwrap_or_else(|| self.first())
    }

    // a session kept in a worktree starts knowing how the main checkout
    // looks, so only a change there is its work
    fn first(&self) -> State {
        let mut state = State {
            checkout: self.checkout.clone(),
            ..open(&self.now)
        };
        if let (Some(_), Some(main)) = (&self.checkout, &self.now.main) {
            let side = project_side(Path::new(main));
            state.sides.insert(side.root, side.tree);
        }

        state
    }

    // as the session's state stands once this event has been answered
    fn reads(&self) -> bool {
        saved(self.store, &self.id).is_some_and(|state| state.reads())
    }

    fn save(&self, state: &State) {
        self.store.save(
            &self.id,
            &serde_json::to_value(state).unwrap_or(Value::Null),
        );
    }

    fn log(&self, entry: &Entry) {
        self.journal
            .append(&line_of(self.session.as_deref(), entry));
    }

    // whatever changed since `state` last looked is one move, `mv`
    fn settle(&self, state: State, mv: Entry) -> State {
        let (last, now) = (&state.last, &self.now);
        let moved = moved(
            Path::new(&now.root),
            last.head.as_deref(),
            now.head.as_deref(),
            &ours_of(now),
        );
        let (state, entry) = track(&state, now, mv, moved);

        if let Some(entry) = entry.filter(|_| self.now.journal.is_some()) {
            self.log(&entry);
        }
        self.save(&state);

        state
    }

    // whatever changed since `state` last looked was someone else's: it is
    // neither this session's move nor, if it wrote the handoff, its handoff
    fn adopt(&self, state: State) -> State {
        let mut state = State {
            last: self.now.clone(),
            ..state
        };
        if let Some(side) = &self.now.side {
            state.sides.insert(side.root.clone(), side.tree.clone());
        }
        self.save(&state);

        state
    }

    // between this session's turns a change is the human's, unless another
    // session is at work here, when there is no telling whose it is
    fn idle(&self) -> State {
        let state = self.load();
        self.calls.clear();

        if self.others.is_empty() {
            self.settle(state, plain(OUTSIDE))
        } else {
            self.adopt(state)
        }
    }

    // said once, the first time another session is found mid-turn here
    fn shared(&self, state: &State) -> String {
        let busy: Vec<String> = self
            .others
            .iter()
            .filter(|other| other.busy)
            .map(|other| other.name.clone())
            .collect();
        // one that is read only has been told what it may do here
        if busy.is_empty() || state.warned || !state.stamped || state.reading.is_some() {
            return String::new();
        }
        self.save(&State {
            warned: true,
            ..state.clone()
        });

        shared_note(&busy)
    }

    fn start(&self) -> Outcome {
        let state = self.idle();
        let Some(notes) = self.now.notes.as_deref().filter(|_| state.stamped) else {
            return Outcome::default();
        };

        self.journal.trim(JOURNAL_MAX);
        let left = unhanded(&self.journal.read(), self.session.as_deref());
        let file = self.now.file.as_deref().unwrap_or("");
        let stamp = self.now.stamp.as_deref().unwrap_or(&self.now.root);
        let settings = settings_for(Path::new(stamp), self.home);
        let oracle = oracle_of(&settings);
        let private = Path::new(file)
            .parent()
            .map(|dir| dir.display().to_string())
            .filter(|dir| dir != notes);
        let parts = [
            if self.now.stream.is_some() {
                stream_note(&self.now, self.fresh, oracle)
            } else {
                notes_note(notes, private.as_deref(), oracle)
            },
            directives_note(&directives_of(&settings)),
            if left.is_empty() {
                String::new()
            } else {
                leftover_note(file, &left)
            },
            streams::brief(&self.now),
            state
                .reading
                .as_ref()
                .map_or_else(String::new, |reading| reading_note(&reading.scratch)),
            self.shared(&state),
        ];
        let context: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();

        Outcome {
            context: Some(context.join("\n")),
            ..Outcome::default()
        }
    }

    fn prompt(&self) -> Outcome {
        let state = self.idle();

        Outcome {
            context: Some(self.shared(&state)).filter(|note| !note.is_empty()),
            ..Outcome::default()
        }
    }

    // a call marked before it ran is judged against that mark: with another
    // session at work here, only what changed while it ran is this session's.
    // Unmarked, there is no telling who wrote the handoff, unless the call
    // was an edit of it (`wrote`): the work is taken on, the write is not.
    fn tool(&self, call: &str, mv: Entry, wrote: bool) -> State {
        let mut state = self.load();
        // a mark from before the session moved to this checkout is of the
        // one it left, and no measure of what the call did here
        let marked = self
            .calls
            .end(call)
            .filter(|before| before.root == self.now.root);
        match marked {
            Some(before) => state.last = before,
            None if !self.others.is_empty() && !wrote => {
                state.last.handoff = self.now.handoff.clone();
            }
            None => {}
        }
        // whatever else changed since a read-only session last looked is
        // someone else's doing
        if let Some(reading) = &state.reading
            && !self.strays(reading, &mv)
        {
            state.last.head = self.now.head.clone();
            state.last.tree = self.now.tree.clone();
        }

        self.settle(state, mv)
    }

    // can this call of a read-only session's have changed the repo. A
    // command can, and alone in the checkout it was marked, so that only
    // what changed while it ran is counted. An edit can if it was of a
    // file in the repo and not in the session's scratch, which the guard
    // refuses where the harness asks first. Beside a session that writes
    // here there is no telling whose a change is, and it is the writer's
    // to notice.
    fn strays(&self, reading: &Reading, mv: &Entry) -> bool {
        if !self.others.is_empty() {
            return false;
        }
        if matches!(mv.tool.as_str(), "Bash" | "PowerShell") {
            return true;
        }
        let scratch = within(Path::new(&self.now.root), Path::new(&reading.scratch));
        let ours = mv.what == scratch || mv.what.starts_with(&format!("{scratch}/"));

        !mv.what.is_empty() && !mv.what.starts_with("..") && !ours
    }

    // `heeded stream read` and `heeded stream write` each leave a pass for
    // the checkout they were run in. The session whose command it was
    // takes it: read only from here on, or back to writing, when what it
    // changed while read only is owed like any other move. `heeded stream
    // start` leaves the second as well: the guard runs before a session's
    // first edit in its new worktree has moved it there.
    fn switch(&self, state: State, event: &Event) {
        let shell = matches!(event.tool.as_deref(), Some("Bash" | "PowerShell"));
        let words: Vec<&str> = event
            .input
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .split_whitespace()
            .collect();
        let asked = |verb: &str| words.windows(2).any(|pair| pair == ["stream", verb]);
        if !shell || event.agent.is_some() {
            return;
        }

        let root = Path::new(&self.now.root);
        let pass = |kind: &str| asked(kind).then(|| streams::take(root, kind)).flatten();
        if let Some(scratch) =
            pass(streams::READ).and_then(|pass| pass["scratch"].as_str().map(str::to_string))
        {
            let reading = Reading {
                scratch,
                ..state.reading.clone().unwrap_or_default()
            };
            self.save(&State {
                reading: Some(reading),
                ..state
            });
        } else if state.reading.is_some()
            && (asked(streams::WRITE) || asked("start"))
            && streams::take(root, streams::WRITE).is_some()
        {
            let mut state = state;
            for held in state.writes() {
                if self.now.journal.is_some() {
                    self.log(&held);
                }
            }
            self.save(&state);
        }
    }

    // what the turn's end finds changed is settled; nothing is asked
    fn end(&self) -> State {
        let state = self.load();
        // every call that began has ended, so with another session at
        // work here what changed since the last one is not this session's
        let done = self.calls.clear();
        // a read-only session is held to its own calls: what changed
        // outside them is the human's, or a writer's
        let reads = state.reading.is_some();
        let state: State = if reads && (done || !self.others.is_empty()) {
            self.adopt(state)
        } else if self.others.is_empty() {
            self.settle(state, plain(UNTRACKED))
        } else if done {
            self.adopt(state)
        } else {
            // a call never came back, so the work may be this session's;
            // a handoff written meanwhile is not taken for its own
            let mut state = state;
            state.last.handoff = self.now.handoff.clone();
            self.settle(state, plain(UNTRACKED))
        };

        state
    }

    fn stop(&self) -> Outcome {
        let state = self.end();
        let (block, why) = decide(&state, &self.now, live(&state.agents, now_ms() as f64));

        if !block {
            if state.blocks > 0 {
                self.save(&State { blocks: 0, ..state });
            }
            return Outcome::default();
        }

        let file = self.now.file.as_deref();
        let strayed = state.reading.as_ref().filter(|_| why == "read-only");
        if state.blocks >= MAX_BLOCKS {
            let notice = match strayed {
                Some(reading) => format!(
                    "heeded: a read-only session stopped after {MAX_BLOCKS} refusals with what \
it changed still in the repo:\n{}",
                    listed(&reading.changed)
                ),
                None => format!(
                    "heeded: stopped without a handoff after {MAX_BLOCKS} refusals ({why}). {} is out of date.",
                    file.unwrap_or("It")
                ),
            };
            return Outcome {
                notice: Some(notice),
                ..Outcome::default()
            };
        }

        let stamp = self.now.main.as_deref().unwrap_or(&self.now.root);
        let mut refusal = match strayed {
            Some(reading) => strayed_reason(reading),
            None => reason_for(why, stamp, file.unwrap_or("undefined"), &state.pending),
        };
        if state.blocks > 0 {
            refusal = format!("{refusal}\n{}", again_note(MAX_BLOCKS - state.blocks - 1));
        }
        self.save(&State {
            blocks: state.blocks + 1,
            ..state
        });

        Outcome {
            refusal: Some(refusal),
            ..Outcome::default()
        }
    }

    // a subagent's moves arrive under this session's id, so all that is
    // kept is whether it is still out, and where its worktree started
    fn agent(&self, agent: &str, out: bool) -> Outcome {
        let mut state = self.load();

        if let Some(side) = &self.now.side {
            state.sides.insert(side.root.clone(), side.tree.clone());
        }
        if out {
            state.agents.insert(agent.to_string(), now_ms() as f64);
        } else {
            state.agents.remove(agent);
        }
        self.save(&state);

        Outcome::default()
    }
}

// the checkout a session is kept in, fixed when it is first seen: a
// session started in a linked worktree of the project (the worktree is
// its cwd, whatever folder the harness calls the project) is that
// worktree's, and a later `cd` cannot move it. A subagent is its
// session's, wherever it works.
fn checkout_for(saved: Option<&State>, event: &Event) -> Option<String> {
    if let Some(saved) = saved {
        return saved.checkout.clone();
    }
    if event.agent.is_some() {
        return None;
    }

    checkout_of(Path::new(&event.dir), event.cwd.as_deref()).map(|side| side.display().to_string())
}

/// A session changing checkout on a pass.
enum Move {
    /// Into a stream's worktree, from the main checkout, with how the
    /// worktree looked when it was made ready.
    In(Option<Box<Snapshot>>),
    /// Back to the main checkout, having landed the stream it names.
    Out(String),
    /// Back to the main checkout with no pass, because the worktree of the
    /// stream it names was removed.
    Lost(String),
}

// the worktree a session is kept in, when it is no longer there: dropped
// after a merge by hand, or removed with git. The folder itself can outlive
// that, held open by a shell, so it goes by the `.git` in it.
fn removed(saved: &State) -> Option<&Path> {
    let tree = Path::new(saved.checkout.as_deref()?);

    (!tree.join(".git").exists()).then_some(tree)
}

// can a session kept in `tree`, now removed, go back to the main checkout:
// only when that is the project its harness keeps it in, and not the
// worktree, whose folders above it may well be the main checkout
fn returns(tree: &Path, event: &Event) -> bool {
    let dir = Path::new(&event.dir);
    let at = within(tree, dir);
    let outside = at.starts_with("..") || Path::new(&at).is_absolute();

    outside && checkout_top(dir).is_some_and(|(_, linked)| !linked)
}

// a session is kept where it was first seen, and a `cd` does not move it.
// The exception is a pass: `heeded stream start` leaves one for the
// worktree it made ready, and `heeded stream land` one for the worktree
// it was run in. The session next seen there (or back in the main
// checkout) takes it and moves. Found without git: this runs every event.
fn passing(saved: &State, event: &Event) -> Option<(Option<String>, Move)> {
    // whoever reports it, a subagent included: there is no staying
    if let Some(tree) = removed(saved) {
        let folder = tree.file_name().map(|name| name.to_string_lossy());
        let name = saved.last.stream.as_deref().or(folder.as_deref());

        return returns(tree, event)
            .then(|| (None, Move::Lost(name.unwrap_or_default().to_string())));
    }
    if event.agent.is_some() {
        return None;
    }
    let at = event
        .cwd
        .as_deref()
        .and_then(|cwd| checkout_top(&clean(Path::new(cwd))));

    match (&saved.checkout, at) {
        (None, Some((top, true))) => {
            let was = streams::take_pass(&top, streams::ENTER)?;
            let tree = root_and_main(&top).0;
            Some((
                Some(tree.display().to_string()),
                Move::In(was.map(Box::new)),
            ))
        }
        // back in the main checkout, or under a harness that does not say
        // where a session is (Cursor): the pass alone says it has landed.
        // Only a session the harness keeps in the main checkout can go
        // back to it: one started in the worktree has nowhere to follow.
        (Some(tree), None | Some((_, false))) => {
            let home = checkout_top(Path::new(&event.dir)).is_some_and(|(_, linked)| !linked);
            let name = saved.last.stream.clone().unwrap_or_default();

            (home && streams::take_pass(Path::new(tree), streams::LEAVE).is_some())
                .then_some((None, Move::Out(name)))
        }
        _ => None,
    }
}

// a stream nobody has handed off in gets a blank handoff, so that it is
// gated from its first move. Never for one this session has seen with a
// handoff: deleting that must not be a way past the gate.
fn opened(saved: Option<&State>, event: &Event, now: &mut Snapshot) -> bool {
    let (Some(stream), Some(file), Some(trunk)) = (&now.stream, &now.file, &now.trunk) else {
        return false;
    };
    let known = saved.is_some_and(|state| state.stamped && state.last.file == now.file);
    let gated = Path::new(trunk).is_file();
    if now.handoff.is_some() || known || !gated || event.agent.is_some() {
        return false;
    }

    let (branch, head) = (now.branch.as_deref(), now.head.as_deref());
    streams::open(Path::new(file), stream, branch, head);
    now.handoff = hash_file(Path::new(file));
    now.blank = streams::untouched(Path::new(file));

    now.handoff.is_some()
}

/// Before a tool call: marks it as begun. With another session at work
/// in the same checkout the mark holds how the repo looks, which costs a
/// `git status`; alone it costs none, but for a command of a read-only
/// session. Never writes the session's state: a hook after another call
/// may be writing it.
pub fn before(store: &Store, event: &Event) {
    let id = event.id.as_deref().unwrap_or("undefined");
    let Some(state) = saved(store, id).filter(|state| state.stamped) else {
        return;
    };

    // with its worktree removed, the call after this one finds the session
    // back in the main checkout, so that is what the mark is of
    let (dir, root) = match (&state.checkout, removed(&state)) {
        (_, Some(tree)) if !returns(tree, event) => return,
        (Some(tree), None) => (tree.as_str(), state.last.root.clone()),
        (_, Some(_)) => {
            let root = root_of(Path::new(&event.dir)).display().to_string();
            (event.dir.as_str(), root)
        }
        (None, None) => (event.dir.as_str(), state.last.root.clone()),
    };
    let others = Presence::new(store.dir(), &root).others(id, now_ms());
    // a read-only session is held to what changes while a command of its
    // own runs, so alone it is the command that is measured. Beside a
    // writer it is held to nothing, and has no use for the mark unless it
    // still owes a handoff from before.
    let shell = matches!(event.tool.as_deref(), Some("Bash" | "PowerShell"));
    let wanted = match (&state.reading, others.is_empty()) {
        (Some(_), true) => shell,
        (Some(_), false) => !state.pending.is_empty(),
        (None, alone) => !alone,
    };
    let mark = wanted
        .then(|| snapshot(Path::new(dir), event.cwd.as_deref()).ok())
        .flatten();
    Calls::new(store.dir(), id).begin(&call_of(event), mark.as_ref());
}

pub fn handle(store: &Store, home: &Path, event: &Event) -> Result<Outcome, String> {
    let id = event.id.clone().unwrap_or_else(|| "undefined".to_string());
    let mut saved = saved(store, &id);
    let passed = saved.as_ref().and_then(|state| passing(state, event));
    // nowhere to go back to: its state is left as it was, in case the
    // worktree comes back
    if let Some(state) = saved.as_ref().filter(|_| passed.is_none())
        && let Some(tree) = removed(state)
    {
        let told = state.stamped && event.name.as_deref() == Some("stop");
        let note = homeless_note(&tree.display().to_string(), state.pending.len());
        return Ok(Outcome {
            notice: told.then_some(note),
            ..Outcome::default()
        });
    }
    let checkout = match &passed {
        Some((to, _)) => to.clone(),
        None => checkout_for(saved.as_ref(), event),
    };
    let dir = checkout.as_deref().unwrap_or(&event.dir);
    let mut now = snapshot(Path::new(dir), event.cwd.as_deref())?;
    let fresh = opened(saved.as_ref(), event, &mut now);
    let journal = Journal::new(now.journal.as_ref().map(PathBuf::from));
    let presence = Presence::new(store.dir(), &now.root);
    let others = presence.others(&id, now_ms());
    // the session starts over where it has moved to: nothing that changed
    // there before it was let in is its work, and what it did on the way
    // in is. What it owed, it still owes. Back in the main checkout it
    // owes the project's handoff for the landing.
    let saved_file = saved.as_ref().and_then(|state| state.last.file.clone());
    if let (Some((to, how)), Some(state)) = (&passed, saved.as_mut()) {
        let blank = state.last.blank;
        state.checkout = to.clone();
        state.last = now.clone();
        state.stamped = now.handoff.is_some();
        // read only is what a session is in one checkout: it ends with the
        // move, and what it changed there is owed like anything else
        for held in state.writes() {
            journal.append(&line_of(Some(&id), &held));
        }
        match how {
            Move::In(was) => {
                if let Some(was) = was.as_deref().filter(|was| was.root == now.root) {
                    state.last = was.clone();
                }
                if let Some(main) = &now.main {
                    let side = project_side(Path::new(main));
                    state.sides.insert(side.root, side.tree);
                }
            }
            // nothing is owed for closing a stream nobody handed off in
            Move::Out(name) => {
                let left = saved_file.as_deref().map(Path::new);
                if let Some(what) = left.and_then(|file| streams::leaving(file, name)) {
                    let landed = Entry {
                        tool: "Bash".to_string(),
                        what,
                        ..Entry::default()
                    };
                    journal.append(&line_of(Some(&id), &landed));
                    state.pending.push(landed);
                }
            }
            Move::Lost(name) => {
                // what it owed was logged in the stream's own journal,
                // which may have gone with it
                if !blank {
                    state.pending.push(Entry {
                        tool: "Bash".to_string(),
                        what: format!("Leave stream {name}, its worktree was removed"),
                        ..Entry::default()
                    });
                }
                for owed in &state.pending {
                    journal.append(&line_of(Some(&id), owed));
                }
                // refusals over the missing worktree are not held against it
                state.blocks = 0;
                // this event may be the first heard of work in the main
                // checkout; with another session there it may not be its own
                let side = project_side(Path::new(&now.root));
                let seen = state.sides.get(&side.root);
                if others.is_empty() && seen.is_some_and(|seen| *seen != side.tree) {
                    state.last.tree = None;
                }
            }
        }
        store.save(&id, &serde_json::to_value(&*state).unwrap_or(Value::Null));
    }
    let turn = Turn {
        store,
        home,
        others,
        calls: Calls::new(store.dir(), &id),
        id,
        checkout,
        saved,
        fresh,
        session: event.id.clone(),
        journal,
        now,
    };
    let agent = event.agent.as_deref().unwrap_or("undefined");
    let name = event.name.as_deref();

    let outcome = match name {
        Some("start") => turn.start(),
        Some("prompt") => turn.prompt(),
        Some("tool") => {
            let tool = event.tool.as_deref().unwrap_or("");
            let mv = to_move(tool, &event.input, &turn.now.root);
            let wrote = matches!(tool, "Edit" | "Write")
                && turn.now.file.is_some()
                && ours_of(&turn.now).first() == Some(&mv.what);
            let state = turn.tool(
                &call_of(event),
                Entry {
                    agent: event.agent.clone(),
                    ..mv
                },
                wrote,
            );
            turn.switch(state, event);
            Outcome::default()
        }
        Some("agent-start") => turn.agent(agent, true),
        Some("agent-stop") => turn.agent(agent, false),
        Some("stop") => turn.stop(),
        // a turn cut short or failed: what it owes stays owed, and is
        // asked for when a turn next ends of its own accord
        Some("pause") => {
            turn.end();
            Outcome::default()
        }
        _ => Outcome::default(),
    };

    // in a turn from its prompt until a stop that is let through
    if turn.now.notes.is_some() {
        let let_go = name == Some("stop") && outcome.refusal.is_none();
        let resting = let_go || matches!(name, Some("start" | "pause"));
        // one that is read only, and has kept to it, changes nothing here:
        // to the others it is as if it were not there
        let reads = turn.reads();
        presence.mark(&turn.id, now_ms(), resting, reads);
    }

    Ok(outcome)
}
