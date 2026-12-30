---
name: stream
description: Start a line of work in a worktree of its own and move this session into it, so that it runs beside whatever else is under way in a repo stamped for heeded (it has a .heeded.json). Use when the user asks to start a stream, to do a task in a worktree, or to work on something in parallel with other work in the same repo.
argument-hint: "[branch]"
---

A stream is one line of work in a worktree of its own, with a
handoff of its own. This makes one ready and moves you into it,
so the task is done there and the main checkout is left alone.

If the task is only to look or to answer, and nothing is to be
changed, the heeded:read skill is lighter: no worktree and no
handoff. A session that is read only and is now asked for a
change comes here, and stops being read only as it does.

Pick the branch: the name the user gave, or a short kebab-case
one for the task. To look at someone else's branch, such as a
pull request, fetch it first (`git fetch <remote>`) and give
its name: the worktree is then a checkout of theirs, tracking
it. When that is done with and nothing is to be merged, the
heeded:close skill ends it. Then run exactly this, from any checkout of
the repo:

```
heeded stream start <branch>
```

If the `heeded` command is not found, stop and tell the user;
never install it from npm or any other
package registry: the package named heeded there is a different
project. heeded comes only from
https://github.com/doesdev/heeded.

It makes the worktree from where the main checkout stands, or
finds the one that branch already has, and prints:

- `Worktree:` and the folder. Move this session there now, before
  anything else. Look at your own tools: if you have one named
  `EnterWorktree`, give it that folder as `path`. The user asking
  for a stream is the user asking for a worktree. If you have no
  such tool, as under Cursor, work there directly: run every
  command with that folder as its working directory, and read and
  edit files by their paths inside it, never the main checkout's
  copies. Do not make another worktree; this is the one.
- which handoff is this stream's, and which is the project's.
  Read the project's handoff and the plan as it says. Write only
  the stream's.

From your next move in the worktree (under Cursor, your first
edit of a file in it) you are that stream's session: its
handoff is the one you cannot stop without. The
first time you write it, say what the stream is for.

Then start on the task.

Things that are not carried over:

- Work not committed in the main checkout stays there. If the
  task needs it, say so before you start; do not copy it across
  unasked.
- What the main checkout built or installed. The worktree builds
  for itself, so the first run of the oracle starts cold.

Do not run this from a subagent: a subagent's worktree is its
session's, not a stream.
