//! What is under way, kept beside the session files: which sessions are
//! at work in a checkout, and which tool calls a session has begun. Each
//! is a small file of its own, so that hooks running at once never write
//! the same one, and a hook before a tool never rewrites a session's state
//! under the hook after another.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::snapshot::{Snapshot, fingerprint};

/// A session not heard from for this long is taken to have died mid-turn.
const TTL: u64 = 60 * 60 * 1000;

pub struct Presence {
    dir: PathBuf,
}

fn name_of(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl Presence {
    /// The sessions of the checkout at `root`, kept under `state`.
    pub fn new(state: &Path, root: &str) -> Self {
        Presence {
            dir: state.join(format!("at-{}", fingerprint(root.as_bytes()))),
        }
    }

    /// Records that `id` was heard from at `at`, in a turn or between two.
    /// `reads` is that it is read only and has changed nothing.
    pub fn mark(&self, id: &str, at: u64, idle: bool, reads: bool) {
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(
            self.dir.join(format!("{}.json", name_of(id))),
            json!({ "ts": at, "idle": idle, "reads": reads }).to_string(),
        );
    }

    /// The other sessions that are in the middle of a turn here, or have
    /// been heard from since `id` last was: any of them may have changed
    /// the checkout since `id` last looked. One that is read only has
    /// not, and is left out. Clears away what the dead left.
    pub fn others(&self, id: &str, at: u64) -> Vec<Other> {
        let Ok(found) = std::fs::read_dir(&self.dir) else {
            return vec![];
        };
        let own = name_of(id);
        let mut seen: Vec<(String, u64, bool)> = Vec::new();

        for file in found.flatten().map(|entry| entry.path()) {
            let name = file
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            let said: Value = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or(Value::Null);

            let writes = said["reads"].as_bool() != Some(true);
            match said["ts"].as_u64().filter(|ts| at < ts + TTL) {
                Some(_) if !writes && name != own => {}
                Some(ts) => seen.push((name, ts, said["idle"].as_bool() != Some(false))),
                None => {
                    let _ = std::fs::remove_file(&file);
                }
            }
        }

        let last = seen.iter().find(|(name, ..)| *name == own).map(|own| own.1);
        let mut others: Vec<Other> = seen
            .into_iter()
            .filter(|(name, ts, idle)| {
                *name != own && (!idle || last.is_some_and(|last| *ts >= last))
            })
            .map(|(name, _, idle)| Other { name, busy: !idle })
            .collect();
        others.sort();

        others
    }
}

/// Another session in the same checkout; `busy` in the middle of a turn.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Other {
    pub name: String,
    pub busy: bool,
}

/// The tool calls a session has begun and not seen end.
pub struct Calls {
    dir: PathBuf,
}

impl Calls {
    pub fn new(state: &Path, session: &str) -> Self {
        Calls {
            dir: state.join(format!("calls-{}", name_of(session))),
        }
    }

    fn file(&self, call: &str) -> PathBuf {
        self.dir.join(format!("{}.json", name_of(call)))
    }

    /// Marks a call as begun, with how the repo looked if that was taken.
    pub fn begin(&self, call: &str, before: Option<&Snapshot>) {
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.file(call), json!(before).to_string());
    }

    /// Ends a call, and gives back how the repo looked before it.
    pub fn end(&self, call: &str) -> Option<Snapshot> {
        let file = self.file(call);
        let text = std::fs::read_to_string(&file).ok()?;
        let _ = std::fs::remove_file(&file);

        serde_json::from_str(&text).ok()?
    }

    /// Forgets every call. `true` when none was still under way.
    pub fn clear(&self) -> bool {
        let none = std::fs::read_dir(&self.dir).map_or(true, |mut found| found.next().is_none());
        let _ = std::fs::remove_dir_all(&self.dir);

        none
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn others_are_the_sessions_mid_turn_or_heard_from_since() {
        let state = std::env::temp_dir().join(format!("heeded-presence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        let here = Presence::new(&state, "/repo");
        let hour = 60 * 60 * 1000;
        let at = 10 * hour;
        let other = |name: &str, busy: bool| Other {
            name: name.to_string(),
            busy,
        };

        assert!(here.others("a", 0).is_empty());

        here.mark("a", at, false, false);
        here.mark("b-1", at + 5, false, false);
        here.mark("c", at - 5, true, false);
        here.mark("d", at + 5, true, false);
        here.mark("e", 8 * hour, false, false);
        // one that is read only changes nothing, mid-turn or not
        here.mark("f", at + 5, false, true);
        // mid-turn, or between turns but heard from since a last was
        assert_eq!(
            here.others("a", at + 9),
            vec![other("b_1", true), other("d", false)]
        );
        // a session never heard from only counts the ones mid-turn
        assert_eq!(
            here.others("z", at + 9),
            vec![other("a", true), other("b_1", true)]
        );
        // the one silent for over an hour is taken for dead, and cleared
        assert!(!here.dir.join("e.json").exists());

        assert!(Presence::new(&state, "/other").others("a", at).is_empty());
        let _ = std::fs::remove_dir_all(state);
    }

    #[test]
    fn calls_are_begun_ended_and_cleared() {
        let state = std::env::temp_dir().join(format!("heeded-calls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        let calls = Calls::new(&state, "s-1");
        let before = Snapshot {
            root: "/repo".into(),
            ..Snapshot::default()
        };

        assert!(calls.clear());
        assert_eq!(calls.end("never"), None);

        calls.begin("a/1", Some(&before));
        calls.begin("b", None);
        assert_eq!(calls.end("a/1"), Some(before));
        assert_eq!(calls.end("a/1"), None);
        assert!(!calls.clear(), "b never ended");
        assert!(calls.clear());
        assert!(Calls::new(&state, "s-2").clear());
        let _ = std::fs::remove_dir_all(state);
    }
}
