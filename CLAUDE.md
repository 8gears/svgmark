# svgmark

Turns ASCII diagrams into SVG, with inline color tags and hand-drawn rendering. A fork of
[svgbob](https://github.com/ivanceras/svgbob). This file is for agents working on the repository;
usage docs for agents that write diagrams live in `llms.txt` and `skills/`.

## Commands

Everything runs through Task; `versions.env` pins the tool versions so a local run matches CI.

```bash
task setup    # linters and git hooks (once)
task check    # every gate CI requires
task --list   # everything else
```

Never inline a build or test command into a workflow. Add it to `Taskfile.yml` and have the
workflow call `task <name>`, or local and CI drift apart. The release jobs are the exception: they
call `packaging/release.py`, because Task is not installed on every release runner.

## Layout

The directory names predate the rename, the crate names do not:

| Directory | Crate | Import |
|---|---|---|
| `crates/svgbob` | `svgmark-core` | `svgmark_core` |
| `crates/svgbob_cli` | `svgmark` (binary `svgmark`, CLI and `svgmark --service`) | |
| `site/wasm` | `svgmark-wasm` (unpublished, the editor on the site) | |

`examples/**/*.bob` have committed SVG renders. `task examples:check` (in CI) fails when one is
stale; after an intended rendering change run `task examples` and commit the SVGs.

`site/static/editor/svgmark.wasm` is committed too, because Cloudflare Pages only runs Hugo.
`task wasm:check` (in CI) fails when it renders unlike the CLI; run `task wasm` and commit it.

## Commits and pull requests

- Conventional commits, and every commit needs `git commit -s` (DCO). The commit-msg hook and the
  `dco` workflow enforce both.
- The repository squash-merges, so **the pull request title is the commit that lands** and the one
  release-please parses. `feat:` is a minor bump, `fix:` a patch.
- Never hand-edit `Changelog.md` entries above the svgbob history, never bump crate versions by
  hand, and never push a `v*` tag. release-please owns all three; see `RELEASING.md`.

## Things that will waste your time if you do not know them

- **Every action is pinned to a full 40-character SHA with a `# vX.Y.Z` comment.** `task lint:repo`
  fails otherwise. Take the SHA from `git ls-remote https://github.com/O/R.git 'refs/tags/vX.Y.Z^{}'`
  (the peeled commit), not from the tag object.
- **This repository is a GitHub fork** of ivanceras/svgbob, so `github.event.repository.fork` is
  true here. Guard jobs with `github.repository == '8gears/svgmark'`, never with
  `!github.event.repository.fork`.
- **Never make a path-filtered workflow a required check.** Require only `required-checks` from
  `ci.yml`; add new gating jobs to its `needs`.
- **`pull_request_target` workflows must never check out the pull request.** `task lint:repo` fails
  if one uses `actions/checkout`.
- **clippy and rustfmt are advisory.** `crates/svgbob/src/lib.rs` has `#![deny(warnings)]` and
  `#![deny(clippy::all)]`, and the inherited code fails newer clippy. Keep new code clean; do not
  mix a mass reformat into a feature change.
- **Shell in workflows and the Taskfile stays under ten lines.** Anything longer goes into a Python
  script under `.github/scripts/` or `packaging/`.
- `cargo deny` (`deny.toml`) checks the release targets only. A new dependency needs a licence on
  its allow list.
