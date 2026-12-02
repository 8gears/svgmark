# Releasing svgmark

Two crates are published to crates.io:

| Crate | Directory | Content |
|---|---|---|
| `svgmark-core` | `crates/svgbob` | the library (Rust import name `svgmark_core`) |
| `svgmark` | `crates/svgbob_cli` | the `svgmark` binary: CLI and `svgmark --service` |

The HTTP service is a module of the `svgmark` crate, not a crate of its own. The
container image (`Dockerfile`) is not built by the release workflow. The bundled
Excalifont is compiled into the binary; its license, `crates/svgbob_cli/fonts/Excalifont-LICENSE.txt`,
is shipped in every archive.

## One-time setup

1. crates.io: log in with the GitHub account that should own the crates, create an API
   token with the `publish-new` and `publish-update` scopes, and add it to
   container-registry/svgmark as the Actions secret `CARGO_REGISTRY_TOKEN`:

   ```sh
   gh secret set CARGO_REGISTRY_TOKEN -R container-registry/svgmark
   ```

   After the first release, restrict the token to the crates `svgmark` and `svgmark-core`
   and add co-owners with `cargo owner --add github:container-registry:<team> svgmark`.

2. Homebrew tap: create the public repository `container-registry/homebrew-tap` with a
   README so it has an initial commit (the workflow clones it and pushes
   `Formula/svgmark.rb`):

   ```sh
   gh repo create container-registry/homebrew-tap --public --add-readme \
     --description "Homebrew formulae for container-registry tools"
   ```

3. Create a fine-grained personal access token (or a GitHub App token) limited to
   `container-registry/homebrew-tap` with `Contents: read and write`, and store it as
   `HOMEBREW_TAP_TOKEN`:

   ```sh
   gh secret set HOMEBREW_TAP_TOKEN -R container-registry/svgmark
   ```

Without `CARGO_REGISTRY_TOKEN` or `HOMEBREW_TAP_TOKEN` the respective job logs a notice
and succeeds without publishing, so binaries can be released before either is set up.

## Cutting a release

1. Bump `version` in `crates/svgbob/Cargo.toml` and `crates/svgbob_cli/Cargo.toml`, and
   the `svgmark-core` dependency version in `crates/svgbob_cli/Cargo.toml`. Run
   `cargo build` so `Cargo.lock` follows.
2. Check locally:

   ```sh
   cargo test --workspace
   cargo package -p svgmark-core -p svgmark
   python3 packaging/release.py check-version v0.2.0
   ```

3. Commit, then tag and push the tag:

   ```sh
   git tag -a v0.2.0 -m "svgmark 0.2.0"
   git push svgmark v0.2.0
   ```

`.github/workflows/release.yml` then:

1. fails if the tag does not match both crate versions, runs the tests;
2. builds `svgmark` for `aarch64-apple-darwin`, `x86_64-apple-darwin`,
   `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` and `x86_64-pc-windows-msvc`;
3. creates the GitHub release with the archives, a `.sha256` per archive and `SHA256SUMS`;
4. publishes `svgmark-core`, then `svgmark`, skipping versions already on crates.io, so a
   failed run can be re-run;
5. renders `packaging/homebrew/svgmark.rb` with the release checksums and pushes it to
   the tap.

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
