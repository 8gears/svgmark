# svgmark --service

`svgmark --service` runs an HTTP API shaped like [kroki](https://kroki.io)'s, rendering
svgmark diagrams to SVG, PNG, JPEG or WebP. It is built to run publicly: inputs are bounded,
every render runs in a child process (`svgmark --render-worker`) that is killed at the
timeout, and the number of renders at once is capped.

```sh
svgmark --service --port 3000 --bind 127.0.0.1
# or the published image; the registry project is not live yet, so build it as below until then
docker run --rm -p 3000:3000 8gears.container-registry.com/svgmark/svgmark
# or, built from the repository
docker build -t svgmark . && docker run --rm -p 3000:3000 svgmark
```

`--port` and `--bind` override the `PORT` and `BIND` environment variables.

## API

Diagram types are `svgmark` and its alias `svgbob`. Formats are `svg`, `png`, `jpeg` (or
`jpg`) and `webp`.

| Request | |
|---|---|
| `GET /{type}/{format}/{encoded}` | the diagram zlib-deflated and base64url encoded, as kroki does |
| `POST /{type}/{format}` | body: the diagram as text, or JSON `{"diagram_source": "..."}` |
| `POST /{type}` | format from `Accept: image/svg+xml`, `image/png`, `image/jpeg` or `image/webp` |
| `POST /` | JSON `{"diagram_source", "diagram_type", "output_format", "diagram_options"}` |
| `GET /` | live editor: diagram left, render right, option controls, shareable links |
| `GET /healthz` | `ok` |
| `GET /metrics` | Prometheus text format |

The examples from kroki's documentation work with the type changed:

```sh
curl https://svgmark.example.com/svgbob/svg --data-raw 'o--> hello'
curl https://svgmark.example.com/ -H 'Content-Type: application/json' \
  -d '{"diagram_source": "o-->", "diagram_type": "svgmark", "output_format": "png"}'
curl https://svgmark.example.com/svgmark/svg/eNpLyUwvSizIUHBXqPZIzcnJ17ULzy_KSanlAgB1EAjQ
```

Encode a diagram for a `GET` url as kroki does:

```python
base64.urlsafe_b64encode(zlib.compress(diagram.encode(), 9)).decode()
```

```markdown
![architecture](https://svgmark.example.com/svgmark/png/eNrL19XVtQMABAMBNQ?style=sketch)
```

Padding is optional; raw deflate is accepted too, which kroki rejects.

### Options

Options are named like the CLI flags. They are taken from the JSON `diagram_options`,
`Kroki-Diagram-Options-<name>` headers and query parameters, in that order of precedence.
`_` and `-` are the same. Unknown options are ignored, as kroki does; a bad value is a 400.

`GET` reads options from the query only and ignores `Kroki-Diagram-Options-*` headers,
unlike kroki. Its responses are cached publicly under the url, so an option taken from a
header would let one request put a different image in a shared cache for everyone asking
for that url. `POST` responses are not cached and read headers.

| Option | Values |
|---|---|
| `style` | `precise`, `sketch` or `comic`, as `--style`; wins over the diagram's legend `style:`. `sketch` embeds Excalifont unless `font-family` is set |
| `stroke-width` | 0 to 20 |
| `font-size` | 1 to 200 |
| `scale` | 0.1 to 10 |
| `font-family` | letters, digits, spaces, `, ' " - _ .` |
| `background`, `stroke-color`, `fill-color` | css colors: `#2563eb`, `rgb(1,2,3)`, `navy` |
| `embed-font` | `excalifont`, the font compiled into the binary. Never a file from the request |
| `raster-scale` | 0.1 to 8, size of png, jpeg and webp as a multiple of the svg's size. Default 1 |
| `animate` | `none`, `flow`, `draw`, `pulse` or `reveal`, each with an optional duration such as `draw 3s`; see the CLI's `--animate`. svg only: png, jpeg and webp ignore it |
| `strict` | `1`: warnings fail the request |

Output is byte for byte what the CLI writes for the same flags and format.

**Warnings.** Problems with `{tags}` (undefined class, a tag touching two shapes, ...) and legend settings are
returned in `X-Svgmark-Warnings`, each warning percent-encoded and joined with `, `
(`decodeURIComponent` reverses each part). With `strict=1` the request fails with 400
`diagram-error` instead, and the JSON error carries a `warnings` array.

**Caching.** `GET` responses carry `Cache-Control: public, max-age=<CACHE_MAX_AGE>` (5 days,
as kroki) and an `ETag` computed from the server version, format, encoded diagram and
query options, so `If-None-Match` is answered with 304 without rendering. Everything the
response depends on is in the url, so no `Vary` is needed.

SVG responses carry `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; ...`
and `nosniff`, so an svg opened directly from the service cannot run script.

### Errors

As kroki: `text/plain` `Error 400: <message>` by default, and with `Accept: application/json`

```json
{"error": {"code": 400, "type": "unsupported-format", "message": "Unsupported output format: pdf for svgmark. Must be one of svg, png, jpeg, webp."}}
```

| Code | Type | When |
|---|---|---|
| 400 | `invalid-request`, `decode`, `unsupported-format`, `missing-format`, `unsupported-mime-type`, `diagram-error` | bad option, encoding, format, Accept, JSON, `strict` with warnings, image over `MAX_PIXELS` |
| 404 | `not-found` | unknown diagram type or path |
| 405 | `method-not-allowed` | `GET /{type}/{format}` without a diagram |
| 413 | `invalid-request`, `decode` | body or decoded diagram over `MAX_BODY_BYTES`, or a grid limit below |
| 500 | `internal` | the renderer crashed on the input |
| 503 | `service-unavailable` | all render slots busy for `QUEUE_TIMEOUT_MS`, with `Retry-After: 1` |
| 504 | `timeout` | not rendered within `RENDER_TIMEOUT_MS` |

## Raster output

PNG, JPEG and WebP are rendered with resvg and tiny-skia, all pure Rust. JPEG is drawn on
the `background` color (over white if it is translucent) at quality 90. WebP is lossless,
encoded with `image-webp`. resvg ignores `@font-face`, so the fonts are loaded into its font
database directly: system fonts, Excalifont from the binary, and the embedded font. Generic
`monospace` resolves to the first installed of Iosevka Fixed, DejaVu Sans Mono, Menlo,
Consolas, Liberation Mono and Courier New. The container image ships DejaVu.

## Configuration

| Variable | Default | |
|---|---|---|
| `PORT`, `BIND` | 3000, 0.0.0.0 | `--port`, `--bind` override them |
| `MAX_BODY_BYTES` | 65536 | also caps the decompressed `GET` diagram |
| `MAX_ROWS`, `MAX_COLS` | 500, 500 | columns are grid cells: a wide (CJK) char counts two |
| `MAX_INK` | 5000 | non-blank characters |
| `MAX_TAGS` | 100 | `{tags}` |
| `MAX_TAGGED_AREA` | 20000 | rows x cols, for diagrams with tags |
| `MAX_PIXELS` | 4000000 | width x height of a raster image |
| `RENDER_TIMEOUT_MS` | 5000 | the worker process is killed after this |
| `MAX_CONCURRENT_RENDERS` | cpu count | worker processes at once |
| `QUEUE_TIMEOUT_MS` | 2000 | wait for a free slot before 503 |
| `CACHE_MAX_AGE` | 432000 | seconds, `GET` only |

## Limits and why

Measured with `examples/stress.rs` (single render, release build, Apple M-series). The
Harbor example (`examples/colors/harbor-architecture.bob`: 52 x 80, 1908 non-blank
characters, 28 tags) renders in about 30 ms.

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

The color engine computes each tagged region and its holes once and reuses them for every
other tag in it, so tags and nested shapes no longer multiply: 32 tags in a region with 64
boxes (43 x 76) take 0.14 s, 96 tags with 144 boxes 1.0 s. The worst inputs found that pass
the limits stay under 2 s on an idle machine, a 2.5x margin to the 5 s timeout:

| Worst input within the limits | Time |
|---|---|
| dense art, 4 960 non-blank chars | 1.5 s |
| same with `style=comic` | 1.6 s |
| 1 tag around 256 boxes (`holes 16`, `STRESS_GAP=8`) | 0.8 s |
| 1 tag in 123 nested boxes (`nested 120`) | 0.9 s |
| 95 tags in one 97 x 192 box | 0.9 s |
| 480 touching pills, 4 800 non-blank chars (240 x 36) | 0.5 s |

Dense art without tags is now the limiting case, so `MAX_INK` is what bounds the time. No
cheap pre-check predicts every slow input, which is why each render runs in a child
process that the timeout kills: a thread could only be abandoned, and would keep its core
busy. Spawning the worker costs about 5 ms per render.

Rasterising adds 20 to 40 ms per render (font database setup and drawing) and memory
proportional to the image: about 20 MB peak per worker for the Harbor example, 38 MB at
the 4 MP `MAX_PIXELS` limit, 130 MB at 16 MP. The pixel limit is what bounds worker
memory: `raster-scale` would otherwise make any diagram arbitrarily large.

## Metrics

`svgmark_http_requests_total{method,route,status}`, `svgmark_render_duration_seconds`
(histogram), `svgmark_render_errors_total{reason}` (`limit`, `busy`, `timeout`, `crash`,
`rejected`), `svgmark_renders_in_flight`.

`method` is one of `GET`, `HEAD`, `POST`, `PUT`, `DELETE`, `OPTIONS`, `PATCH`, or `other`,
and `route` is the matched route pattern or `unmatched`, so clients cannot add series. The
duration histogram counts every render that reached a worker, including timeouts, failures
and renders abandoned because the client disconnected.

## Deploying

`deploy/svgmark.yaml` is an example Deployment and Service: non-root, read-only root
filesystem, probes on `/healthz`, one render slot per cpu of the limit. The image is static
and distroless. It contains Excalifont's Latin subset (SIL Open Font License, see
`crates/svgbob/fonts/`) in the binary and the DejaVu fonts with their license in
`/usr/share/fonts/dejavu`.

Rate limiting per client belongs in the ingress in front of it.
