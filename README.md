# heeded

> Good habits, installed rather than remembered

A Claude Code plugin, and a Cursor one not yet proven there, that enforces a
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

A pre-release, tagged `vX.Y.Z-rc.N`, is on the releases page and is
never what `heeded update` installs. To try one, download its binary
as above, and take the plugin from a checkout at the same tag. From
a pre-release, `heeded update` goes on to the release it led up to
once that is out.

## Usage

```sh
heeded init [dir]                   # stamp a repo; never overwrites
heeded init --notes private/notes   # with the notes somewhere else
heeded init --tracked               # with the notes committed to the repo
heeded moves [dir]                  # what changed since the last handoff
heeded handoff --from draft.md      # write this checkout's handoff
heeded streams [dir]                # the lines of work under way
heeded stream start <branch>        # a worktree made ready for a stream
heeded stream land [name]           # a finished stream into the main branch
heeded stream close [name]          # end one that is not to be merged
heeded stream read [name]           # this session only looks: no worktree
heeded stream write                 # a read-only session writes again
heeded decision "<title>"           # start the next decision record
heeded retro --task ... --outcome ... --class ...   # log how a task went
heeded config                       # step through your settings
heeded help [command]
```

In a session the same things are `/heeded:init`,
`/heeded:handoff` and `/heeded:retro`. `/heeded:stream` starts a
line of work in its own worktree, `/heeded:land` merges it back,
and `/heeded:close` ends one that is not to be merged.
`/heeded:read` makes a session read only, for questions and the
like: no worktree and no handoff.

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

One checkout holds one line of work. To run a second beside it,
give it a worktree. A session started there is a stream: it has a
handoff and journal of its own, and is gated on those and not on
the project's. The main checkout keeps the project's handoff,
whatever branch it is on.

Streams came in 0.18.0. They are tested against real worktrees
with hook events played back, and have had little real use yet.

### From a session: three skills

In a session in the main checkout, with the task in mind:

```
/heeded:stream search
```

The session runs `heeded stream start search`, which makes a
worktree on a new branch `search` from where the main checkout
stands, under `.claude/worktrees/`, and hides that folder from
this clone's git. The session then moves into the worktree and is
that stream's from its next move: it reads the project's handoff,
works there, and cannot stop without the stream's own handoff. The
main checkout is left as it was, free for another session.

When the work is done, in that session or a later one in the
worktree:

```
/heeded:land
```

It runs the oracle, commits, writes the stream's handoff, and
runs `heeded stream land`, which fast-forwards the main checkout's
branch to the stream's. If the main branch has moved on it merges
that into the worktree first, where a conflict can be settled by
the session that knows the work. Then it goes back to the main
checkout, carries what the stream left open into the project's
handoff, and drops the stream: worktree, branch and folder.

`/heeded:land` only runs when you type it. Landing is where a
stream's work reaches the main branch, so it is yours to call,
and `heeded stream land` goes by `permission.commit` as a commit
would.

Not every stream ends in a merge. To review someone's branch,
fetch it and start a stream on its name: the worktree is a
checkout of theirs. When you are done looking:

```
/heeded:close
```

It ends the stream and cleans up after it: worktree, local branch
and folder. If the review found something and the session wrote
it into the stream's handoff, that is carried into the project's
handoff first. If nothing was handed off, the project has nothing
to record and nothing is asked for.

Closing never throws work away by itself. If the stream holds
work not committed, or commits that are on no other branch or
remote here, `heeded stream close` refuses and says what. The
session asks you, and only with your say runs it with
`--discard`, which heeded asks you to confirm whatever your
settings. `/heeded:close`, like `/heeded:land`, only runs when
you type it.

A session started in the worktree itself, and not moved there by
`/heeded:stream`, can land or close but cannot follow the work
back. It stops there, and the next session in the main checkout
is asked to finish.

### Read only: a session with no worktree

A stream is more than a question needs. To ask something of the
repo or its notes, look around, or review what is already checked
out, make the session read only instead:

```
/heeded:read
```

The session runs `heeded stream read`, in whatever checkout it is
in. There is no worktree, no branch and no handoff. It owes
nothing so long as it leaves the checkout as it found it. It can
run beside a session that is writing in the same checkout:
neither is told to take a worktree, and the writer is judged as
if it were alone.

What it needs to write, a script or a dump or a draft, goes in a
scratch folder of its own, `.scratch/<name>/` in that checkout.
The folder above it ignores itself, so git never sees it and
nothing in it is work. It is disposable by being there: the next
`heeded stream read` removes any scratch folder nothing was
written in for 7 days, and `heeded streams` lists what is left.

Read only is checked, not promised:

- An edit anywhere else in the repo is refused before it is made,
  and so is a commit.
- A change that one of its commands makes is found afterwards.
  The session is refused at stop until the checkout is back as it
  was. A change that was put back is logged nowhere.
- What changes at any other time is not its doing. Edit by hand
  beside it as you like.
- Beside a writing session there is no telling whose change it
  was, so it is not held against the reader. It is in the
  writer's checkout, and the writer's to notice.

When you then ask for a change, the session switches to write:
`heeded stream write` to go on in the same checkout, or
`/heeded:stream` for a worktree of its own, which is the one to
take while another session is writing there. From then on it owes
a handoff like any session, also for anything it changed while
read only and had not put back. Scratch stays where it is.

Read only is new in 0.22.0. It is tested with hook events played
back and has not been run in a real session yet.

### By hand, from start to finish

```sh
# 1. a worktree on a new branch, here beside the repo
git worktree add ../myrepo-search -b search

# 2. start a session there and work as usual
cd ../myrepo-search && claude

# 3. from any checkout of the repo: what is under way
heeded streams

# 4. when it is done, merge it from the main checkout
cd ../myrepo && git merge search

# 5. take in what it left open, then drop it
heeded moves
heeded streams --drop search
```

Starting takes no setup. The first session in the worktree is
told it is a stream, named for its branch (`feature/search` is
`feature-search`). heeded writes it a blank handoff, and from its
first change it cannot stop until that handoff is rewritten, like
any session. It is told to read the project's handoff and never
to write it.

While streams run, `heeded streams` lists each one: its branch
and folder, its handoff, the moves since that was written, the
files it changed that the main checkout does not have, and the
files changed in more than one place. Every session is told at
its start which other streams there are and which files it has
changed that they have too. `heeded moves` in a worktree is about
that stream.

Once a stream's branch is merged into the main checkout's, a
session in the main checkout is told the stream is done with, at
its start and by `heeded moves`. Both name the stream's handoff.
What it leaves open is carried into the project's handoff, and
`heeded streams --drop` then removes the stream: its worktree and
its branch, where git agrees they hold nothing more, and its
folder. A session does this itself when it writes the handoff.
Step 5 is the same thing by hand.

### Things to know

- **Put worktrees beside the repo, or ignore their folder.** A
  worktree inside the repo is staged as an embedded repository by
  a plain `git add -A` in the main checkout. `heeded stream start`
  hides `.claude/worktrees/` for you. Claude Code's `--worktree`
  uses the same folder and does not: add it to `.gitignore` or
  `.git/info/exclude`.
- **A session only changes checkout on purpose.** One that `cd`s
  into a worktree is still the checkout's it started in, and owes
  its work there to that handoff. `heeded stream start` and
  `heeded stream land` are what let it move, once each.
- **A session outlives its worktree.** Merge a stream by hand and
  drop it, or remove its worktree with git, and a session that was
  moved into it is the main checkout's again from its next move. It
  keeps what it had not handed off, and owes the project's handoff
  for the stream unless nobody had handed off there. `heeded stream
  land` saves the extra ask. A session started in the worktree has
  nowhere to go back to: it is let go, and says so at each stop.
- **Where a stream's folder is.** Hidden or private notes exist
  only in the main checkout, so `streams/<name>/` is there, and
  every worktree on the machine finds it. Notes committed with
  `--tracked` are on the stream's own branch, under a path nothing
  else writes, so they merge without a conflict. After the merge
  the folder is in the main checkout as committed files:
  `--drop` deletes them, and that deletion is yours to commit.
- **A stream's handoff is written with `heeded handoff`.** Claude
  Code keeps a session it has moved into a worktree from editing
  the main checkout, which is where hidden and private notes are.
  The command takes the text from `--from <file>` or stdin, checks
  its shape, and writes the handoff of the checkout it is run in.
  `heeded decision "<title>" --from <file>` does the same for a new
  record. There is nothing like it for `plan.md`: change that from
  the main checkout.
- **With hidden or private notes there is one plan.** `plan.md`
  and `decisions/` are then a single copy in the main checkout,
  and every stream reads and writes that copy. Nothing merges two
  streams' edits to the plan: the later write wins. heeded does
  not guard this yet.
- **A squash merge is not seen as a merge.** The stream is done
  with once its branch is deleted.
- **A stream follows its branch.** Change branch in a worktree
  and its sessions are on that branch's stream, with that
  stream's handoff. What a session already owed, it still owes
  there.
- **A subagent's worktree is not a stream.** What a subagent
  does there is its session's work, and is owed in that session's
  handoff.
- **Settings come from the marker in force.** A worktree with no
  `.heeded.json` of its own is under the main checkout's, and
  `heeded config --local` there edits that file. Commits and
  pushes in a worktree are checked as the repo's.
- **Each worktree builds for itself.** It has its own `target/`
  or `node_modules`, so its first run of the oracle starts cold.
- **Two sessions in one checkout are not a stream each.** They
  are told apart as far as they can be: each owes a handoff only
  for what changed during its own tool calls, and one's handoff
  does not settle the other's work. The second is told to take a
  worktree, because neither can trust a check run over the
  other's half-done edit. A session that is read only does not
  count as a second: see Read only, above.
- **A fresh clone has no hidden or private notes.** A session in
  one, such as a cloud session, is not gated: it is one task, and
  its branch is its record.
- **Under Cursor** nothing says where a session is working, so
  it becomes a stream's at its first edit of a file in the
  worktree, and stops being one at its next move after landing.
  See Cursor, below. Cursor asks heeded before a command and not
  before an edit, so a read-only session's stray edit is found
  when it stops and not refused beforehand.

`heeded decision "<title>"` starts a decision record with the
next number past every branch and worktree, so two streams never
take the same one. `--from <file>` gives it its text.

## Cursor

The same binary answers Cursor's hooks. The Cursor plugin is in
this repo beside the Claude Code one: link the checkout into
Cursor's folder for local plugins and reload the window.

```sh
ln -s /path/to/heeded ~/.cursor/plugins/local/heeded
```

heeded has never been run inside Cursor by its author. The
adapter was written from Cursor's docs, then corrected against
open-source plugins that have been: payloads the Entire CLI
captured from real sessions, the claude-mem adapter, and Cursor's
own published plugins. Decision 0038 says which claim rests on
which. What differs from Claude Code:

- A turn you cut short, or one that failed, is not answered with
  a demand for the handoff. Cursor would start the agent again.
  The handoff is asked for when a turn next ends by itself.
- Under `cursor-agent -p` neither the prompt nor the stop hook
  fires, so there is no gate there.
- Cursor has no tool an agent can call to move into a worktree.
  `/heeded:stream` makes the worktree in `.worktrees/`, inside
  the workspace, and the agent works in it by path.
- Only shell commands are checked before they run. An edit of
  `.heeded.json` is not stopped for your OK.

To see what Cursor really sends, name a file in your own config:

```json
{ "debug": { "trace": "trace.jsonl" } }
```

Every hook input is then appended to `~/.heeded/trace.jsonl` as
Cursor sent it, with what heeded made of it and answered. The
file holds your commands and prompts, less your address: keep it
to yourself, and switch it off when you have what you need. A few
minutes of it is what turns the adapter from read-about to
checked.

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
  "streams": { "worktrees": "", "scratch": "" },
  "debug": { "trace": "" },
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

`streams.worktrees` is the folder, inside the repo, that
`heeded stream start` makes worktrees in. Left empty it is
`.claude/worktrees` when Claude Code runs the command, which is
where Claude Code keeps its own, and `.worktrees` otherwise.
`streams.scratch` is the folder, inside each checkout, that
read-only sessions write their throwaway files under. Left empty
it is `.scratch`. heeded only uses a folder it made, and removes
what is in it in time, so do not name one you keep things in.
`debug.trace` is read from your own config only, and is described
under Cursor.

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
changelog section. A tag `vX.Y.Z-rc.N` does the same as a
pre-release.

That runs `cargo fmt --check`, `cargo clippy` and `cargo test`; npm
is only the name the check goes by (decision 0003). The Node
version this replaced is in `archive/node-0.11/`.
