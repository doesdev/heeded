---
name: handoff
description: Rewrite the repo's handoff.md in its fixed shape from what this session did. Use before stopping after changing a repo stamped for heeded (it has a .heeded.json), and whenever the stop gate refuses.
---

First get the time, where the handoff file is, and the moves
the hook journaled since it was last written. Run exactly
this, from inside the repo:

```
heeded moves
```

If the `heeded` command is not found, stop and tell the user;
never install it from npm or any other
package registry: the package named heeded there is a different
project. heeded comes only from
https://github.com/doesdev/heeded.

Read the file it names as `Handoff:`, then rewrite it whole. In
a linked worktree that file is the stream's own (there is a
`Stream:` line above it), and the project's handoff is left
alone. The shape is fixed:

```
# Handoff

Last session: <the "Now" value> (<agent, such as Claude Code>, <model>)

## Did

## Did not

## Open

## Next
```

- **Did**: what changed, and the proof it works (the command
  run and what it said). Account for every listed move. A
  move marked `outside` was the human's; say so if it matters.
- **Did not**: what was asked for or planned and is not done,
  including anything unverified. Nothing committed counts.
- **Open**: risks, loose ends and questions for the next
  session. Carry forward what is still true from the old
  file; drop what no longer is.
- **Next**: the one thing to start on.

If it lists streams that are done with, this is the main
checkout and their work is now here. For each, read the
handoff it names, carry what is still open into this one, then
run the `heeded streams --drop` it gives.

Write for a reader with none of this conversation. Never take
the time from memory.

Write it through heeded and not with an edit tool: a session
moved into a worktree may be kept from editing the main
checkout, where a stream's handoff often is. Put the text in a
file outside the repo (your scratchpad or the system's temp
folder), then run this, from inside the repo:

```
heeded handoff --from <file>
```

It finds the right handoff by itself. With no `--from` it reads
the text from stdin. If it refuses, it says what the text lacks
and has changed nothing: fix that and run it again. If it cannot
write at all, tell the user what it said; do not save the
handoff somewhere else.

Make this the last change of the turn: any move after it makes
the handoff stale again.
