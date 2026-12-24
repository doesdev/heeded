# 0040: A handoff is written through heeded

Date: 2026-12-24T07:33Z
Status: accepted
Proposed by: model (Claude, from the first real run of a stream, in another repo)
Ratified by: claude-opus-5-6

## Context

0037 was never run under Claude Code. The first real run, in the
desktop app on Windows with 0.20.0, showed:

- The pass works. `EnterWorktree` took the folder `heeded stream
  start` made, and the next moves were journaled to the stream.
- The session could not then write the stream's handoff. Claude
  Code keeps a session it has moved into a worktree from using its
  edit tools on the main checkout: "This session is isolated in
  the worktree ... Edit the worktree copy of this file instead of
  the shared-checkout path." With hidden or private notes the
  stream's handoff is in the main checkout, and there is no
  worktree copy (0035).
- The stop gate refused three times with the same words, for a
  thing the session could not do.

It was seen again in this repo, whose handoff is private, in the
session that wrote this record. There the refusal also met a file
that did not exist yet, so it is about the folder and not about
the handoff: a record made by `heeded decision`, and `plan.md`,
are out of reach too when the notes are hidden. Those two were
not each tried.

## Decision

- `heeded handoff` writes the handoff of the checkout it is run
  in, from `--from <file>` or stdin. It takes no destination, so
  a stream cannot write the project's with it.
- It refuses text without the fixed shape, and text that is what
  the handoff already says, since the gate goes by the file
  changing. A refusal leaves the file as it was.
- `heeded decision "<title>" --from <file>` makes a record with
  its text in it.
- The handoff skill always writes through the command, whatever
  the checkout, so there is one way to do it. The refusal and
  what a stream is told name it as well.
- The gate is unchanged in what it settles on. A handoff written
  by a command counts as one written by an edit, also with
  another session at work in the worktree.
- A heredoc fed to `heeded handoff` is not classified by the
  guard, as with `cat` and `tee` (0030): a handoff often quotes
  the git commands it reports.
- A refusal that follows another says so, tells the session to
  report what is in its way and not to work around it, and says
  how many are left. There are still three (0006).

Why not the alternatives:

- One command that writes any note. It would let a stream write
  the plan and the project's handoff. Whether a stream may write
  the plan is open in 0035 and Andrew's to settle.
- Keep a stream's handoff in its worktree. Git ignores it there,
  so it would go with the worktree, and 0035 wants it to outlive
  that.
- Have a hook copy a draft over from the worktree. Two copies,
  and a new way for them to disagree.
- Let go after one refusal when nothing has changed since. That
  also lets go of a session that merely ignored the first.

## Consequences

- Amends 0035 and 0037. The way in is now seen to work under
  Claude Code. `ExitWorktree`, `heeded stream land` and `heeded
  stream close` have still not been run there.
- A session moved into a stream cannot change `plan.md` with an
  edit tool where the notes are hidden or private and the plan is
  in them. It has to be done from the main checkout.
- A record can be made from a stream with hidden notes but not
  edited afterwards.
- The shape is now checked when the command is used. A handoff
  written another way is still not checked.
- The skill needs a binary that has the command. The two update
  together through `heeded update`, but a plugin read from this
  checkout with an older binary on the `PATH` does not have it.
