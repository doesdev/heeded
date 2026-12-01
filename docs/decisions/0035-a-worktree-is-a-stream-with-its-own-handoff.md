# 0035: A worktree is a stream with its own handoff

Date: 2026-12-01T13:37Z
Status: accepted
Proposed by: model (Claude, asked by Andrew for the best way to run work in parallel; he agreed to the approach)
Ratified by: claude

## Context

Andrew reported that heeded holds up for quality and continuity
and forces one line of work at a time. He asked for the model's
answer and not his own.

The cause is the data model. Continuity was kept per repo: one
handoff, one journal, one "Next". Replaying hook events against
0.17.0 showed what that does to a second session:

- Two sessions in one checkout. One that only ran `ls` was
  refused at stop for the other's edit. When one wrote the
  handoff, the other's unhanded work was marked settled, and it
  stopped owing nothing. The handoff was last writer wins.
- A worktree of a repo with hidden notes (the `init` default)
  gated on the main checkout's handoff and journaled there.
- A worktree of a repo shaped like this one (tracked marker,
  private handoff) was not gated at all, and got no start note.
- A worktree made beside the repo was never seen, by the gate or
  the guard: its marker is in the main checkout (0026 named this
  gap).

## Decision

The unit of continuity is a stream: one line of work, in a
checkout of its own.

- The main checkout keeps the project's handoff, whatever branch
  it is on. One session at a time there works as it always has.
- Every linked worktree a session starts in is a stream, named
  for its branch (`feature/x` is `feature-x`; on no branch, the
  worktree's folder). Its handoff and journal are in
  `streams/<name>/` under the folder that holds the project's
  handoff. A subagent's worktree is still its session's (0017).
- Which copy of that folder: the worktree's own when its branch
  carries the notes (`--tracked`), so the stream's handoff
  travels with its branch under a path nothing else writes. The
  main checkout's when the notes are hidden or private, since
  that is the only copy. A linked worktree finds the main
  checkout through its `.git` file, with no git call.
- A stream with no handoff gets a blank one from the hook, with
  a `stream.json` beside it (branch, commit, time), so it is
  gated from its first move. Never one the session has already
  seen: deleting a handoff is not a way past the gate.
- The stream follows the checkout's branch. A branch switched
  mid-session is another stream's handoff; what the session owed
  it still owes, there.
- Two sessions in one checkout are not supported and no longer
  corrupt each other. Each tool call is marked before it runs.
  While another session is in a turn in the same checkout, or
  has been heard from since this one last looked, the mark holds
  a snapshot, and only what changed during the call is the
  session's. A handoff written by another session never settles
  this one's debt. The second session is told once to take a
  worktree. Alone in a checkout nothing changes, and the mark
  costs no git.
- `heeded streams` lists every stream: branch, folder, handoff,
  moves since, files changed that the main checkout does not
  have, and files changed in more than one place. All of it is
  read from git and the stream folders; nobody maintains it. A
  session is told the same at its start, cut down to the other
  streams and the files it shares with them.
- A stream is done with when its branch is merged into the main
  checkout's, or is gone. The main checkout is then told, at
  session start and by `heeded moves`, to carry what the stream's
  handoff leaves open into the project's and run `heeded streams
  --drop <name>`.
- `heeded decision "<title>"` starts the next record, numbered
  past every branch, remote branch and worktree, so two streams
  never take the same number.
- Stamped notes get a `.gitattributes` that merges
  `rework.jsonl` by union. This repo does the same for its
  changelog.

Why not the alternatives:

- A handoff with a section per session in one checkout. The
  shared state that matters is the working tree. A session there
  cannot tell whether a failing check is its own doing, and `git
  add -A` takes the neighbour's work.
- One session fanning out to subagents. Already works (0017,
  0018) and is right for a burst of related tasks inside a
  stream. It is one context and one conversation with the owner.
- An orchestrator with roles. The plan rules it out. Streams
  meet at the main checkout and the oracle, not each other.
- Naming a stream for its worktree. Worktrees are thrown away
  and branches are where the work is, so a branch checked out
  again must find its handoff again.

## Consequences

- Amends 0033: a session in a stamped worktree no longer writes
  that worktree's `handoff.md`, which collided with the
  project's at merge, but its own file under `streams/`. Closes
  the gap 0026 left for a worktree outside the repo's folder.
- A fresh clone has no private notes, so a cloud session in a
  repo that keeps its handoff private is not gated and is told
  nothing. Andrew chose that: such a session is one task, and
  its branch or pull request is its record.
- A squash merge is not seen as merged. The stream is done with
  once its branch is deleted.
- In a shared checkout, work a session's own background process
  does between its tool calls is taken for someone else's. A
  call that never reports back (a failed command) makes the
  session owe whatever changed since, as before.
- Claude Code's `tool_use_id` pairs the mark with the call. It
  was taken from the docs and not probed. Without it, calls
  share one mark.
- Cursor's `cwd` is not trusted (0014), so a Cursor session is a
  stream only when its workspace root is the worktree. Never run
  there.
- Session start in a repo with streams costs about four git
  calls a stream. A repo with no linked worktree pays none.
- Not built: `permission.commit` by branch, so that a stream
  commits freely and only the merge is asked. And no rule that
  version bumps happen in the main checkout only: heeded ships
  no rules (0021), so that is a directive for the owner's
  config.
