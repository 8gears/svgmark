# svgmark-server

An HTTP service that renders svgmark diagrams to SVG, like kroki or mermaid.ink. It is
built to run publicly: inputs are bounded, every render runs in a child process that is
killed at the timeout, and the number of renders at once is capped.

```sh
cargo run --release -p svgbob_server --bin svgmark-server
# or
docker build -f crates/svgbob_server/Dockerfile -t svgmark-server .
docker run --rm -p 3000:3000 svgmark-server
```

## API

| Endpoint | |
|---|---|
| `POST /render` | body: the diagram as text. Returns `image/svg+xml` |
| `GET /svg/<encoded>` | the diagram zlib-deflated and base64url encoded, as kroki does. `/svgbob/svg/<encoded>` is the same, in kroki's url layout |
| `GET /` | live editor: diagram left, svg right, flag controls, shareable links |
| `GET /healthz` | `ok` |
| `GET /metrics` | Prometheus text format |

Query parameters mirror the CLI flags, with `_` or `-`:

| Parameter | Values |
|---|---|
| `sloppiness` | 0 to 3. Above 0 without `font_family`, text uses the hand-drawn font family, as in the CLI |
| `stroke_width` | 0 to 20 |
| `font_size` | 1 to 200 |
| `scale` | 0.1 to 10 |
| `font_family` | letters, digits, spaces, `, ' " - _ .` |
| `background`, `stroke_color`, `fill_color` | css colors: `#2563eb`, `rgb(1,2,3)`, `navy` |
| `embed_font` | a name from the server's allowlist: `excalifont`. Never a file from the request |
| `strict` | `1`: warnings fail the request with 422 |

Output is byte for byte what `svgbob_cli` writes with `-o` for the same flags.

Unknown parameters and invalid values are a 400, so a typo does not silently fall back to
a default. Errors are JSON: `{"error": "..."}`.

**Warnings.** Problems with `{tags}` (undefined class, a tag touching two shapes, ...) are
returned in `X-Svgmark-Warnings`, each warning percent-encoded and joined with `, `
(`decodeURIComponent` reverses each part). With `?strict=1` the response is
`422 {"error": "diagram has warnings", "warnings": [...]}` instead.

**Embedding.** Encode the diagram as kroki does:

```python
base64.urlsafe_b64encode(zlib.compress(diagram.encode(), 9)).decode()
```

```markdown
![architecture](https://svgmark.example.com/svg/eNrL19XVtQMABAMBNQ?sloppiness=1)
```

Padding is optional, raw deflate is accepted too. `GET /svg` responses carry
`Cache-Control: public, max-age=<CACHE_MAX_AGE>` and an `ETag` computed from the server
version, the encoded diagram and the query, so `If-None-Match` is answered with 304 without
rendering.

SVG responses carry `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; ...`
and `nosniff`, so an svg opened directly from the service cannot run script. The editor
shows renders in an `<img>`, which never runs script either.

## Status codes

| Code | When |
|---|---|
| 200 | rendered |
| 304 | `If-None-Match` matched |
| 400 | bad parameter, bad encoding, body not utf-8 |
| 413 | body or decompressed diagram over `MAX_BODY_BYTES`, or a grid limit below |
| 422 | `strict` with warnings, render timed out, or the renderer crashed on the input |
| 503 | all render slots busy for `QUEUE_TIMEOUT_MS`, with `Retry-After: 1` |

## Configuration

| Variable | Default | |
|---|---|---|
| `PORT` | 3000 | |
| `MAX_BODY_BYTES` | 65536 | also caps the decompressed `GET /svg` diagram |
| `MAX_ROWS`, `MAX_COLS` | 500, 500 | |
| `MAX_INK` | 5000 | non-blank characters |
| `MAX_TAGS` | 100 | `{tags}` |
| `MAX_TAGGED_AREA` | 20000 | rows x cols, for diagrams with tags |
| `RENDER_TIMEOUT_MS` | 5000 | the worker process is killed after this |
| `MAX_CONCURRENT_RENDERS` | cpu count | worker processes at once |
| `QUEUE_TIMEOUT_MS` | 2000 | wait for a free slot before 503 |
| `CACHE_MAX_AGE` | 86400 | seconds, `GET /svg` only |
| `FONT_DIR` | `/usr/share/svgmark/fonts` | where allowlisted fonts are read from at startup |

## Limits and why

Measured with `examples/stress.rs` (single render, release build, Apple M-series). The
Harbor example (`examples/colors/harbor-architecture.bob`: 52 x 80, 1908 non-blank
characters, 28 tags) renders in 146 ms.

Rendering cost grows faster than input size in several places, so the body limit alone
does not bound it:

| Input | Size | Time |
|---|---|---|
| one line of `+--+ \|a\| <->` | 8 000 cols | 1.2 s |
| same | 65 000 cols (fits in 64 KiB) | 76 s |
| dense 80-column art, no tags | 4 050 / 8 100 / 16 200 chars | 1.1 / 4.6 / 18 s |
| 200 tags in one 205 x 62 box | | 1.5 s |
| 200 tags in one 205 x 502 box | | 12.7 s |
| 1 tag in a box holding 400 small boxes | 67 x 164 | 3.9 s |

Cost of the color engine is about 0.6 µs per tag per grid cell, plus as much again for each
closed shape nested in a tagged region. The limits keep the worst inputs found that pass
them at about 2 s, a 2.5x margin to the 5 s timeout for slower cpus:

| Worst input within the limits | Time |
|---|---|
| dense art, 4 960 non-blank chars | 1.7 s |
| same with `sloppiness=2` | 1.6 s |
| 1 tag, 256 nested boxes | 2.0 s |
| 95 tags in one 97 x 192 box | 1.1 s |

Tags and nested shapes multiply: every tag in a region recomputes the region and all of
its holes. 32 tags in a region with 64 boxes (43 x 76) take 4.4 s, 96 tags with 144 boxes
run for minutes. No cheap pre-check predicts this, which is why each render runs in a
child process that the timeout kills: a thread could only be abandoned, and would keep
its core busy. Spawning the worker costs about 5 ms per render.

## Metrics

`svgmark_http_requests_total{method,route,status}`, `svgmark_render_duration_seconds`
(histogram), `svgmark_render_errors_total{reason}` (`limit`, `busy`, `timeout`, `crash`),
`svgmark_renders_in_flight`.

## Deploying

`deploy/svgmark-server.yaml` is an example Deployment and Service: non-root, read-only
root filesystem, probes on `/healthz`, one render slot per cpu of the limit. The image is
static and distroless, and includes Excalifont's Latin subset from Excalidraw with its
SIL Open Font License.

Rate limiting per client belongs in the ingress in front of it.
