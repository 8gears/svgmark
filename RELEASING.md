# Releasing svgmark

Release artifacts are hosted on `8gears.container-registry.com`, in the public project `svgmark`:

| Artifact | Location |
|---|---|
| Container image | `8gears.container-registry.com/svgmark/svgmark:<version>` and `:latest` |
| Release archives | `8gears.container-registry.com/svgmark/dist:<version>` and `:latest`, an OCI artifact with SBOMs and `SHA256SUMS` |
| Crates | `sparse+https://8gears.container-registry.com/pkg/cargo/svgmark/` |

The Homebrew formula lives in the GitHub repository `8gears/homebrew-tap`, because a tap has to
be a git repository and the registry cannot host formulae. It downloads the archives from
`svgmark/dist`. The GitHub release carries the same files, with attestations.

Two crates are published:

| Crate | Directory | Content |
|---|---|---|
| `svgmark-core` | `crates/svgbob` | the library (Rust import name `svgmark_core`) |
| `svgmark` | `crates/svgbob_cli` | the `svgmark` binary: CLI and `svgmark --service` |

They cannot go to crates.io as well: `svgmark` depends on `svgmark-core` from this registry, and
crates.io rejects dependencies on other registries. `publish = ["svgmark"]` in both manifests
stops an accidental `cargo publish` there.

The HTTP service is a module of the `svgmark` crate, not a crate of its own. The bundled
Excalifont is part of `svgmark-core` and compiled into the binary; its license,
`crates/svgbob/fonts/Excalifont-LICENSE.txt`, is shipped in every archive.

## One-time setup

1. Registry: on `8gears.container-registry.com` create the **public** project `svgmark`, and in it a
   robot account with push and pull on repositories. Store its full name (with the prefix) and
   its secret:

   ```sh
   gh secret set REGISTRY_USERNAME -R 8gears/svgmark
   gh secret set REGISTRY_PASSWORD -R 8gears/svgmark
   ```

   The registry has to write an unset dependency `target` and `registry` as null in the Cargo
   index. A version that writes `""` accepts the crates, but cargo cannot resolve them;
   `publish-crates` then fails after `svgmark-core`, before `svgmark`. Upgrade the registry and
   re-run the job.

2. Homebrew tap: create the public repository `8gears/homebrew-tap` with a
   README so it has an initial commit (the workflow clones it and pushes
   `Formula/svgmark.rb`):

   ```sh
   gh repo create 8gears/homebrew-tap --public --add-readme \
     --description "Homebrew formulae for 8gears tools"
   ```

3. Create a fine-grained personal access token (or a GitHub App token) limited to
   `8gears/homebrew-tap` with `Contents: read and write`, and store it as
   `HOMEBREW_TAP_TOKEN`:

   ```sh
   gh secret set HOMEBREW_TAP_TOKEN -R 8gears/svgmark
   ```

4. Release pull requests: GitHub holds every workflow run on a pull request that
   `github-actions[bot]` pushed at "action required" until a maintainer approves it, so with
   `GITHUB_TOKEN` the `required-checks` context on a release pull request never passes on its
   own. Create a GitHub App with **Contents**, **Pull requests** and **Issues** read and write,
   install it on 8gears/svgmark, and store its ID and key:

   ```sh
   gh variable set RELEASE_APP_ID -R 8gears/svgmark --body <app id>
   gh secret set RELEASE_APP_PRIVATE_KEY -R 8gears/svgmark < app.private-key.pem
   ```

   Without them `release-please.yml` falls back to `GITHUB_TOKEN`; approve the held runs on each
   release pull request from its checks panel.

5. Settings → Actions → General: allow GitHub Actions to create and approve pull requests, or
   release-please cannot open its pull request.

Without the registry secrets or `HOMEBREW_TAP_TOKEN` the respective jobs log a notice and succeed
without publishing, so a GitHub release can be made before either is set up. The formula is only
pushed after the archives it downloads are in the registry.

## How a release happens

Releases are cut by [release-please](https://github.com/googleapis/release-please) from the
conventional commits on `master`. Nobody bumps a version, edits the changelog or pushes a tag.

1. Pull requests are squash-merged with a conventional title (`feat: ...`, `fix(cli): ...`).
2. Every push to `master` runs `.github/workflows/release-please.yml`, which opens or updates a
   `chore: release X.Y.Z` pull request. It bumps `svgmark-core` and `svgmark`, the
   `svgmark-core` requirement in `crates/svgbob_cli/Cargo.toml` and both entries in `Cargo.lock`,
   prepends the entry to `Changelog.md` and updates `.release-please/manifest.json`.

   The release type is `simple` with TOML `extra-files`, not `rust`: the `rust` strategy also
   rewrites the root `Cargo.toml` and fails on a virtual workspace ("is not a package
   manifest"). The `Cargo.lock` paths filter on `@.name.value` because release-please parses TOML
   into tagged values. If a release-please upgrade breaks that, the release pull request leaves
   `Cargo.lock` behind and its `cargo build --locked` fails in CI.
3. Squash-merging that pull request creates the `vX.Y.Z` tag and the GitHub release with the
   changelog entry as notes, then calls `.github/workflows/release.yml` with the tag, which:
   1. checks out the tag, fails if it does not match both crate versions, runs the tests;
   2. builds `svgmark` with `cargo auditable` for `aarch64-apple-darwin`, `x86_64-apple-darwin`,
      `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` and `x86_64-pc-windows-msvc`,
      with both macOS targets in one job because macOS runners are scarce;
   3. writes an SPDX SBOM per archive with syft, from the dependency list cargo-auditable embedded
      in the binary, then `SHA256SUMS` over archives and SBOMs;
   4. attests build provenance for the archives and SBOMs, and uploads everything to the release;
   5. pushes the archives to `svgmark/dist` with oras, then builds the amd64 and arm64 image from
      the Linux archives, so it contains the released binaries, and pushes it to `svgmark/svgmark`;
   6. publishes `svgmark-core`, then `svgmark`, skipping versions already in the registry, so a
      failed run can be re-run;
   7. renders `packaging/homebrew/svgmark.rb` with the release checksums and pushes it to the tap.

release.yml is called rather than triggered by the tag: release-please creates the tag through
the API, and a tag created with `GITHUB_TOKEN` starts no workflow. A tag pushed by hand releases
nothing. To re-run a release that failed before it uploaded archives: Actions → Release → Run
workflow, with the existing tag. Only re-run the newest one: it also moves the `latest` tags and the formula. `v0.1.0` cannot be
re-run, because the jobs use the scripts of the tag and it predates the registry; release a new
version instead.

| Commit type | Bump |
|---|---|
| `feat:` | minor |
| `fix:`, `perf:`, `docs:`, `refactor:`, `revert:` | patch |
| `feat!:`, `fix!:` or a `BREAKING CHANGE:` footer | major, minor while below 1.0 |
| `build:`, `ci:`, `chore:`, `style:`, `test:` | none on their own (hidden in the changelog) |

A push of only hidden types releases nothing. A commit whose files are all under `.github`,
`.release-please`, `site`, `skills` or `llms*.txt` (`exclude-paths`) releases nothing either,
whatever its type: those do not change what is shipped.

`bootstrap-sha` in `.release-please/config.json` is the svgbob commit svgmark forked from, so the
first release does not replay svgbob's history. The manifest starts at `0.0.0` and
`initial-version` is `0.1.0`: the first releasable commit produces `v0.1.0`, which the crates
already carry. Remove `bootstrap-sha` once a release exists; release-please then starts from the
newest tag.

Preview the next release pull request without writing anything:

```sh
npx release-please release-pr --dry-run --token "$(gh auth token)" \
  --repo-url=8gears/svgmark --target-branch=master \
  --config-file=.release-please/config.json --manifest-file=.release-please/manifest.json
```

Before merging a release pull request, check that the proposed bump matches the commits, and
that both crate versions, the `svgmark-core` requirement and the manifest show the new version.

## Verifying a release

```sh
gh release download vX.Y.Z -R 8gears/svgmark
sha256sum -c SHA256SUMS --ignore-missing
gh attestation verify svgmark-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz -R 8gears/svgmark
```

The `.spdx.json` next to each archive lists the crates compiled into that binary.

Check what users install, without logging in:

```sh
docker run --rm 8gears.container-registry.com/svgmark/svgmark:X.Y.Z --version
cargo install --index sparse+https://8gears.container-registry.com/pkg/cargo/svgmark/ svgmark@X.Y.Z --root /tmp/svgmark
brew install 8gears/tap/svgmark && brew test svgmark
```

Once a release passes these checks, remove the notes that say the registry is not live yet:
`grep -rn "not live yet" README.md docs site/content skills llms-full.txt`, and the
"From the first registry release on" in `README.md` and `site/content/_index.html`.

To publish a release that ran before the registry secrets or the tap existed, set them up and
re-run only the `registry` and `crates` jobs of its original run (`homebrew` follows `registry`).
GitHub allows that for 30 days, and they reuse the archives of that run. Do not use Run workflow
for a release that already has archives: it rebuilds them and replaces the published files with
ones that have other checksums. After 30 days, release a new version. Do that for `v0.2.0` too:
its scripts push neither `dist:latest` nor `SHA256SUMS`, which the documented download needs.

## Checking the packaging locally

```sh
task dist                             # host build, packaged as release.yml does
python3 packaging/release.py check-version v0.1.0
cargo package -p svgmark-core -p svgmark --registry svgmark \
  --config 'registries.svgmark.index="sparse+https://8gears.container-registry.com/pkg/cargo/svgmark/"'
```

## Testing the formula locally

```sh
cargo build --release -p svgmark --target aarch64-apple-darwin
python3 packaging/release.py package aarch64-apple-darwin --out-dir /tmp/dist
# the formula needs a checksum for every platform; copies are fine for a local test
for t in x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
  cp /tmp/dist/svgmark-v0.1.0-aarch64-apple-darwin.tar.gz /tmp/dist/svgmark-v0.1.0-$t.tar.gz
done
python3 packaging/release.py sums /tmp/dist
brew tap-new local/svgmarktest --no-git
python3 packaging/release.py formula v0.1.0 /tmp/dist/SHA256SUMS \
  "$(brew --repository local/svgmarktest)/Formula/svgmark.rb" --url-base file:///tmp/dist
brew install local/svgmarktest/svgmark && brew test local/svgmarktest/svgmark
brew audit --strict --formula local/svgmarktest/svgmark
brew uninstall svgmark && brew untap local/svgmarktest
```
