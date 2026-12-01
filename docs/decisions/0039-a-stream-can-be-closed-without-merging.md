# 0039: A stream can be closed without merging

Date: 2026-12-01T18:37Z
Status: accepted
Proposed by: human (Andrew: reviews and the like need a way to close a stream and clean up when no code is merging; the design is the model's)
Ratified by: claude

## Context

0035 and 0037 gave a stream one way out: its branch is merged,
or deleted by hand, and then `heeded streams --drop` clears it.
Andrew often runs a pull request review in a stream. He fetches
the remote branch, switches to it, runs the checks and reads the
code, sometimes changing something locally to test a point of
the review, often changing nothing. Nothing merges. There was
no way to end such a stream short of deleting its branch by
hand, and `heeded stream start` could not even begin one: for a
branch that was only on a remote it made a new branch of that
name from the main checkout.

## Assessment

Ratified. A stream that never merges is as common as one that
does, and the tool only had an ending for one of them.

The danger is in the cleaning up. A review stream usually holds
nothing, and sometimes holds an experiment the reviewer has
forgotten. A command that clears streams away must not be the
thing that loses it. So what closing may remove is decided by
what it can prove is held elsewhere, and anything past that is
the owner's to give up, in so many words.

The other question is what the project's handoff is owed. For a
landing it is owed the stream's open ends (0037). A review that
found something should leave that somewhere. A review that
found nothing should not cost a rewrite of the project's handoff
to say so: that is the friction that gets a tool switched off.
The stream's own handoff already tells the two apart, since a
session that changed nothing is never asked to write it.

## Decision

- `heeded stream close [name]` ends a stream that is not going
  to be merged. It refuses while closing would lose anything:
  work not committed, commits that are on no other branch and no
  remote in this clone, or moves nobody handed off. The refusal
  lists what.
- `--discard` says the owner has let that go. The guard asks the
  owner for it every time, whatever `permission.commit` says,
  and a subagent is refused (0029).
- Closing records in the stream's `stream.json` that it is
  closed, where its branch stood, and whether discarding was
  allowed. `heeded stream start` on the same branch opens it
  again.
- Run from the main checkout, with the stream's name, it then
  clears the stream away: the worktree, the local branch, and
  the folder if nobody handed off in it. Run in the stream's own
  worktree it cannot remove what it stands in, so it marks the
  stream and leaves the pass (0037), and `heeded streams --drop`
  finishes once the session has left.
- A closed stream's worktree is removed with force and its
  branch deleted unmerged, and only then: closing has checked
  them, or the owner gave them up. Not if either has changed
  since. The branch on the remote is never touched.
- If the stream's handoff was written, the session that returns
  to the main checkout owes the project's handoff for the
  closing, and `heeded moves` points it at what to carry over.
  If the handoff is still the blank it was opened with, nothing
  is owed and nothing is asked.
- With tracked notes a stream's folder is in its own worktree,
  so a written handoff is copied to the main checkout's notes
  before the worktree goes.
- `heeded stream start <branch>` on a branch that is not here
  starts it at `--from <ref>` if given, else at the one remote
  branch of that name, tracking it, else where the main checkout
  stands as before.
- A skill, `/heeded:close`, which only the user can invoke. It
  asks the user before any `--discard`.

Why not the alternatives:

- Let `heeded streams --drop` take any stream. Drop is the last
  step of a landing and is run without thought; it must stay
  safe to run without thought.
- Always owe the project's handoff for a closing. Then a review
  that changed nothing costs a handoff rewrite that says so.
- Keep the local branch. For a review it is a copy of someone
  else's, and stale by the next fetch.

## Consequences

- "On no other branch or remote here" is judged from this clone.
  A branch fetched into a local name with no remote-tracking ref
  (some ways of checking out a fork's pull request) looks as if
  its commits are nowhere else, and closing asks for `--discard`
  though nothing would be lost. The refusal says so.
- Commits pushed to a remote and since deleted there, but still
  in this clone's remote-tracking refs, count as held elsewhere.
- A stream closed from its own worktree by a session that cannot
  go back (0037) is finished by the next session in the main
  checkout, which is told to drop it.
- Never run under Claude Code or Cursor.
