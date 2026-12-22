# Website job (.github/workflows/deploy-workers.yml): Go 1.27.4, Node 24, Bun and Rust 1.100.1 with the wasm32 target.
# The system libraries Chromium needs are baked in; keep PLAYWRIGHT in step with bun.lock.
FROM docker.io/oven/bun:1.5.0 AS bun
FROM docker.io/library/node:24.24.0-trixie-slim AS node
FROM docker.io/library/golang:1.27.4-trixie
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
ARG RUSTUP=1.29.4
ARG RUSTUP_SHA256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
ARG RUST=1.100.1
ARG PLAYWRIGHT=1.66.1
RUN set -eu; \
    ln -s /usr/local/bin/bun /usr/local/bin/bunx; \
    curl -fsSL -o /tmp/rustup-init "https://static.rust-lang.org/rustup/archive/${RUSTUP}/x86_64-unknown-linux-gnu/rustup-init"; \
    echo "${RUSTUP_SHA256}  /tmp/rustup-init" | sha256sum -c -; \
    chmod +x /tmp/rustup-init; \
    /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain "${RUST}" --target wasm32-unknown-unknown; \
    rm /tmp/rustup-init; \
    git config --system --add safe.directory '*'; \
    bunx "playwright@${PLAYWRIGHT}" install-deps chromium; \
    rm -rf /var/lib/apt/lists/* /root/.bun
