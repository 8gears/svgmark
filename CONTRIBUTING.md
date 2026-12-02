# Contributing

By contributing you agree that your contribution is licensed under the terms in [LICENSE](LICENSE)
(Apache-2.0).

## Before you start

- Search [existing issues](https://github.com/container-registry/svgmark/issues) first.
- For anything larger than a bug fix, open a
  [feature request](https://github.com/container-registry/svgmark/issues/new?template=feature_request.yml)
  first, so the approach is agreed before the code exists.
- svgmark is a fork of [svgbob](https://github.com/ivanceras/svgbob). A bug that svgbob has as well,
  in code svgmark did not change, is worth reporting upstream too.
- Never open a public issue for a security problem. Follow [SECURITY.md](SECURITY.md).

## Layout

| Directory | Crate | What |
|---|---|---|
| `crates/svgbob` | `svgmark-core` | the library: parsing, color tags, hand-drawn rendering |
| `crates/svgbob_cli` | `svgmark` | the `svgmark` binary |
| `crates/svgbob_server` | `svgbob_server` | HTTP service, not published to crates.io |
| `examples/` | | `.bob` sources with their committed SVG renders |
| `packaging/` | | release tooling and the Homebrew formula |

## Local setup

You need a stable Rust toolchain, Python 3.11 or newer, and [Task](https://taskfile.dev).

```bash
task setup    # installs the linters and the git hooks (lefthook)
task check    # runs the gates CI requires
task --list   # everything else
```

The hooks check YAML, workflows and `cargo check` before a commit, the commit message format and
sign-off when you commit, and run `task check` before a push. Skip them once with `LEFTHOOK=0`.

| Task | What |
|---|---|
| `task build`, `task test` | `cargo build` / `cargo test` for the whole workspace |
| `task deny` | `cargo deny check`: advisories, licences, duplicate crates, sources (`deny.toml`) |
| `task examples` | re-renders `examples/**/*.svg` from their `.bob` sources |
| `task examples:check` | fails if a committed example SVG is stale; CI runs this |
| `task lint:rust`, `task fmt:check` | clippy and rustfmt, advisory for now (see below) |
| `task dist` | packages the host build exactly as a release does |

`lint:rust` and `fmt:check` do not gate yet: the inherited svgbob code has clippy findings and is
not rustfmt-clean. Keep new code clean of both; a separate `style:` pull request will fix the rest
and make them required.

If a change alters rendering on purpose, run `task examples` and commit the updated SVGs in the same
pull request, so reviewers see the visual diff.

## Commits

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/), and every
commit carries a [Developer Certificate of Origin](https://developercertificate.org/) sign-off:

```bash
git commit -s -m "fix(cli): reject an empty input file"
```

Missing a sign-off? `git commit --amend -s` for the last commit, or
`git rebase --signoff origin/master` for the branch.

The type drives the version (see [RELEASING.md](RELEASING.md)):

| Type | Release |
|---|---|
| `feat:` | minor |
| `fix:`, `perf:`, `docs:`, `refactor:`, `revert:` | patch |
| `feat!:` or a `BREAKING CHANGE:` footer | major, minor while below 1.0 |
| `build:`, `ci:`, `chore:`, `style:`, `test:` | none on their own |

Useful scopes: `core`, `cli`, `server`, `site`, `deps`.

## Pull requests

- The **title** must be a conventional commit. The repository squash-merges, so the title becomes the
  commit on `master` and the changelog line. Commit subjects inside the branch matter much less, but
  every commit needs the sign-off.
- Keep a pull request to one change.
- Add or adjust tests for behaviour changes, and update documentation in the same pull request.
- All required checks must pass. If a check is wrong, say so in the pull request rather than working
  around it.

## Review

Maintainers are listed in [MAINTAINERS.md](MAINTAINERS.md). Ping the pull request if it has been
quiet for a week.

## Code of Conduct

Participation is governed by the [Code of Conduct](CODE_OF_CONDUCT.md).
