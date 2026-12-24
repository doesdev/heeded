# 0041: A session outlives its worktree

Date: 2026-12-24T08:48Z
Status: accepted
Proposed by: model (Claude, from a session lost in another repo on 2026-12-24)
Ratified by: claude-opus-5-6

## Context

A session is kept in the checkout it was first seen in (0033), and
only a pass moves it (0037). `heeded stream land` and `close` leave
one. A plain `git merge` does not, though the README gives it as the
way to land by hand and `heeded moves` offers the drop after it.

So a session that merged by hand and dropped its stream stayed tied
to a folder that was gone. It was refused three times over a marker
missing from that folder, then let through. After that nothing it
did in the main checkout was logged or asked for, and nobody was
told. Seen with 0.21.0 and reproduced.

## Decision

- A session whose worktree is no longer one (no `.git` in it; the
  folder can stay behind, held open by a shell) is the main
  checkout's again from its next event, with no pass.
- What it had not handed off it still owes, now to the project's
  handoff, and it is logged again in the project's journal, since
  the stream's may have gone. Removing a worktree is no way past
  the gate.
- It also owes the project's handoff for the stream itself, as after
  a landing, unless nobody had handed off in the stream (0039).
- Work in the main checkout that this session has not been seen to
  do is taken for its own if it is alone there, and not if another
  session is.
- Refusals counted over the missing worktree are forgotten, so a
  session already stuck this way recovers too.
- A session started in the worktree has no main checkout to go back
  to. It is let go, its user is told at each stop and how much was
  not handed off, and nothing is logged against the main checkout.
- The refusal for a missing marker names the folder.

Why not the alternatives:

- Have `heeded streams --drop` leave a pass. It would miss a
  worktree removed with git, and a pass lasts ten minutes.
- Have `--drop` refuse while a session is kept in the worktree.
  heeded cannot tell a session that is over from one that is idle.
- Skip the ask when the project's handoff was rewritten before the
  drop. Another session may have written it, so it would not show
  that this stream was folded in.

## Consequences

- Amends 0037: a pass is no longer the only way back.
- A stream merged by hand, folded in and then dropped asks its
  session for the project's handoff once more than needed. `heeded
  stream land` does not.
- A worktree moved with `git worktree move` looks removed from where
  it was: its session goes back to the main checkout, and its work
  in the moved worktree is owed there.
