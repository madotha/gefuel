# Development image for the Rust backend (tools only; the production image is separate).
# Pinned by tag and digest (multi-arch index, works on amd64 and arm64).
# Update both on purpose, together with the production Dockerfile.
FROM rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819

# Certificates and curl for downloads, git for cargo-deny (it clones the advisory database); a C toolchain (cc) comes with the base image.
# No OpenSSL headers or pkg-config: TLS is rustls.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl git \
    && rm -rf /var/lib/apt/lists/*

RUN rustup component add rustfmt clippy

# Migration tool and offline query metadata (`cargo sqlx prepare`), pinned.
RUN cargo install --locked sqlx-cli@0.9.1 --no-default-features --features rustls,postgres \
    && rm -rf /usr/local/cargo/registry

# Licence, advisory and source policy (backend/deny.toml), pinned.
RUN cargo install --locked cargo-deny@0.22.3 \
    && rm -rf /usr/local/cargo/registry

# The containers run as the host user (any UID), so the cache directories must be
# writable for everyone. Named volumes mounted here copy these permissions.
# Build output goes to a volume: fast on macOS and keeps target/ out of the repo.
ENV CARGO_TARGET_DIR=/cargo-target \
    HOME=/tmp/home
RUN mkdir -p /usr/local/cargo/registry /usr/local/cargo/git /usr/local/cargo/advisory-dbs /cargo-target /tmp/home /work/backend \
    && chmod -R 0777 /usr/local/cargo/registry /usr/local/cargo/git /usr/local/cargo/advisory-dbs /cargo-target /tmp/home

WORKDIR /work/backend
