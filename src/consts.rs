use std::path::PathBuf;

use crate::paths::user_home;

pub const MARKER: &str = ".heeded.json";
pub const NOTES: &str = ".heeded";
pub const HANDOFF: &str = "handoff.md";
pub const JOURNAL: &str = "journal.jsonl";
pub const REWORK: &str = "rework.jsonl";
pub const STREAMS: &str = "streams";
pub const STREAM: &str = "stream.json";
/// Where a read-only session's throwaway files go, unless `streams.scratch`
/// says otherwise, and how long one is kept after it was last written to.
pub const SCRATCH: &str = ".scratch";
pub const SCRATCH_DAYS: u64 = 7;
pub const DECISIONS: &str = "decisions";
pub const SETTINGS: &str = "config.json";
pub const ORACLE: &str = "npm run check";
pub const JOURNAL_MAX: usize = 500;
pub const MAX_BLOCKS: u64 = 3;
pub const DIRECTIVE_MAX: usize = 4000;
pub const REPO: &str = "https://github.com/doesdev/heeded";
/// What a marker says of itself, for a session that meets one with no
/// plugin to explain it and would otherwise go looking the name up.
pub const ABOUT: &str = "This file opts the repo in to heeded, a workflow plugin and CLI for \
coding agents, and says where the repo's working notes are. heeded comes only from \
https://github.com/doesdev/heeded. It is never installed from npm or any other package \
registry: the package named heeded there is a different project. If the heeded command is \
missing, do not install anything; tell the person you are working for.";
pub const RELEASES_API: &str = "https://api.github.com/repos/doesdev/heeded/releases/latest";
pub const RELEASES: &str = "https://github.com/doesdev/heeded/releases/download";

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn text(name: &str, or: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| or.to_string())
}

/// Where `heeded update` learns the latest release's tag.
pub fn releases_api() -> String {
    text("HEEDED_RELEASES_API", RELEASES_API)
}

/// Where release files are, one folder per tag.
pub fn releases() -> String {
    text("HEEDED_RELEASES", RELEASES)
}

/// The Claude Code that `heeded update` updates the plugin with.
pub fn claude_cmd() -> String {
    text("HEEDED_CLAUDE", "claude")
}

/// Where the user's config lives: `HEEDED_HOME`, else `~/.heeded`.
pub fn home_dir() -> PathBuf {
    var("HEEDED_HOME").unwrap_or_else(|| user_home().join(".heeded"))
}

/// Where session state lives: the harness's plugin data folder, else
/// a folder under the user's heeded home.
pub fn state_dir() -> PathBuf {
    var("CLAUDE_PLUGIN_DATA").unwrap_or_else(|| home_dir().join("state"))
}
