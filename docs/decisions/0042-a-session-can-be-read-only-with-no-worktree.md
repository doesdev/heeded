# 0042: A session can be read only, with no worktree

Date: 2026-12-30T07:41Z
Status: accepted
Proposed by: human (Andrew: worktree streams are unwieldy for work that persists nothing, such as questions of the repo or of what it knows; scratch there is always plainly disposable; a way to switch to write would be good; the design is the model's)
Ratified by: claude

## Context

0035 gave a line of work one shape: a worktree, a branch and a
handoff. 0039 added an ending for a stream that never merges,
because reviews were being run in them. Andrew reported that
this is still too much for work that leaves nothing behind:
asking questions of the repo, or of the knowledge it holds. Such
a session may write scratch items, always disposable. He asked
for a read-only option, and for a way to switch from it to
write.

What a session that only looks met before this:

- Alone in the main checkout it was owed nothing (0006), until
  it wrote one scratch file in the repo. Then it was refused at
  stop until it rewrote the project's handoff, replacing what
  the last working session left there with an account of a
  question.
- Beside a session at work in the main checkout it was told to
  take a worktree, and that session was told the same about it
  (0035). Both were then judged call by call, at a `git status`
  before each.
- In a stream of its own it cost a worktree, a branch, a cold
  build and a close.

## Assessment

Ratified. The gate is there so that work is not lost between
sessions. A session that makes none has nothing to lose, and
each step the gate asks of it is the friction that gets a tool
switched off. 0039 said the same of a review that found nothing.

Two things keep this from being a switch that turns the gate
off. Read only has to be checked and not promised, or it is a
way to skip the handoff. And leaving it has to lead into the
gate, not round it.

Scratch has to be where a harness lets a session write, which is
inside the checkout (0037, 0040), and where git does not look,
or it is work. That it is disposable should come from where it
is, not from how a file is named.

## Decision

- `heeded stream read [name]` makes the session that runs it
  read only in the checkout it is in. No worktree, no branch, no
  handoff and no stream folder. A skill, `/heeded:read`.
- It is the session that is read only, not the checkout. It is
  kept in the session's state, and set by a pass (0037) that the
  hook after the command takes. Only a shell command that itself
  says `stream read` takes it, so a pass left by a person at a
  terminal makes nobody read only. A subagent cannot take it.
- A read-only session owes no handoff while it leaves the
  checkout as it found it. What it changes is held in its state
  and not journaled. Once the checkout is back as it was before
  the first of those changes, they are forgotten. While any is
  held, it is refused at stop with the list, and told to put it
  back or to switch.
- It is held to what changes while a command of its own runs,
  which is marked before and after as calls in a shared checkout
  are (0035), and to an edit of its own that was not refused.
  What changes at any other time, between its calls or between
  its turns, is someone else's: the owner at their editor.
- An edit by an edit tool to any file in the repo outside the
  session's scratch is refused before it is made. So is a commit,
  and `heeded stream land`. A subagent's too.
- Scratch is `<streams.scratch>/<name>/` in the checkout:
  `.scratch` unless set, and the name given or the time. The
  folder above it ignores itself, as private notes do (0031),
  with a `.gitignore` whose first line says it is heeded's
  scratch. Git sees nothing in it, so the fingerprint of the
  tree does not change and nothing written there is work. A
  session's own folder is made by whoever first writes in it.
- heeded throws scratch away. `heeded stream read` removes every
  scratch folder nothing was written in for 7 days. Only under a
  folder whose `.gitignore` is the one heeded writes: a folder
  that is already there without it is refused, never taken over.
  That keeps the sweep out of the private notes, should
  `streams.scratch` ever name them.
  `heeded streams` lists what is left.
- A session that is read only and has kept to it is left out
  when another asks who else is in its checkout. A writer beside
  a reader is judged as when alone, pays for no marks, and is not
  told to take a worktree. Nor is the reader.
- Beside a writer, what changes while a read-only session's call
  runs is not held against it. There is no telling whose it is
  (0035), and with a writer there most of it is the writer's. It
  falls to the writer, as a change between its tool calls does.
- `heeded stream write` switches back, in the same checkout, by
  a pass of its own. `heeded stream start` leaves that pass as
  well: the guard sees a session's first edit in its new worktree
  before any hook has moved it there. Any move to another
  checkout ends read only. What was held is then journaled and
  owed, like any move.
- The guard does not ask the owner before a switch. It loses
  nothing and leads into the gate. The skill says a switch is the
  user's to ask for.

Why not the alternatives:

- Leave it, since a session that changes nothing is owed nothing
  already. The cost is in the scratch file and in the warning to
  the second session, and neither goes away.
- A scratch folder that is not work, and no mode. Then a writer
  cannot know the other session is harmless, and nothing keeps a
  question from becoming an edit in someone else's checkout.
- A read-only stream with a folder under `streams/` and a close.
  A name to keep, an entry on the board and a step to end it are
  what was asked to be taken away. Nothing needs ending: only
  scratch outlives the session, and that is swept.
- Scratch in the system's temp folder. A harness that confines a
  session to the project asks before each write there (0037).
- Scratch in the notes. Tracked notes are seen by git, and a
  session in a worktree cannot edit the main checkout's (0040).
- Hold a reader beside a writer to what changes during its
  calls, as two writers are held. A reader runs long commands,
  the oracle among them, while the writer edits. It would be
  refused for the writer's work and could put nothing back.
- Make a reader a writer by itself at its first change. Then
  read only promises nothing, and the first stray file costs the
  handoff rewrite this was meant to save.

## Consequences

- Amends 0035: more than one session in a checkout is supported
  when all but one are read only.
- Beside a writer, a change a read-only session makes through a
  command is not seen as its own. It is in the writer's checkout
  and the writer owes it, or it is logged as the human's if it
  falls between the writer's turns.
- Alone, if someone else changes the checkout while the session
  holds a change (the human, between its turns), the checkout can
  never again be as it was found. The session then has to switch
  to write and say so in a handoff, or is let go after three
  refusals (0006).
- A change by hand that lands while a read-only session's
  command is running is taken for the command's.
- Alone, each command of a read-only session costs one more
  `git status`, before it runs.
- Work a read-only session's subagent does in a worktree of its
  own is held and cannot be seen put back, with the same way out.
- Notes git does not see, hidden or private, can still be changed
  by a command unnoticed: `heeded retro`, `heeded decision`. Only
  the edit tools are refused there.
- An edit tool cannot write an ignored build file either. A
  command can, so the oracle still runs.
- A session that had work not handed off when it went read only
  still owes that handoff.
- Scratch is not carried into a worktree by `heeded stream
  start`. It stays in the checkout it was written in until swept.
- A repo that already has a `.scratch` of its own must name
  another folder in `streams.scratch`.
- Under Cursor heeded is asked before a command and not before an
  edit, so a stray edit there is found at stop and not refused.
  Whether Cursor's shell event carries the command the pass is
  matched on has not been seen.
- Never run under Claude Code or Cursor. To check there: that
  the hook after `heeded stream read` carries the command, that
  the reason for a refused edit reaches the model, and that a
  session may write under `.scratch/` without being asked.
