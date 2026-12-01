# 0036: The marker says what heeded is, and registry installs are refused

Date: 2026-12-01T14:38Z
Status: accepted
Proposed by: human (Andrew raised the risk; the three fixes are the model's, and he asked for them built)
Ratified by: claude

## Context

heeded was never published to npm. About twenty days before
this record someone else published a package there under the
same name: a real plugin along the same lines, not a placeholder.
Andrew said so; the package was not examined for this record.

Andrew's point: it ships JSON config too. A session that meets
`.heeded.json` and does not know what it is may look the name
up, and what it finds and can install is that package. Its
authors may mean well. Nothing ties what a session would run to
what this repo's owner chose.

## Assessment

The risk is real, and the model had first called the clash
harmless because no code here resolves through npm. That misses
the agent, which acts on names. Three ways in:

- Deducing the marker. In a clone with a tracked marker and no
  plugin (a cloud session, as the one that wrote this was),
  nothing says what the file is.
- Fixing a missing binary. The hooks and skills call `heeded` by
  name. With the plugin installed and the binary not, every tool
  call fails with "command not found", and `npm i -g heeded`
  looks like the fix. Only the init skill said otherwise.
- Taking over the hook. If a package installs a command named
  `heeded`, it becomes what the harness pipes every hook event
  to. heeded cannot tell from inside that it has been replaced.
  The only defence is that the install never happens.

The same holds for any registry. The README says `cargo install
--path`; shortened to `cargo install heeded` it asks crates.io
for whatever has the name.

None of the fixes below closes this. They narrow it to a session
that ignores a warning in the file it just read. A rename to a
name nobody else holds would close it, and costs the binary, the
config folder, the marker in every stamped repo, the plugin id
and the release URLs. Andrew has not asked for that.

## Decision

- A marker says what heeded is. `heeded init` writes an `about`
  line first in `.heeded.json`: what the file is for, that
  heeded comes only from its GitHub repo, that it is never
  installed from npm or any other registry, and that a session
  missing the command installs nothing and tells whoever it
  works for. It is the fix that reaches a session with no plugin.
- `heeded init` adds the line to a marker that has none, and
  reports the marker as `updated`. This is the one change it
  makes to a file that is already there. A marker that has its
  own `about` keeps it. `heeded config --local` writes it too.
- The three skills and the README say the same. A test holds
  the skills to it.
- In a stamped repo the guard refuses a command that would fetch
  a package named heeded: `npm`, `npx`, `pnpm`, `yarn`, `bun`,
  `cargo`, `pip`, `pipx`, `uv`, `brew` and `gem`, by the bare
  name with or without a version. Not a scoped package, a path,
  or a crate built with `--path` or `--git`. It is refused
  outright, for the session and subagents, whatever the
  permissions say.

Why not the alternatives:

- Ask npm for the name. The package is real and was there
  first on npm, so there is no claim to make.
- Have the hook add the line to old markers. A hook that edits a
  tracked file unasked is the kind of surprise 0011 ruled out.
- A hook command that explains itself when the binary is
  missing. It needs a shell, and the hooks run without one
  (0024).

## Consequences

- Markers stamped before this have no `about` until `heeded
  init` is run in each repo again. Nothing reminds the owner.
- The guard only runs where the binary does, so it does nothing
  for the missing-binary case. The `about` line and the skills
  carry that one.
- The guard is pattern matching (0015): a fetch it does not
  recognise goes through.
- crates.io is not claimed. If the name is free there, publishing
  the crate would hold it; that is Andrew's to do, and the
  guard's wording would then want revisiting.
- `heeded init` no longer leaves an existing marker byte for
  byte as it was: adding the line rewrites it as formatted JSON.
