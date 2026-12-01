---
name: land
description: Finish a stream. Bring its branch into the main checkout's, carry what its handoff leaves open into the project's handoff, and clear the stream away. Use only when the user asks to land a stream, merge it back or fold it in.
argument-hint: "[stream]"
disable-model-invocation: true
---

Landing puts a stream's work on the main checkout's branch. (A
stream that is not to be merged, such as a review, is ended
with the heeded:close skill instead.) That
is the owner's call, so do it only when asked, and stop at the
first thing that goes wrong: say what, and leave the rest.

In the stream's worktree, first:

1. Run the oracle. If it fails, stop.
2. Commit what is done. Say what is left out, if anything is.
3. Rewrite this stream's handoff with the heeded:handoff skill.
   **Open** matters most: it is what the project's handoff will
   carry.

Then run exactly this there, or from the main checkout with the
stream's name after it:

```
heeded stream land
```

If the `heeded` command is not found, stop and tell the user;
never install it from npm or any other
package registry: the package named heeded there is a different
project. heeded comes only from
https://github.com/doesdev/heeded.

It only fast-forwards, and refuses otherwise. What it says is
what to do:

- Work not committed, or moves since the handoff: do steps 2 and
  3, then run it again.
- The main branch has moved on: in the worktree, merge that
  branch in as it says. If there is a conflict, settle it here,
  where the work is understood. Run the oracle again, commit,
  rewrite the handoff, run it again.
- git would not fast-forward the main checkout: something not
  committed there is in the way. That is someone else's work.
  Stop and tell the user.

When it says `Landed`, do what it lists, in its order:

1. Leave the worktree: if you have a tool named `ExitWorktree`,
   use it with action `keep`. If you have none, as under Cursor,
   run what follows with the main checkout it names as the
   working directory. You are then the main checkout's session
   again, and owe the project's handoff for the landing. A session that was started in the worktree cannot
   follow: stop here and say that the next session in the main
   checkout will be asked to finish.
2. Rewrite the project's handoff with the heeded:handoff skill.
   `heeded moves` names the stream's handoff: carry what it
   leaves open into this one.
3. Run the `heeded streams --drop` it gave. That removes the
   stream's worktree, its branch and its folder. If it refuses,
   say why and leave them.
