# syntax=docker/dockerfile:1
# Production image: one Rust binary plus the built web app, nothing else.
# Build from the repository root:  docker build -f deploy/docker/Dockerfile .
# (or `./dev image`). Builds natively on amd64 and arm64: no emulation, no
# architecture-specific paths. Base images are pinned by tag and digest (multi-arch
# index); update the tags and digests on purpose, together with the dev images.

# The base of the final image. A release pins it (below); the weekly rebuild of the
# newest release (.github/workflows/rebuild.yml) passes the newest digest of the same
# tag, so security updates of the base reach installs without a new Gefuel version.
ARG RUNTIME_BASE=gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd

# --- Stage 1: the web app (SvelteKit static build) ------------------------------
FROM node:26.15.0-trixie-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818 AS web
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm \
    npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

# --- Stage 2: the server (release build) ----------------------------------------
FROM rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS server
WORKDIR /src/backend
# Queries are checked against the committed metadata (backend/.sqlx), not a database.
ENV SQLX_OFFLINE=true \
    CARGO_TARGET_DIR=/cargo-target
COPY backend/ ./
# Parallel compile jobs; empty means cargo's default (all CPUs). ./dev image passes
# CARGO_BUILD_JOBS from .env, so local builds leave room for other services. Not named
# CARGO_BUILD_JOBS here: a build argument is also an environment variable, and cargo
# refuses an empty CARGO_BUILD_JOBS.
ARG BUILD_JOBS=
# The registry and the build output live in cache mounts (fast rebuilds); the binary
# is copied out of the cache mount because the mount is not part of the image.
# Cargo judges by file times, and the cache is shared by every checkout on a machine:
# without the touch it may link our own crates as another checkout (or a newer branch)
# last built them.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/cargo-target \
    find crates -name '*.rs' -exec touch {} + \
    && cargo build --release --locked -p gefuel ${BUILD_JOBS:+--jobs "$BUILD_JOBS"} \
    && install -D -m 0755 /cargo-target/release/gefuel /out/gefuel

# --- Stage 3: the final image ---------------------------------------------------
# distroless "cc" (Debian 13): glibc, libgcc and CA certificates, no shell, no package
# manager. The Rust build links glibc dynamically, so "static" would not run it, and the
# same Debian release as the build stage keeps the glibc versions compatible. The
# "nonroot" variant runs as the numeric user 65532 by default.
FROM ${RUNTIME_BASE}

LABEL org.opencontainers.image.title="Gefuel" \
      org.opencontainers.image.description="Self-hosted, phone-first fuel log" \
      org.opencontainers.image.source="https://github.com/madotha/gefuel" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later"

COPY --from=server /out/gefuel /app/gefuel
COPY --from=web /src/frontend/build /app/public
# The notice, and stations.tsv.gz when it is there (made by .github/workflows/stations.yml;
# by hand: scripts/station-file.py, its stations-2.tsv.gz under this name).
COPY --chmod=a+rX stations/ /app/stations/

ENV STATIC_DIR=/app/public \
    STATIONS_FILE=/app/stations/stations.tsv.gz \
    BIND_ADDR=0.0.0.0:8080
USER 65532:65532
WORKDIR /app
EXPOSE 8080
# The binary checks itself: there is no shell or curl in this image.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD ["/app/gefuel", "healthcheck"]
ENTRYPOINT ["/app/gefuel"]
CMD ["serve"]
