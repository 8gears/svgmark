# Svgbob

<a href="https://crates.io/crates/svgbob"><img src="https://img.shields.io/crates/v/svgbob.svg" alt="svgbob’s current version badge" title="svgbob’s current version badge"></a>
[![Documentation](https://docs.rs/svgbob/badge.svg)](https://docs.rs/svgbob/)
[![Test Status](https://img.shields.io/github/actions/workflow/status/ivanceras/svgbob/rust.yml?branch=master&event=push&label=test)](https://github.com/ivanceras/svgbob/actions)
[![License](https://img.shields.io/crates/l/svgbob.svg)](https://github.com/ivanceras/svgbob/blob/master/LICENSE)


Svgbob can create a nice graphical representation of your text diagrams.

Svgbob provides a cli which takes text as an input and creates an svg image as an output.

[**Demo**](https://ivanceras.github.io/svgbob-editor/)


![Screenshot from 2024-11-20 19-27-42](https://github.com/user-attachments/assets/d882e4ae-4c2a-474f-a1d2-3e50536cb222)

[Specification](https://ivanceras.github.io/content/Svgbob/Specification.html)

<a href="https://liberapay.com/ivanceras/donate"><img alt="Donate using Liberapay" src="https://liberapay.com/assets/widgets/donate.svg"></a>

## Install svgmark

svgmark is this fork's CLI: svgbob plus inline color tags and hand-drawn rendering.

Homebrew (macOS, Linux):

```sh
brew install container-registry/tap/svgmark
```

Cargo:

```sh
cargo install svgmark
```

Prebuilt binaries for macOS (arm64, x86_64), Linux (x86_64, aarch64, static musl) and
Windows (x86_64) are attached to each
[GitHub release](https://github.com/container-registry/svgmark/releases), with a
`SHA256SUMS` file:

```sh
base=https://github.com/container-registry/svgmark/releases/download/v0.1.0
curl -LO $base/SHA256SUMS
curl -LO $base/svgmark-v0.1.0-x86_64-unknown-linux-musl.tar.gz
sha256sum --ignore-missing -c SHA256SUMS
tar xzf svgmark-v0.1.0-x86_64-unknown-linux-musl.tar.gz
```

Usage:

```sh
svgmark diagram.bob -o diagram.svg
svgmark diagram.bob --sloppiness 1 > diagram.svg
svgmark build -i 'docs/*.bob' -o docs/svg
svgmark diagram.bob --check    # report tag warnings only, exit 3 if any
svgmark diagram.bob --strict -o diagram.svg  # write the svg, exit 3 on warnings
```

Exit codes: 0 success, 1 input error, 2 usage error or output write failure, 3 warnings
with `--strict` or `--check`.

Output formats are svg, png, jpeg and webp, picked from the `-o` extension or with
`--format`; stdout is svg unless `--format` says otherwise. `--raster-scale 2` doubles the
size of raster images.

```sh
svgmark diagram.bob --sloppiness 1 -o diagram.png
svgmark diagram.bob --format webp --raster-scale 2 > diagram.webp
```

`svgmark --service` runs a kroki-compatible HTTP API with a live editor; see
[docs/service.md](docs/service.md).

## Used by:

- [google/comprehensive-rust](https://github.com/google/comprehensive-rust) via [markdown-svgbob](https://github.com/boozook/mdbook-svgbob)
- [asciidoctor](https://docs.asciidoctor.org/diagram-extension/latest/diagram_types/svgbob/)
- [discourse](https://meta.discourse.org/t/discourse-svgbob/223573)
- [typst/bob-draw](https://typst.app/universe/package/bob-draw/)
- [zola](https://zola.discourse.group/t/diagramming-tool-integrations-plantuml-svgbob-graphviz-etc/269)
- [kroki](https://kroki.io/)
