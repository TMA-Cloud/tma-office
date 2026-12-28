# syntax=docker/dockerfile:1.7
# tma-office: the office pages of TMA Cloud and the small server that hands them out.
#
#   docker build --build-arg VERSION=<version> -t tma-office .
#
# TMA Cloud's compose file starts it; it needs no setting, volume or key.

ARG RUST_VERSION=1
ARG TRUNK_VERSION=0.22.1
ARG TRUNK_SHA256=2ab8d548fd5ed9cda50906f61fd8654204e7893bd52ebbfd90533862b7d71ee1

# The pages: the ArtCraft editors compiled to WebAssembly by trunk, with the fonts, dictionaries and reading models
# they fetch.
FROM rust:${RUST_VERSION}-trixie AS pages-build
ARG TRUNK_VERSION TRUNK_SHA256
RUN rustup target add wasm32-unknown-unknown \
    && curl -fsSLo /trunk.tar.gz "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" \
    && echo "${TRUNK_SHA256}  /trunk.tar.gz" | sha256sum -c \
    && tar -xzf /trunk.tar.gz -C /usr/local/bin
WORKDIR /src
COPY . .
# The cache below hides `target`, so what was downloaded before moves out of it. Each file is checked again.
RUN mkdir -p target/data && mv target/data /downloaded
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=tma-office-pages,target=/src/target \
    rm -rf dist \
    && mkdir -p target/data && cp -rn /downloaded/. target/data/ \
    && cargo xtask pages --release

# CI has built and tested them already, so it puts its own in place of this stage: `--build-context pages=dist`.
FROM scratch AS pages
COPY --from=pages-build /src/dist /

# The server, with the C library in it, so it needs nothing from the image.
FROM rust:${RUST_VERSION}-trixie AS server
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=tma-office-server,target=/src/target \
    target=$(rustc --print host-tuple) \
    && RUSTFLAGS='-C target-feature=+crt-static' cargo build --release --locked --target "$target" -p tma-office \
    && cp "target/$target/release/tma-office" /tma-office

FROM gcr.io/distroless/static-debian13
ARG VERSION=unknown
LABEL org.opencontainers.image.title="TMA Office" \
      org.opencontainers.image.description="Office pages for TMA Cloud" \
      org.opencontainers.image.source="https://github.com/TMA-Cloud/tma-office" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}"
COPY --from=server /tma-office /usr/local/bin/tma-office
COPY --from=pages / /app/pages
COPY LICENSE THIRD-PARTY.md /app/
USER 1001:1001
EXPOSE 3200
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["tma-office", "healthcheck"]
ENTRYPOINT []
CMD ["tma-office"]
