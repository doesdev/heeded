# heeded

> Good habits, installed rather than remembered

A Claude Code plugin, with a draft for Cursor, that enforces a
small workflow contract in any repo that opts in. One Rust binary
is both the CLI and the hook. So far: `heeded init` stamps a repo with a
notes folder, a hook logs every move that changes the repo to a
journal there, and a session cannot stop while any of those
moves is newer than the handoff. Each worktree is a line of work
of its own, with its own handoff, so several can run at once.

The plan is in [docs/plan.md](docs/plan.md) and the reasons in
[docs/decisions](docs/decisions). The state of play is a handoff
kept in private notes, so it is not in the repo.

## Install

```sh
cargo install --path /path/to/heeded
claude plugin marketplace add /path/to/heeded
claude plugin install heeded@heeded
```

The first line puts `heeded` on the `PATH`. Without a Rust
toolchain, download the binary for your machine from the
[releases](https://github.com/doesdev/heeded/releases) instead,
check it against `SHA256SUMS`, rename it `heeded` (`heeded.exe`
on Windows) and put it on the `PATH`. Builds are for Windows x64,
Linux x64 (static, any distro) and macOS on Apple silicon and
Intel. They are not signed: on Windows, `Unblock-File` clears the
downloaded-file mark, and on macOS, `xattr -d
com.apple.quarantine heeded` does. `heeded --version` says which
one you have. The plugin's hooks and
skills call it by name, so both must be installed, and a new build
of the binary takes effect in the next tool call.

heeded is not on npm, or on any other package registry. The npm
package of that name is a different project, and nothing here
installs from it. A stamped repo's `.heeded.json` says so in its
`about` line, for a session that meets the file with no plugin to
explain it, and in a stamped repo a command that would fetch a
package named heeded from a registry is refused.

To update, run `heeded update`. When a newer release is out it
downloads the binary for your machine, checks it against
`SHA256SUMS` and that it runs, swaps it in, then runs `claude plugin
marketplace update heeded` and `claude plugin update heeded@heeded`.
`heeded update --check` only says whether there is one. It needs
`curl`. A marketplace added from a folder updates from that folder,
so bring that checkout up to date as well.

## Usage

```sh
heeded init [dir]                   # stamp a repo; never overwrites
heeded init --notes private/notes   # with the notes somewhere else
heeded init --tracked               # with the notes committed to the repo
heeded moves [dir]                  # what changed since the last handoff
heeded streams [dir]                # the lines of work under way
heeded decision "<title>"           # start the next decision record
heeded retro --task ... --outcome ... --class ...   # log how a task went
heeded config                       # step through your settings
heeded help [command]
```

In a session the same things are `/heeded:init`,
`/heeded:handoff` and `/heeded:retro`.

## What a stamped repo has

A repo opts in with a `.heeded.json` at its root, which says where
its working notes live:

```json
{
  "about": "This file opts the repo in to heeded ... never installed from npm ...",
  "notes": ".heeded"
}
```

`about` says what heeded is and where it comes from. `heeded init`
adds it to a marker that has none, which is the one change it makes
to a file that is already there. `heeded init` writes the marker, the folder it names, and a
`package.json` with a failing `check` script if the repo has no
`package.json`. It touches nothing else.

```
.heeded.json
.heeded/
  handoff.md      what the last session did and left open
  plan.md         current intent
  decisions/      one record per decision
  rework.jsonl    one line per finished task
  journal.jsonl   one line per move, written by a hook; ignored
  streams/        one folder per stream: its handoff and journal
  .gitignore      ignores the journal
  .gitattributes  merges rework.jsonl from two branches by union
```

The notes are private by default: `heeded init` hides the marker
and the folder from git in that clone (`.git/info/exclude`), so
they are not committed. `--tracked` leaves them visible to git.

The folder can be anywhere: a private checkout nested in a public
repo, an absolute path. The plugin never writes to `docs/` unless
the marker says so.

To track the plan and decisions but not the handoff, give the
handoff and journal a folder of their own:

```json
{ "notes": "docs", "privateNotes": ".heeded" }
```

`heeded init --notes docs --private .heeded` writes that. A new
private folder holds a `.gitignore` of `*`, so git never sees it in
any clone, and a commit carrying anything from it is refused. (This
repo is set up this way.)

## Working in parallel

One checkout holds one line of work. For a second, make a
worktree and start a session in it:

```sh
git worktree add ../myrepo-search -b search
```

Claude Code's `--worktree` does the same. That session is a
stream, named for its branch. It has its own handoff and journal
in `streams/search/`, is gated on those, and is told to read the
project's handoff and never write it. The main checkout keeps the
project's handoff, whatever branch it is on.

Where the stream's folder is depends on where the notes are.
Hidden or private notes exist only in the main checkout, so the
folder is there, and every worktree on the machine finds it. Notes
committed with `--tracked` are on the stream's own branch, under a
path nothing else writes, so they merge without a conflict.

```sh
heeded streams                 # every stream, and what they share
heeded streams --drop search   # once its branch is merged or gone
```

`heeded streams` shows each stream's branch, folder and handoff,
the moves since it was written, the files it changed that the main
checkout does not have, and the files changed in more than one
place. A session is told about the other streams when it starts.
When a stream's branch is merged, the main checkout is asked to
carry what its handoff left open into the project's, then drop it.

Two sessions in the same checkout are told apart as far as they
can be: each owes a handoff only for what changed during its own
tool calls, and one's handoff does not settle the other's work. The
second is told to take a worktree, because neither can trust a
check run over the other's half-done edit.

A fresh clone has no hidden or private notes. A session in one,
such as a cloud session, is not gated: it is one task, and its
branch is its record.

`heeded decision "<title>"` starts a decision record with the
next number past every branch and worktree, so two streams never
take the same one.

## Settings

Your defaults go in `~/.heeded/config.json`. A repo's
`.heeded.json` can override any of them. `heeded config` writes
the file if it is missing, with your name and email from git, and
shows what is in effect in the repo you are in.

```json
{
  "permission": { "commit": "ask", "push": "ask" },
  "identity": { "name": "", "email": "", "attribution": "any" },
  "checks": { "oracle": "npm run check", "changelog": false, "quiet": [] },
  "directives": {}
}
```

Those are the defaults. `ask` means you are asked before a
session commits, or before anything leaves the machine (push,
tag, publish, release); `allow` means you are not; `forbidden`
means it is refused outright. With an
identity set, a commit under any other git author is refused.
`attribution` is `any`, `required` or `forbidden`, and is about
`Co-Authored-By` lines. Commits are also scanned for secrets.
`checks.oracle` is the command a session is told proves the repo
works; `heeded init` only stamps a `package.json` for it while it is
`npm run check`. With `checks.changelog` on, a commit that touches no
`CHANGELOG.md` is refused once with a reminder, and goes through
when the same command is run again. `checks.quiet` lists paths that
never need a changelog line, such as test folders.

`directives` are your own standing directions to a session, shown
to it at the start in every stamped repo. Name them as you like.
Each is a line of text or a file beside the config that holds it:

```json
{
  "directives": {
    "voice": "Write code the way the andrew-carpenter-voice skill describes.",
    "style": { "file": "style.md" }
  }
}
```

A repo's `.heeded.json` can add its own, replace one of yours by
name, or switch one off with `false`. A file is cut at 4000
characters, and a repo can only name files inside itself.

heeded comes with no rules of its own. What a session is told
at the start is where the notes are, and your directives.

A repo is gated only when both the marker and the handoff it
points at exist. Everything else is left alone.

## Develop

```sh
npm run check
```

CI runs the same check on Windows, Linux and macOS for every push.
Pushing a tag `vX.Y.Z` that matches `Cargo.toml` builds the release
binaries and publishes them with the notes from that version's
changelog section.

That runs `cargo fmt --check`, `cargo clippy` and `cargo test`; npm
is only the name the check goes by (decision 0003). The Node
version this replaced is in `archive/node-0.11/`.
