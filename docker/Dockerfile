FROM node:23-slim AS frontend
RUN npm install -g pnpm
WORKDIR /app

COPY pnpm-workspace.yaml .
COPY package.json .
COPY web/package.json ./web/
COPY packages/client/package.json ./packages/client/
COPY pnpm-lock.yaml .
RUN pnpm install --filter pesa-playground --frozen-lockfile --ignore-scripts
COPY web/ ./web/
# Contract output is checked in and verified by CI, so the Node-only build does not invoke Cargo.
RUN cd web && pnpm exec vite build --mode web

FROM rust:1.89 AS builder
WORKDIR /app

# Copy manifests for the ENTIRE workspace so cargo can resolve it.
COPY Cargo.toml Cargo.lock ./
COPY crates/pesa-axum/Cargo.toml ./crates/pesa-axum/
COPY crates/pesa-core/Cargo.toml ./crates/pesa-core/
COPY crates/pesa-actions/Cargo.toml ./crates/pesa-actions/
COPY crates/pesa-macros/Cargo.toml ./crates/pesa-macros/
COPY crates/pesa-runtime/Cargo.toml ./crates/pesa-runtime/
COPY crates/pesa-cli/Cargo.toml ./crates/pesa-cli/

# still copy tauri but we will not be building it.
COPY crates/pesa-tauri/Cargo.toml ./crates/pesa-tauri/

# Create dummy source files for ALL workspace members.
RUN mkdir -p crates/pesa-axum/src && echo "fn main() {}" > crates/pesa-axum/src/main.rs && echo "pub fn lib() {}" > crates/pesa-axum/src/lib.rs
RUN mkdir -p crates/pesa-core/src && echo "pub fn lib() {}" > crates/pesa-core/src/lib.rs
RUN mkdir -p crates/pesa-actions/src && touch crates/pesa-actions/src/lib.rs
RUN mkdir -p crates/pesa-macros/src && touch crates/pesa-macros/src/lib.rs
RUN mkdir -p crates/pesa-runtime/src && echo "pub fn lib() {}" > crates/pesa-runtime/src/lib.rs
RUN mkdir -p crates/pesa-cli/src && echo "fn main() {}" > crates/pesa-cli/src/main.rs && mkdir -p crates/pesa-cli/src/bin && echo "fn main() {}" > crates/pesa-cli/src/bin/pesa_test_runtime.rs
RUN mkdir -p crates/pesa-tauri/src && echo "fn main() {}" > crates/pesa-tauri/src/main.rs && echo "pub fn lib() {}" > crates/pesa-tauri/src/lib.rs

# Build dependencies for ONLY the pesa-axum binary.
RUN cargo build --release --bin pesa-axum

# Now copy the actual application source code for the crates we need.
COPY crates/pesa-axum/src ./crates/pesa-axum/src
COPY crates/pesa-core/src ./crates/pesa-core/src
COPY crates/pesa-actions/src ./crates/pesa-actions/src
COPY crates/pesa-macros/src ./crates/pesa-macros/src
COPY crates/pesa-runtime/src ./crates/pesa-runtime/src

# Build the specific binary again. This will be fast as deps are cached.
# We use touch to ensure the final crate gets recompiled with its new source.
RUN touch crates/pesa-core/src/lib.rs crates/pesa-actions/src/lib.rs crates/pesa-macros/src/lib.rs crates/pesa-runtime/src/lib.rs crates/pesa-axum/src/lib.rs crates/pesa-axum/src/main.rs && cargo build --release --bin pesa-axum

FROM debian:12-slim
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends libssl3 zlib1g libzstd1 && rm -rf /var/lib/apt/lists/* \
    && useradd -ms /bin/bash appuser

USER appuser
WORKDIR /home/appuser/app

COPY --from=frontend /app/web/build ./webroot
COPY --from=builder /app/target/release/pesa-axum .

ENV APP_PORT=3000
ENV RUST_LOG_COLOR=always

# Expose the port the application will run on
EXPOSE ${APP_PORT}
STOPSIGNAL SIGINT

ENV TERM=xterm-256color

# The --webroot flag tells the binary where to find the static frontend files
ENTRYPOINT ["/bin/sh", "-c", "exec ./pesa-axum --webroot ./webroot --port ${APP_PORT}"]
