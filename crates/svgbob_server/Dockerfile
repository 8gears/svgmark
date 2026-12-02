# syntax=docker/dockerfile:1.7
# Build from the repository root:
#   docker build -f crates/svgbob_server/Dockerfile -t svgmark-server .

FROM rust:1.94-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p svgbob_server --bin svgmark-server \
    && cp target/release/svgmark-server /svgmark-server

# Excalifont's Latin subset as Excalidraw ships it, pinned by commit and checksum.
# The source file carries the font's SIL Open Font License, which has to travel with it.
FROM scratch AS fonts
ARG EXCALIDRAW=https://raw.githubusercontent.com/excalidraw/excalidraw/61623bbeba08fd802d23df46ceb8861c6a9a6180/packages/excalidraw/fonts/Excalifont
ADD --chmod=644 --checksum=sha256:e4423b318e11432aff2e6e865e300b7ca270f92321a3f56632268fede01c1b48 \
    ${EXCALIDRAW}/Excalifont-Regular-a88b72a24fb54c9f94e3b5fdaa7481c9.woff2 /Excalifont-Regular.woff2
ADD --chmod=644 --checksum=sha256:db994e57791014204ba89e7ff902f2409b46ace3cd53907c3b4ac0e88d8e18c9 \
    ${EXCALIDRAW}/index.ts /Excalifont-LICENSE.txt

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /svgmark-server /usr/local/bin/svgmark-server
COPY --from=fonts / /usr/share/svgmark/fonts/
ENV PORT=3000 FONT_DIR=/usr/share/svgmark/fonts
EXPOSE 3000
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/svgmark-server"]
