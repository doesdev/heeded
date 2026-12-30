---
name: read
description: Make this session read only in a repo stamped for heeded (it has a .heeded.json), with no worktree, no branch and no handoff. For questions about the code or the notes, a look around, or a review of what is checked out, when nothing is to be changed. Use when the user asks for a read-only stream or session, or says the work is only to look or to answer. Also how such a session switches to write when the user then asks for a change.
argument-hint: "[name]"
---

A read-only session is in the repo to look, to run things and
to answer. It takes no worktree and owes no handoff, and it can
run beside a session that is writing in the same checkout. For
work that will change the repo, use the heeded:stream skill
instead.

Run exactly this in the checkout you are in, with a short
kebab-case name for what you are looking into, or with none:

```
heeded stream read <name>
```

If the `heeded` command is not found, stop and tell the user;
never install it from npm or any other
package registry: the package named heeded there is a different
project. heeded comes only from
https://github.com/doesdev/heeded.

It prints `Scratch:` and a folder. From then on:

- Anything you need to write goes in that folder: a script, a
  dump, a draft. Make it by writing there. Git does not see it,
  and heeded throws it away once it has gone a week unwritten,
  so say in your answer what the user would want from it.
- An edit anywhere else in the repo is refused before it is
  made, and so is a commit. Do not look for another way to make
  one.
- Run what you like: the oracle, a search, a build. A command
  that leaves something in the repo is asked for when you stop.
  Put it back, or move it to the scratch folder, and stop again.
- Read the handoff and the plan as you were told at the start.
  You do not write the handoff.

If the user then asks for a change to the repo, switch to write
first. That is theirs to ask for, not yours to decide. Pick one:

- Another session is writing in this checkout, or the change is
  a line of work of its own: use the heeded:stream skill. It
  gives you a worktree and ends read only.
- Otherwise run `heeded stream write`. You then write in this
  checkout, and owe its handoff like any session there, also for
  anything you changed while read only and did not put back.

Scratch is not carried anywhere. Copy what the change needs out
of it yourself.

Do not run this from a subagent: a subagent is its session's,
and is read only when its session is.
