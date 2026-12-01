---
name: close
description: End a stream that is not going to be merged, such as a pull request review, a trial or work that was given up, and clean up after it. Carries what its handoff leaves open into the project's handoff, then removes its worktree, branch and folder. Use only when the user asks to close, end or clean up a stream without merging it.
argument-hint: "[stream]"
disable-model-invocation: true
---

Closing ends a stream whose work is not going onto the main
branch: a review of someone else's branch, a trial, something
given up. It never throws work away unless the owner says so.
For work that is to be kept, land the stream with the
heeded:land skill, or commit and push it first.

If anything worth keeping came out of it (what a review found,
where it was posted, a question left open), rewrite this
stream's handoff with the heeded:handoff skill before you
close. **Open** is what the project's handoff will carry. If
nothing did, and nobody has handed off in this stream, leave
the handoff alone: the project then has nothing to record.

Then run exactly this in the stream's worktree, or from the
main checkout with the stream's name after it:

```
heeded stream close
```

If the `heeded` command is not found, stop and tell the user;
never install it from npm or any other
package registry: the package named heeded there is a different
project. heeded comes only from
https://github.com/doesdev/heeded.

It refuses while closing would lose something, and says what:

- Work not committed, or commits that are on no other branch or
  remote here. Tell the user exactly what it listed and ask
  whether to keep it or throw it away. Do not decide for them.
  To keep it: commit and push it, or land the stream. Only if
  they say to throw it away, run it again with `--discard`.
  heeded will ask them to confirm that as well.
- Moves since the handoff was written: rewrite the handoff as
  above, then run it again.

When it says `Closed`, do what it lists, in its order:

1. If it was run in the worktree, leave: if you have a tool named
   `ExitWorktree`, use it with action `keep`. If you have none, as
   under Cursor, run what follows with the main checkout it names
   as the working directory. A session that was started in the
   worktree cannot follow: stop here and say that the next
   session in the main checkout will be asked to finish.
2. If it says to, rewrite the project's handoff with the
   heeded:handoff skill. `heeded moves` names the stream's
   handoff: carry what it leaves open into this one.
3. Run the `heeded streams --drop` it gave, if it gave one. That
   removes what is left of the stream. If it refuses, say why and
   leave things as they are.

Run from the main checkout, the command removes the worktree and
branch itself, and there is no step 1.
