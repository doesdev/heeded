# 0037: A session moves into a stream, and back, on a pass

Date: 2026-12-01T15:31Z
Status: accepted
Proposed by: human (Andrew asked for a skill that sets up the worktree and takes the session into it, and one for folding back in; the design is the model's)
Ratified by: claude

## Context

0035 made a linked worktree a stream. Starting one was still a
handful of commands to remember, and it meant opening a second
session in the new folder. Andrew asked to be able to open a
session in the main checkout, invoke a skill, and have the agent
set the worktree up and get on with the task there. And the
same for folding the work back in.

Two things stood in the way.

- A session is kept in the checkout it was first seen in, and a
  `cd` does not move it (0033). One that started in the main
  checkout and went to work in a worktree was still the main
  checkout's: its moves there were journaled as work in a side
  worktree and owed to the project's handoff.
- Folding in was spread over `git merge`, the handoff, `heeded
  streams --drop`, `git worktree remove` and `git branch -d`,
  with nothing to say in what order or what to check first.

## Assessment

Ratified. It is the point of the project: the working practice
should be the easy path, not six commands in a README.

Claude Code has the mechanics. Its `EnterWorktree` tool moves a
session into a worktree that already exists, when given a path
under `.claude/worktrees/`, and `ExitWorktree` takes it back.
Its docs say the hooks then report the worktree as `cwd` while
`CLAUDE_PROJECT_DIR` stays the main checkout. So the skills
drive those tools, and heeded has only to agree that the
session has moved.

How it agrees matters. Letting any session that turns up in a
worktree become its stream would undo 0033 and make a subagent's
or a passing `cd` change what a session owes. The move has to be
one the session asked for.

## Decision

- `heeded stream start <branch>` makes a stream ready: a worktree
  on the branch under `.claude/worktrees/`, made from where the
  main checkout stands, or the one the branch already has. It
  hides that folder from the clone's git (`.git/info/exclude`),
  since a plain `git add -A` stages a worktree left visible. It
  writes the stream's blank handoff and prints what a session
  starting there is told.
- It also leaves a pass: a small file in the repo's shared git
  folder, named for the worktree's own git folder, good for ten
  minutes and for one use. It holds how the worktree looked. A
  session kept in the main checkout whose next event is in that
  worktree takes the pass and is the stream's from then on. Its
  first change on the way in is counted against how the worktree
  looked when the pass was left, so nothing is lost in the move.
  What it already owed it still owes, to the stream's handoff.
- `heeded stream land [name]` brings a stream's branch into the
  main checkout's by fast forward only. It refuses while the
  stream has work not committed or moves since its handoff. If
  the main branch has moved on it refuses too, and says to merge
  that into the worktree first. A conflict is then settled in
  the worktree, by the session that knows the work, with the
  oracle run before anything reaches the main branch.
- Run in the stream's worktree, it leaves a pass the other way.
  The session, back in the main checkout, is the project's
  again and owes the project's handoff for the landing, which is
  where `heeded moves` tells it to carry over what the stream
  left open.
- `heeded stream land` goes by `permission.commit`: ask, allow or
  forbidden, as a commit would. It makes no commit of its own, so
  the checks on a commit's message and index do not apply.
- `heeded streams --drop` now clears the whole stream: its
  worktree and its branch, by `git worktree remove` and `git
  branch -d` with no force, so git refuses if either holds
  something the main checkout lacks. Then its folder. Not from
  inside the worktree it would remove.
- Two skills. `/heeded:stream` runs the start, moves the session
  with `EnterWorktree`, or `cd` where there is no such tool, and
  starts the task. `/heeded:land` runs the oracle, commits,
  writes the handoff, lands, returns, folds in and drops.
  `/heeded:land` is set so that only the user can invoke it.

Why not the alternatives:

- Let `EnterWorktree` make the worktree. By default it branches
  from the remote's default branch, not from where the main
  checkout stands, and it names the branch itself.
- Tie the pass to the session's id. Claude Code can put the id
  into a skill's text, but a pass that works without it works
  under any harness, and the window is seconds.
- Have `heeded stream land` merge with a merge commit. Then a
  conflict is settled in the main checkout, under whoever else
  is working there, and before the oracle has run on the result.
- Keep the pass in the notes. Tracked notes would show it as a
  change to the repo. The shared git folder is never tracked and
  every worktree finds it.

## Consequences

- A session started in the worktree itself, and not moved there,
  can land but cannot follow the work back: its harness keeps it
  where it started. It stops after landing, and the next session
  in the main checkout is told to fold the stream in (0035).
- A squash or rebase merge is not what `heeded stream land` does,
  so a repo that wants one lands by hand, and 0035's limit on
  seeing squash merges stands.
- `heeded streams --drop` did less in 0.18.0 and 0.18.1: it left
  the worktree and branch.
- Never run under Claude Code. To check there: that
  `EnterWorktree` accepts the folder `heeded stream start` made,
  that the next hook event reports it as `cwd`, and that
  `ExitWorktree` with `keep` brings the session back with
  `CLAUDE_PROJECT_DIR` unchanged.
- Under Cursor `cwd` is not trusted (0014), so a session there
  does not move. The commands still work by hand.
