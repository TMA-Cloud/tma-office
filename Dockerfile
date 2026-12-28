# syntax=docker/dockerfile:1.7
# tma-office: the office pages of TMA Cloud and the small server that hands them out.
#
#   docker build --build-arg VERSION=<version> -t tma-office .
#
# TMA Cloud's compose file starts it; it needs no setting, volume or key.

ARG RUST_VERSION=1
ARG TRUNK_VERSION=0.22.1

# The pages: the ArtCraft editors compiled to WebAssembly by trunk, with the fonts, dictionaries and reading models
# they fetch.
FROM rust:${RUST_VERSION}-trixie AS pages
ARG TRUNK_VERSION
RUN rustup target add wasm32-unknown-unknown \
    && curl -fsSL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" | tar -xz -C /usr/local/bin
WORKDIR /src
COPY . .
# The cache below hides `target`, so what was downloaded before moves out of it. Each file is checked again.
RUN mkdir -p target/data && mv target/data /downloaded
# Browsers take the packed copies, so the large files need no plain one in the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=tma-office-pages,target=/src/target \
    rm -rf dist \
    && mkdir -p target/data && cp -rn /downloaded/. target/data/ \
    && cargo xtask pages --release \
    && find dist -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.ttf' -o -name '*.dic' -o -name '*.aff' \) -delete \
    && cp -r dist /pages

# The server.
FROM rust:${RUST_VERSION}-trixie AS server
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=tma-office-server,target=/src/target \
    cargo build --release --locked -p tma-office \
    && cp target/release/tma-office /tma-office

# Runtime: glibc and nothing else, as TMA Cloud's own image.
FROM gcr.io/distroless/cc-debian13
ARG VERSION=unknown
LABEL org.opencontainers.image.title="TMA Office" \
      org.opencontainers.image.description="Office pages for TMA Cloud" \
      org.opencontainers.image.source="https://github.com/TMA-Cloud/tma-office" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}"
COPY --from=server /tma-office /usr/local/bin/tma-office
COPY --from=pages /pages /app/pages
COPY LICENSE THIRD-PARTY.md /app/
USER 1001:1001
EXPOSE 3200
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["tma-office", "healthcheck"]
ENTRYPOINT []
CMD ["tma-office"]
