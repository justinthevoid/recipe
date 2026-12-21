# Rust core parity job (.github/workflows/rust-core.yml): Go is pinned there because encoded profile bytes are golden.
# Go 1.27.4, Node 24 and stable Rust (pinned: the build fails if "stable" is no longer ${RUST_STABLE}).
FROM docker.io/library/node:24.24.0-trixie-slim AS node
FROM docker.io/library/golang:1.27.4-trixie
COPY --from=node /usr/local/bin/node /usr/local/bin/node
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
ARG RUSTUP=1.29.4
ARG RUSTUP_SHA256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
ARG RUST_STABLE=1.100.1
RUN set -eu; \
    curl -fsSL -o /tmp/rustup-init "https://static.rust-lang.org/rustup/archive/${RUSTUP}/x86_64-unknown-linux-gnu/rustup-init"; \
    echo "${RUSTUP_SHA256}  /tmp/rustup-init" | sha256sum -c -; \
    chmod +x /tmp/rustup-init; \
    /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain stable \
      --component clippy,rustfmt --target wasm32-unknown-unknown; \
    rm /tmp/rustup-init; \
    rustc +stable --version | grep -q "^rustc ${RUST_STABLE} "; \
    git config --system --add safe.directory '*'; \
    cargo +stable install cargo-audit --locked --version 0.22.2; \
    rm -rf "$CARGO_HOME/registry" "$CARGO_HOME/git"
