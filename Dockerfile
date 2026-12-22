# syntax=docker/dockerfile:1.7
# docker build -t svgmark .
# docker run -p 3000:3000 svgmark            # the service, see docs/service.md
# docker run -i svgmark --format png < in.bob > out.png  # the CLI: arguments replace --service

# The release replaces this stage with the prebuilt musl binaries, named svgmark-<arch>
# (packaging/release.py push-image), so the image ships the binary of the GitHub release.
FROM rust:1.94-alpine AS build
ARG TARGETARCH
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p svgmark --bin svgmark \
    && cp target/release/svgmark "/svgmark-${TARGETARCH}"

# png, jpeg and webp output draw text with installed fonts, and distroless has none.
# Excalifont, for --style sketch, is compiled into the binary.
FROM --platform=$BUILDPLATFORM debian:12-slim AS fonts
RUN apt-get update && apt-get install -y --no-install-recommends fonts-dejavu-core \
    && mkdir /fonts && cp /usr/share/fonts/truetype/dejavu/DejaVuSans*.ttf /fonts/ \
    && cp /usr/share/doc/fonts-dejavu-core/copyright /fonts/DejaVu-LICENSE.txt

FROM gcr.io/distroless/static-debian12:nonroot
ARG TARGETARCH
COPY --from=build /svgmark-${TARGETARCH} /usr/local/bin/svgmark
COPY --from=fonts /fonts/ /usr/share/fonts/dejavu/
# The OFL requires Excalifont's licence to travel with the binary that embeds it.
COPY crates/svgbob/fonts/Excalifont-LICENSE.txt /usr/share/doc/svgmark/Excalifont-LICENSE.txt
ENV PORT=3000
EXPOSE 3000
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/svgmark"]
CMD ["--service"]
