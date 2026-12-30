# Changelog

## [Unreleased]

## [0.22.0-rc.1] - 2026-12-30

### Added

- `/heeded:read` makes a session read only: no worktree, no branch
  and no handoff, for questions, a look around or a review of what
  is checked out. It owes nothing so long as it leaves the checkout
  as it found it.
- `heeded stream read [name]` is the command under it. An edit
  outside the session's scratch folder, or a commit, is refused
  before it is made. A change one of its commands makes is asked
  for at stop until it is put back.
- A read-only session writes throwaway files in `.scratch/<name>/`,
  which git never sees. Scratch nothing was written in for 7 days is
  removed by the next `heeded stream read`, and `heeded streams`
  lists what is there. `streams.scratch` names another folder.
- `heeded stream write` switches a read-only session to write in the
  same checkout, and `heeded stream start <branch>` gives it a
  worktree. Either way it owes a handoff from then on.

### Changed

- A session that is read only can run beside one that is writing in
  the same checkout. Neither is told to take a worktree, and the
  writer is judged as if it were alone.
- `heeded update` on a pre-release build moves on to the release it
  led up to. It never installs a pre-release.

## [0.21.1] - 2026-12-24

### Changed

- The refusal for a missing `.heeded.json` says which folder it is
  missing from.

### Fixed

- A session whose stream was merged with plain `git merge` and then
  dropped, or whose worktree was removed with git, was refused at stop
  for a missing `.heeded.json`, and after that nothing it did was
  logged or asked for. It is now the main checkout's again, and still
  owes what it had not handed off.
- A session started in a worktree that has since been removed is let
  go at stop, and you are told why.

## [0.21.0] - 2026-12-24

### Added

- `heeded handoff` writes the handoff of the checkout you are in, from
  a file (`--from`) or stdin. It refuses text that is not in the shape
  of a handoff and leaves the old one alone.
- `heeded decision "<title>" --from <file>` starts a record with its
  text already in it.

### Changed

- When a session is refused a second time at stop, it is told to say
  what is in its way rather than work around it, and how many refusals
  are left.

### Fixed

- A session moved into a stream by `/heeded:stream` could not write
  that stream's handoff when the notes were hidden or private, so it
  was refused at every stop until heeded gave up. It now has a command
  to write it with.

## [0.20.0] - 2026-12-01

### Added

- `/heeded:close` ends a stream that is not going to be merged, such
  as a pull request review, and cleans up after it: worktree, local
  branch and folder. It only runs when you type it.
- `heeded stream close [name]` is the command under it. It refuses
  while closing would lose work that is not committed or not on any
  other branch or remote, and `--discard` always needs your OK. A
  stream nobody handed off in leaves the project nothing to record.
- `heeded stream start <branch>` checks out a branch that is only on a
  remote, tracking it, so a stream can be a review of someone else's
  work. `--from <ref>` starts a new branch somewhere else.

## [0.19.0] - 2026-12-01

### Added

- `/heeded:stream <branch>` starts a line of work from a session in
  the main checkout: it makes the worktree, moves the session into it
  and gets on with the task there, as that stream's session.
- `/heeded:land` finishes one: it runs the oracle, commits, lands the
  branch on the main checkout's, carries what was left open into the
  project's handoff and clears the stream away. It only runs when you
  type it.
- `heeded stream start <branch>` and `heeded stream land [name]` are
  the commands under those. Landing only fast-forwards, so a stream
  that has fallen behind merges the main branch in from its own
  worktree first, and it goes by `permission.commit`.

- Under Cursor: edits are now seen (they were not), subagents are
  waited for and their work counted as the session's, and a session
  can move into a stream and back.
- `streams.worktrees` sets the folder `heeded stream start` makes
  worktrees in. Left empty it is `.claude/worktrees` under Claude Code
  and `.worktrees` anywhere else.
- `debug.trace` in your config names a file that every hook input is
  written to as your editor sent it, to check heeded against the real
  thing. It holds your commands and prompts, so keep it to yourself.

### Fixed

- Under Cursor, a turn you cut short is no longer answered with a
  demand for the handoff, which started the agent again.

### Changed

- `heeded streams --drop` now removes the stream's worktree and branch
  as well as its folder, where git agrees they hold nothing the main
  checkout lacks.

## [0.18.1] - 2026-12-01

### Added

- A stamped repo's `.heeded.json` now says what heeded is and where it
  comes from, so a session that meets the file without the plugin is
  not left to look the name up. heeded is not on npm; the package of
  that name there is a different project. Run `heeded init` again in a
  repo stamped earlier to add the line to its marker.
- In a stamped repo, a command that would fetch a package named heeded
  from a registry (`npm`, `npx`, `pnpm`, `yarn`, `bun`, `cargo`, `pip`
  and the like) is refused, with where heeded really comes from.

## [0.18.0] - 2026-12-01

### Added

- You can run several lines of work in one repo at once. Give each
  a worktree (`git worktree add <folder> -b <branch>`): a session
  started there is a stream, named for its branch, with a handoff
  and journal of its own. The main checkout keeps the project's
  handoff, as before.
- `heeded streams` lists every stream: its branch, its handoff, the
  moves since, the files it changed, and the files changed in more
  than one place. Each session is told about the others when it
  starts.
- When a stream's branch is merged or deleted, the main checkout is
  asked to carry what its handoff left open into the project's, and
  `heeded streams --drop <name>` removes it.
- `heeded decision "<title>"` starts the next decision record,
  numbered past every branch and worktree, so two streams never take
  the same number.
- Newly stamped notes merge `rework.jsonl` from two branches without
  a conflict.

### Fixed

- A session is no longer made to hand off another session's work in
  the same checkout, and a handoff written by one no longer lets the
  other stop with its own work unrecorded. A second session there is
  told to take a worktree.
- A worktree of a repo that keeps its handoff in private notes is now
  gated. It was left alone.
- A worktree made outside the repo's folder is now gated, and its
  commits and pushes are checked. Neither was.

## [0.17.0] - 2026-10-23

### Added

- `checks.oracle` names the command that proves a repo works, in
  your config or the repo's. Sessions are told it instead of
  `npm run check`, and `heeded init` no longer stamps a
  `package.json` when it is something else.
- `permission.commit` and `permission.push` can be `forbidden`: a
  session's commit or push is then refused instead of asked.

## [0.16.0] - 2026-10-16

### Fixed

- Committing the handoff on its own no longer makes the stop gate ask
  for it again. Committing work still does.
- A session started in a worktree of a stamped repo now writes and is
  checked against that worktree's handoff, and leaves the main
  checkout's notes alone.
- The changelog reminder no longer refuses a command that writes the
  changelog, stages it and commits in one go.
- Listed moves say which session made them when several did, and a
  command with no description shows the program it ran.

## [0.15.0] - 2026-10-16

### Added

- `heeded update` installs the latest release and updates the Claude
  Code plugin in one step, after checking the download against the
  release's checksums. `heeded update --check` says whether there is
  a newer one.

## [0.14.0] - 2026-10-16

### Added

- heeded is MIT licensed, so you can use, change and share it.
- You can keep the handoff and journal in private notes of their own
  while the plan and decisions are tracked: `heeded init --private
  <folder>`. Git never sees that folder, and a commit that carries
  anything from it is refused.

## [0.13.0] - 2026-10-15

### Added

- Ready-made binaries for Windows, Linux and macOS come with each
  release, so you can install heeded without a Rust toolchain.
- `heeded --version` says which build you have.

### Changed

- Where you would be asked before a commit or push, a subagent is now
  refused and told to report back, because a background subagent's
  request never reached you and went through unasked.

### Fixed

- Writing a file through the shell no longer asks for your OK just
  because the file's text mentions a git commit or push.

- Commits and pushes made in a git worktree of an opted-in repo are
  now checked like any other, even when the repo's marker is hidden.
  Before, a subagent working in a worktree skipped every check.
- Commits and pushes in the git checkout that holds an opted-in repo's
  notes are now checked by that repo's settings: secrets are caught,
  and a push asks first. The changelog reminder stays out of notes
  commits.
- heeded no longer briefly locks your repo while it checks for changes,
  so your own git commands cannot fail on a lock it holds.

## [0.12.0] - 2026-10-15

### Changed

- heeded is now one fast program instead of a set of Node scripts.
  Each tool call costs about 11 ms in a repo that has not opted in,
  where it took about 46, and about 70 ms after a change in one
  that has, where it took about 170. Node is no longer needed to
  run it.
- Install it with `cargo install --path .` in this repo; the plugin
  calls `heeded` from your `PATH`.
- Checking an ordinary shell command before it runs no longer
  touches git at all.

## [0.11.0] - 2026-10-15

### Changed

- heeded costs a repo that has not opted in almost nothing: it
  no longer runs git there or writes anything for its sessions.
- The placeholder `package.json` that `heeded init` writes is
  now private like the notes, so a public repo does not show a
  new file you did not ask for.

### Fixed

- A commit made after `cd` into another folder is judged by the
  repo in that folder, not the one the session started in.

## [0.10.0] - 2026-10-15

### Added

- `heeded help` explains every command, and `heeded help <command>`
  (or `--help`) explains one.
- `heeded config` now walks you through every setting and asks for
  each. `--global` edits your own config, `--local` edits the repo
  you are in, where you can also drop a value so yours applies.
  `--show` prints what is in effect without changing anything.
- You can name paths the changelog reminder should ignore, such as
  test folders, with `checks.quiet`.

### Fixed

- Looking at a release or listing tags (`gh release view`,
  `git tag -l`) no longer asks for your permission. Only creating,
  uploading, editing or deleting one does.
- A commit or push into another repo with `git -C` is judged by
  that repo's settings, and left alone if that repo is not set up
  for heeded.

### Changed

- Changing heeded's settings from the command line now asks for
  your permission, the same as editing the file does.

## [0.9.0] - 2026-10-10

### Changed

- The reminder to add a changelog line before a commit is now
  off unless you turn it on. Set `checks.changelog` to `true` in
  your config, or in a repo's `.heeded.json`, to get it back.

## [0.8.0] - 2026-10-10

### Changed

- heeded no longer comes with rules of its own. A session is
  told only what you put in `directives` in your config. If
  you relied on the six that shipped before, add them there.

## [0.7.0] - 2026-10-09

### Added

- `heeded config` writes your config file for you, with every
  setting at its default and your name and email taken from
  git, then shows what is in effect in the repo you are in.
- You can give sessions your own standing directions, such as
  a voice or a style, with `directives` in your config or in a
  repo's `.heeded.json`. Each is a line of text or a file, and
  a repo can replace or switch off one of yours by name.

## [0.6.0] - 2026-10-09

### Added

- You are asked before a session commits, pushes, tags or
  publishes in a stamped repo. Set `permission.commit` or
  `permission.push` to `allow` in `~/.heeded/config.json`, or
  in a repo's `.heeded.json`, to stop being asked.
- A commit is refused if it contains what looks like a key,
  token or password, or a credentials file.
- You can set the name and email commits must carry, and
  whether they may, must or must not credit a model, with
  `identity` in the same config.
- A session is reminded once to add a changelog line when a
  commit has none.
- `heeded retro` and `/heeded:retro` log whether a finished
  task was kept, reworked or discarded, and why.
- A subagent's work is now logged with the session that
  started it, including work in its own git worktree.

### Changed

- A session is no longer made to write the handoff while its
  subagents are still running. It is asked when the last one
  is back.

## [0.5.0] - 2026-10-09

### Changed

- The project is now called heeded. The command is `heeded`,
  a repo opts in with `.heeded.json`, the default notes folder
  is `.heeded`, and the skills are `/heeded:init` and
  `/heeded:handoff`. A repo set up under the old name needs
  its marker file renamed.

## [0.4.0] - 2026-10-09

### Added

- A session in a stamped repo is told your six standing rules
  when it starts: no em or en dashes, tests stay off live
  systems, no credentials in commits, ask before committing or
  pushing, keep a changelog, and write it for the reader.
- `heeded init --tracked`, for when you want a repo's notes
  committed with it.

### Changed

- `heeded init` now keeps the notes it creates out of git. They
  are hidden in that clone only, and your `.gitignore` is not
  touched.

## [0.3.0] - 2026-10-09

### Added

- A repo's notes can live in any folder. `.heeded.json` at the
  root names it, and `heeded init --notes <folder>` sets it.
- A session is told where the notes are when it starts.

### Changed

- A repo now opts in with `.heeded.json`. Having a
  `docs/handoff.md` no longer does anything.
- `heeded init` no longer writes `CLAUDE.md`, `docs/` or
  `.gitignore`. The default notes folder is `.heeded`.

## [0.2.0] - 2026-10-09

### Added

- `heeded init` sets a repo up, without overwriting anything.
- `heeded moves` lists what changed since the last handoff.
- `/heeded:init` and `/heeded:handoff` do the same from inside a
  session.

### Changed

- When a session is refused at stop, it is told to use the
  handoff skill.

## [0.1.0] - 2026-10-09

### Added

- A session cannot stop while it has changed the repo since
  the handoff was last written.
- Every change a session makes is logged to a journal.
