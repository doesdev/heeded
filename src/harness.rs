//! One adapter per harness: each turns its hook input into a common event,
//! and the answer back into what that harness expects.

use serde_json::{Map, Value, json};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Event {
    pub name: Option<String>,
    pub id: Option<String>,
    pub dir: String,
    pub cwd: Option<String>,
    pub agent: Option<String>,
    pub tool: Option<String>,
    /// Which tool call this is, so its before and after can be paired.
    pub call: Option<String>,
    /// Other ids this session's subagent may report under, where a
    /// harness gives a subagent a conversation of its own.
    pub aliases: Vec<String>,
    pub input: Value,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Outcome {
    pub context: Option<String>,
    pub refusal: Option<String>,
    pub notice: Option<String>,
    pub ask: Option<String>,
    pub deny: Option<String>,
}

impl Outcome {
    pub fn ask(why: String) -> Self {
        Outcome {
            ask: Some(why),
            ..Outcome::default()
        }
    }

    pub fn deny(why: String) -> Self {
        Outcome {
            deny: Some(why),
            ..Outcome::default()
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Emitted {
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    pub code: i32,
}

fn string(input: &Value, key: &str) -> Option<String> {
    input.get(key).and_then(Value::as_str).map(str::to_string)
}

fn here() -> String {
    std::env::current_dir()
        .unwrap_or_default()
        .display()
        .to_string()
}

pub trait Harness {
    fn parse(&self, input: &Value, env: &dyn Fn(&str) -> Option<String>) -> Event;
    fn emit(&self, event: &Event, outcome: &Outcome) -> Emitted;
}

pub struct Claude;

impl Harness for Claude {
    fn parse(&self, input: &Value, env: &dyn Fn(&str) -> Option<String>) -> Event {
        let name = match input.get("hook_event_name").and_then(Value::as_str) {
            Some("SessionStart") => Some("start"),
            Some("PreToolUse") => Some("pre"),
            Some("UserPromptSubmit") => Some("prompt"),
            Some("PostToolUse") => Some("tool"),
            Some("SubagentStart") => Some("agent-start"),
            Some("SubagentStop") => Some("agent-stop"),
            Some("Stop") => Some("stop"),
            _ => None,
        };

        Event {
            name: name.map(str::to_string),
            id: string(input, "session_id"),
            dir: env("CLAUDE_PROJECT_DIR")
                .or_else(|| string(input, "cwd"))
                .unwrap_or_else(here),
            cwd: string(input, "cwd"),
            agent: string(input, "agent_id"),
            tool: string(input, "tool_name"),
            call: string(input, "tool_use_id"),
            aliases: vec![],
            input: input.get("tool_input").cloned().unwrap_or(Value::Null),
        }
    }

    // context is plain stdout; a refusal is stderr and exit 2
    fn emit(&self, _event: &Event, outcome: &Outcome) -> Emitted {
        let permit = |decision: &str, why: &str| Emitted {
            stdout: Some(
                json!({ "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": decision,
                    "permissionDecisionReason": why
                }})
                .to_string(),
            ),
            ..Emitted::default()
        };

        if let Some(why) = &outcome.deny {
            return permit("deny", why);
        }
        if let Some(why) = &outcome.ask {
            return permit("ask", why);
        }
        if let Some(refusal) = &outcome.refusal {
            return Emitted {
                stderr: Some(refusal.clone()),
                code: 2,
                ..Emitted::default()
            };
        }
        if let Some(notice) = &outcome.notice {
            return Emitted {
                stdout: Some(json!({ "systemMessage": notice }).to_string()),
                ..Emitted::default()
            };
        }

        Emitted {
            stdout: outcome.context.clone(),
            ..Emitted::default()
        }
    }
}

/// Never run inside Cursor by heeded. Written from Cursor's docs on
/// 2026-10-09, then corrected on 2026-12-01 against open-source plugins
/// that were: payloads the Entire CLI captured from real sessions, the
/// claude-mem adapter, and Cursor's own published plugins. Decision 0038
/// says which claims rest on which.
pub struct Cursor;

// Cursor's tools by the names the core knows. An edit is `StrReplace`
// there; the others are spellings seen or likely, and cost nothing.
fn cursor_tool(name: &str) -> String {
    match name {
        "Shell" => "Bash",
        "StrReplace" | "MultiEdit" | "SearchReplace" | "ApplyPatch" | "Delete" => "Edit",
        "EditNotebook" => "NotebookEdit",
        other => other,
    }
    .to_string()
}

fn filled(input: &Value, key: &str) -> Option<String> {
    string(input, key).filter(|text| !text.trim().is_empty())
}

// the file a tool call names: `file_path` in hook input, `path` in
// Cursor's own transcripts, so either is taken
fn cursor_file(tool_input: &Value) -> Option<String> {
    ["file_path", "path", "target_file"]
        .iter()
        .find_map(|key| filled(tool_input, key))
}

// Cursor gives a session no working directory. Where a call happened is
// what the call says: a shell command's `working_directory`, or the folder
// of the file a file tool names.
fn cursor_cwd(input: &Value, tool: Option<&str>, tool_input: &Value) -> Option<String> {
    if tool == Some("Bash") {
        return filled(tool_input, "working_directory").or_else(|| filled(input, "cwd"));
    }

    let file = cursor_file(tool_input)?;
    let folder = std::path::Path::new(&file).parent()?;

    (folder.is_absolute()).then(|| folder.display().to_string())
}

impl Harness for Cursor {
    fn parse(&self, input: &Value, env: &dyn Fn(&str) -> Option<String>) -> Event {
        // lower-cased, so Claude-style names from an imported plugin land here too
        let event = string(input, "hook_event_name")
            .unwrap_or_default()
            .to_lowercase();
        // a turn the user cut short, or that failed, is not one to answer
        // with a follow-up: the agent would start again unasked
        let ended = string(input, "status").is_none_or(|status| status == "completed");
        let name = match event.as_str() {
            "sessionstart" => Some("start"),
            "pretooluse" | "beforeshellexecution" => Some("pre"),
            "beforesubmitprompt" | "userpromptsubmit" => Some("prompt"),
            "posttooluse" | "afterfileedit" | "aftershellexecution" => Some("tool"),
            "subagentstart" => Some("agent-start"),
            "subagentstop" => Some("agent-stop"),
            "stop" if ended => Some("stop"),
            "stop" => Some("pause"),
            _ => None,
        };
        // the older per-tool events carry no tool name
        let (tool, mut tool_input) = match event.as_str() {
            "afterfileedit" => (
                Some("Write".to_string()),
                json!({ "file_path": input.get("file_path") }),
            ),
            "aftershellexecution" => (Some("Bash".to_string()), json!({})),
            "beforeshellexecution" => (
                Some("Bash".to_string()),
                json!({ "command": input.get("command") }),
            ),
            _ => (
                string(input, "tool_name").map(|tool| cursor_tool(&tool)),
                input.get("tool_input").cloned().unwrap_or(Value::Null),
            ),
        };
        if let (Some(file), Some(fields)) = (cursor_file(&tool_input), tool_input.as_object_mut()) {
            fields.insert("file_path".into(), json!(file));
        }
        let root = input
            .get("workspace_roots")
            .and_then(Value::as_array)
            .and_then(|roots| roots.first())
            .and_then(Value::as_str)
            .map(str::to_string);
        let own = string(input, "conversation_id").or_else(|| string(input, "session_id"));
        // a subagent is its parent's, as under Claude Code. Its start names
        // both, and whatever it may later report as is remembered.
        let agent = name
            .filter(|name| name.starts_with("agent-"))
            .and_then(|_| string(input, "subagent_id"));
        let parent = agent
            .as_ref()
            .and_then(|_| filled(input, "parent_conversation_id"));
        let id = parent.clone().or_else(|| own.clone());
        let aliases = [agent.clone(), own.filter(|_| parent.is_some())]
            .into_iter()
            .flatten()
            .filter(|alias| Some(alias) != id.as_ref())
            .collect();

        Event {
            name: name.map(str::to_string),
            dir: env("CURSOR_PROJECT_DIR")
                .or_else(|| env("CLAUDE_PROJECT_DIR"))
                .or(root)
                .or_else(|| filled(input, "cwd"))
                .unwrap_or_else(here),
            cwd: cursor_cwd(input, tool.as_deref(), &tool_input),
            call: string(input, "tool_use_id").or_else(|| string(input, "tool_call_id")),
            id,
            agent,
            aliases,
            tool,
            input: tool_input,
        }
    }

    // everything is JSON on stdout and exit 0; a refusal is a follow-up message
    fn emit(&self, event: &Event, outcome: &Outcome) -> Emitted {
        let mut out = Map::new();
        let said = outcome.deny.as_ref().or(outcome.ask.as_ref());

        match event.name.as_deref() {
            Some("pre") => {
                let permission = if outcome.deny.is_some() {
                    "deny"
                } else if outcome.ask.is_some() {
                    "ask"
                } else {
                    "allow"
                };
                out.insert("permission".into(), json!(permission));
                if let Some(said) = said {
                    out.insert("user_message".into(), json!(said));
                    out.insert("agent_message".into(), json!(said));
                }
            }
            Some("start") => {
                if let Some(context) = &outcome.context {
                    out.insert("additional_context".into(), json!(context));
                }
            }
            Some("prompt") => {
                out.insert("continue".into(), json!(true));
            }
            Some("stop") => {
                if let Some(refusal) = &outcome.refusal {
                    out.insert("followup_message".into(), json!(refusal));
                }
            }
            _ => {}
        }
        if let Some(notice) = &outcome.notice {
            out.insert("user_message".into(), json!(notice));
        }

        Emitted {
            stdout: Some(Value::Object(out).to_string()),
            ..Emitted::default()
        }
    }
}

/// The harness that sent this input.
pub fn harness_for(input: &Value) -> Box<dyn Harness> {
    let cursor = input
        .get("cursor_version")
        .is_some_and(|version| !version.is_null() && version != "");

    if cursor {
        Box::new(Cursor)
    } else {
        Box::new(Claude)
    }
}
