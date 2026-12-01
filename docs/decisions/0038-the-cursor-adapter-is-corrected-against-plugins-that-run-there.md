# 0038: The Cursor adapter is corrected against plugins that run there

Date: 2026-12-01T15:50Z
Status: accepted
Proposed by: human (Andrew: Cursor is what work requires, its hooks have to be right, and the worktree folder cannot be Claude Code's; read leading open-source plugins, not Cursor's docs)
Ratified by: claude

## Context

0014 made Cursor a constraint and said the adapter would be
built against a real Cursor. It was drafted from Cursor's docs
instead (the plan says so), and has never run there. 0035 and
0037 then added streams and the skills, both shaped around
Claude Code: sessions that report a working directory, a tool
that moves a session into a worktree, and `.claude/worktrees`.

Andrew asked for Cursor to be revisited, and not from the docs.
This session could not run Cursor either. What it could do is
read the source of plugins that do run there.

## Assessment

Ratified. Sources, all read on 2026-12-01 at their head:

- entireio/cli, `cmd/entire/cli/agent/cursor`. Its notes come
  from hook payloads captured from real IDE and CLI sessions,
  with the capture dates, and its types and tests pin them.
- thedotmack/claude-mem, `src/cli/adapters/cursor.ts`.
- cursor/plugins, Cursor's own published plugins: `advisor`,
  `ralph-loop`, `continual-learning`, and the manifest schema.
- obra/superpowers: its Cursor hook, and its notes on worktrees
  across harnesses, tested against Cursor's agent.

What they showed the draft had wrong or lacked:

1. No event carries the session's working directory. The common
   fields are `conversation_id`, `generation_id`, `model`,
   `hook_event_name`, `cursor_version`, `workspace_roots`,
   `user_email`, `transcript_path`. (Entire, claude-mem.)
2. `stop` carries `status`: `completed`, `aborted` or `error`.
   Cursor's own plugins act only on `completed`. The draft
   answered every stop with a follow-up, so a turn the user cut
   short would have been started again. (cursor/plugins, Entire.)
3. An edit is the tool `StrReplace`, and file tools name the
   file as `path` in transcripts and `file_path` in the hook
   payload Entire captured. The draft knew `Write` and
   `file_path` only, and its hook matched `Write|Shell`, so an
   edit ran no hook at all. (Entire.)
4. A `Shell` call carries `description` and, optionally,
   `working_directory`. 0014 had it that there was no
   description. (Entire.)
5. Subagents have `subagentStart` and `subagentStop`, with
   `subagent_id` and `parent_conversation_id`. The draft mapped
   neither, so 0018's wait for subagents did not exist. (Entire,
   cursor/plugins.)
6. Tool events carry `tool_use_id`, with a newline in it.
   (Entire.)
7. Under `cursor-agent -p`, `beforeSubmitPrompt` and `stop` do
   not fire. (Entire.)
8. Cursor has `/worktree` for the user and no tool an agent can
   call. What works there is a worktree inside the project and
   working in it by path. (superpowers.)
9. A local plugin is linked into `~/.cursor/plugins/local/`, and
   its manifest names `skills` and `hooks`. Hook commands get
   `CURSOR_PLUGIN_ROOT` and `CURSOR_PROJECT_DIR`. On Windows
   Cursor runs them through PowerShell. (cursor/plugins, Entire.)

Not learned from any of them, and so still a guess: whether a
subagent's tool events come under its own `conversation_id` or
its parent's; what `workspace_roots` holds for a chat the user
put in a worktree with `/worktree`; whether Cursor also runs
the Claude Code plugin's hooks when both are installed, so that
each event fires twice (0014).

## Decision

- Where a call happened is what the call says: a shell command's
  `working_directory`, or the folder of the file a file tool
  names. That is all the core is given for `cwd` under Cursor.
- A stop whose `status` is not `completed` is a new event,
  `pause`: what changed is settled, nothing is asked, and the
  debt waits for a turn that ends by itself.
- `StrReplace` and its likely kin are `Edit`; `path` and
  `file_path` are both read. The hook's matcher names them all,
  and `Task`.
- `subagentStart` and `subagentStop` are mapped. A start is
  filed under `parent_conversation_id` when it has one, and every
  other id it carries is remembered as an alias of the parent.
  An event that arrives under an alias is the parent's, with the
  subagent as its agent. If Cursor sends a subagent's events
  under the parent's id anyway, no alias is ever looked up.
- `tool_use_id` pairs a call's before and after, as under Claude
  Code.
- A session moves into a stream (0037) at its first call that
  says it happened in the worktree, which under Cursor is an
  edit of a file there or a shell command told to run there. It
  moves back at its next event of any kind after `heeded stream
  land`, since no event says it is back.
- `heeded stream start` makes worktrees in `streams.worktrees`
  if the owner sets it. Otherwise `.claude/worktrees` when it is
  Claude Code running the command (`CLAUDECODE` in its
  environment), and `.worktrees` for anyone else. Always inside
  the repo. The skills tell an agent with no `EnterWorktree` to
  work in the worktree by path.
- `debug.trace`, in the user's own config, names a file that
  every hook input is appended to as the harness sent it, with
  what heeded made of it and answered. The user's address is
  left out. It is how this adapter gets checked: a few minutes
  of a real session settle the guesses above.

Why not the alternatives:

- Keep the draft until it can be run. It was wrong in ways that
  would bite on the first day: edits unseen, and aborted turns
  restarted.
- Check before every tool with `preToolUse`. On Windows each
  hook is a PowerShell start. Only shell commands are checked
  first, with `beforeShellExecution`, which can also ask.
- One worktree folder for every harness. Claude Code's tool for
  moving between worktrees expects its own folder.

## Consequences

- Still never run under Cursor. Each claim above is somebody
  else's observation, some of it months old.
- Under Cursor an edit of `.heeded.json` is not stopped for the
  owner's OK, and a session cut short stays marked as resting
  until it speaks again.
- The trace holds commands and prompts. 0008 keeps those out of
  the journal; the trace is the one place they are written, and
  only when the owner asks.
- The start note under Cursor is `additional_context` from
  `sessionStart`, which 0014 heard was dropped on Windows.
  superpowers relies on the same route. A second route, a rule
  the plugin ships, is not built.
- Worktrees made before this by `heeded stream start` under
  Cursor, in `.claude/worktrees`, stay where they are and still
  work.
