# 0043: A tag with a suffix is a pre-release

Date: 2026-12-30T15:48Z
Status: accepted
Proposed by: human (Andrew asked for a pre-release tag and a build of it; the design is the model's)
Ratified by: claude

## Context

Read only (0042) has only been tested with replayed events, and
wants trying on real machines before it is everyone's. The
release workflow (0028) built any `v*` tag and published it as an
ordinary release. GitHub calls the newest of those the latest,
and `heeded update` (0032) asks for the latest and takes only
`X.Y.Z`. So a tag such as `v0.22.0-rc.1` would have made `heeded
update` fail on every machine. A build of that version could not
read its own version either, so it could not have been updated.

## Assessment

Ratified. Most of what is untested here is what a harness does,
which no test in this repo can show. A build to install is how
that is found out.

## Decision

- A tag with a dash, by custom `vX.Y.Z-rc.N`, is published as a
  GitHub pre-release. GitHub never names one as the latest.
- `heeded update` counts a pre-release build as older than its
  own `X.Y.Z`, and still refuses a pre-release as a target.
- The version is the same everywhere, suffix included: the crate,
  both plugins, the tag and the changelog section. The section
  of the release that follows takes the pre-releases' in.

Why not a flag to update to a pre-release: it is one download by
hand for the few who want it, and the plugin has to come from a
checkout at that tag anyway.

## Consequences

- Amends 0028 and 0032.
- A pre-release can be tagged on a branch. The check runs on
  Windows and macOS only for master and pull requests, so such a
  build may be of code only tested on Linux.
- Going from one pre-release to the next is by hand.
