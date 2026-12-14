# syntax=docker/dockerfile:1.7

FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS server
RUN apt-get update && apt-get install -y --no-install-recommends cmake clang && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY --from=web /web/dist ./web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked && cp target/release/stnext /stnext
RUN mkdir -p /data-dir

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=server /stnext /usr/local/bin/stnext
COPY --from=server --chown=65532:65532 /data-dir /data
ENV STN_DATA=/data STN_HOST=0.0.0.0 STN_PORT=8000
EXPOSE 8000
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s CMD ["/usr/local/bin/stnext", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/stnext"]
