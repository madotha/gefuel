# Development image for the frontend (tools only; the production image is separate).
# Node.js 26.15.0 (LTS), pinned by tag and digest (multi-arch index).
FROM node:26.15.0-trixie-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818

# The container runs as the host user (any UID): node_modules (a named volume, which
# copies these permissions) and the npm cache must be writable for everyone.
ENV HOME=/tmp/home \
    npm_config_cache=/tmp/home/.npm
RUN mkdir -p /work/frontend/node_modules /tmp/home \
    && chmod -R 0777 /work/frontend/node_modules /tmp/home

WORKDIR /work/frontend
