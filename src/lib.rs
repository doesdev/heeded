//! heeded: good habits, installed rather than remembered.
//!
//! One binary is both the CLI and the hook. The hook reads one event from
//! a harness (Claude Code or Cursor) on stdin and answers it.

pub mod cli;
pub mod clock;
pub mod commit;
pub mod consts;
pub mod gate;
pub mod git;
pub mod guard;
pub mod harness;
pub mod journal;
pub mod notes;
pub mod paths;
pub mod presence;
pub mod rework;
pub mod scaffold;
pub mod session;
pub mod settings;
pub mod sha256;
pub mod snapshot;
pub mod store;
pub mod streams;
pub mod update;
pub mod wizard;

use std::io::Read;
use std::path::Path;

use crate::consts::{home_dir, state_dir};
use crate::harness::{Emitted, Outcome, harness_for};
use crate::notes::marked;
use crate::store::Store;

// where a subagent's own id leads: under Cursor a subagent may report
// under a conversation of its own, and what it does is its parent's
fn alias_key(id: &str) -> String {
    format!("alias-{id}")
}

// a debugging aid, off unless the user's own config names a file: every
// hook input as the harness sent it, and what heeded made of it and
// answered. It is how an adapter is checked against the real thing. The
// input can hold commands and prompts, so the file is the user's to guard;
// only their address is left out.
fn trace(home: &Path, input: &serde_json::Value, event: &harness::Event, emitted: &Emitted) {
    let settings = settings::user_settings(home);
    let file = settings::get_str(&settings, "debug", "trace").trim();
    if file.is_empty() {
        return;
    }

    let mut raw = input.clone();
    if let Some(fields) = raw.as_object_mut() {
        fields.remove("user_email");
    }
    let line = serde_json::json!({
        "ts": clock::iso(clock::now_ms()),
        "input": raw,
        "event": {
            "name": event.name, "id": event.id, "dir": event.dir, "cwd": event.cwd,
            "agent": event.agent, "tool": event.tool, "call": event.call,
            "aliases": event.aliases
        },
        "stdout": emitted.stdout,
        "stderr": emitted.stderr,
        "code": emitted.code
    });
    journal::Journal::new(Some(paths::resolve(home, file))).append(&line);
}

/// Answers one hook event read from stdin.
pub fn hook() -> Result<Emitted, String> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|ex| ex.to_string())?;
    let input: serde_json::Value =
        serde_json::from_str(&text).map_err(|ex| format!("hook input: {ex}"))?;
    let harness = harness_for(&input);
    let env = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let mut event = harness.parse(&input, &env);
    let store = Store::new(state_dir());

    // a subagent's start says what else it may be known as; an event under
    // one of those names is the subagent's, and so its parent's
    if let Some(parent) = event.id.clone() {
        for alias in &event.aliases {
            store.save(&alias_key(alias), &serde_json::json!({ "parent": parent }));
        }
    }
    let known = event.id.as_deref().filter(|_| event.aliases.is_empty());
    let parent = known
        .and_then(|id| store.load(&alias_key(id)))
        .and_then(|alias| alias["parent"].as_str().map(str::to_string));
    if let Some(parent) = parent {
        event.agent = event.agent.or(event.id.replace(parent));
    }
    let id = event.id.as_deref().unwrap_or("undefined");

    // the way out for a repo that never opted in, before git is touched;
    // a session already under way still goes through, so deleting the
    // marker does not get one past the gate
    let outcome = match event.name.as_deref() {
        None => Outcome::default(),
        Some(_) if !marked(Path::new(&event.dir)) && !store.has(id) => Outcome::default(),
        Some("pre") => {
            let outcome = guard::Guard::new(&home_dir(), &store).check(&event);
            // a refused call never runs, so there is nothing to mark
            if outcome.deny.is_none() {
                gate::before(&store, &event);
            }
            outcome
        }
        Some(_) => gate::handle(&store, &home_dir(), &event)?,
    };
    let emitted = harness.emit(&event, &outcome);
    trace(&home_dir(), &input, &event, &emitted);

    Ok(emitted)
}
