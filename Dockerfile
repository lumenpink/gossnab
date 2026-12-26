# Multi-stage build para Gossnab conforme padrões GOSPLAN e Kollontai
FROM rust:slim-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev make perl curl ca-certificates && \
    rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src

RUN cargo build --release

FROM debian:bookworm-slim

# zipalign e aapt (aapt2): ferramentas da delivery mobile do kn
# (kombinat#75); apksigner entra pelo jar + wrapper versionados abaixo.
# python3: a curadoria da Banca roda a receita em python
# (scripts/banca_pipeline.py, kombinat#78) de dentro do kn — sem
# ele o spawn morre em ENOENT e a curadoria nunca fecha (gossnab#139).
# jarsigner: assina o index-v1.jar da Pratilera na delivery do kn;
# só existe no JDK headless — com o JRE ele some e a assinatura cai
# no fallback simulado do kombinat, publicando sem assinar (gossnab#147).
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates openssh-client curl git openjdk-17-jdk-headless build-essential zipalign aapt python3 && \
    rm -rf /var/lib/apt/lists/* && \
    useradd -u 1000 -m appuser && \
    mkdir -p /data /usr/local/share/java && chown -R 1000:1000 /data

WORKDIR /app
COPY --from=builder /usr/local/cargo/bin/cargo /usr/local/bin/cargo
COPY --from=builder /usr/local/cargo/bin/rustc /usr/local/bin/rustc
COPY --from=builder /usr/local/rustup /usr/local/rustup
COPY --from=builder /app/target/release/gossnab /usr/local/bin/gossnab
COPY --from=builder /app/target/release/gossnabd /usr/local/bin/gossnabd

COPY apksigner.jar /usr/local/share/java/apksigner.jar
COPY apksigner-wrapper.sh /usr/local/bin/apksigner
RUN chmod +x /usr/local/bin/apksigner

# Origem ancorada e guarda de defasagem do kn (gossnab#128 / gossnab#133 / kombinat#75 / kombinat#93):
# - Default aponta para a release ancorada v0.1.1 do kombinat, com
#   override possivel via KN_REPO / KN_VERSION / KN_URL e KN_SHA256.
# - O build falha explicitamente se o binario nao tiver ERR_ZIPALIGN_MISSING.
ARG KN_REPO=lumenpink/kombinat
ARG KN_VERSION=v0.1.3
ARG KN_URL="https://github.com/${KN_REPO}/releases/download/${KN_VERSION}/kn"
ARG KN_SHA256="e3420ca84d3b1d8401c38a1d66f3173c01b342577fd5f6dc9656d4a28fe43fed"
ARG KN_CACHEBUST=20261124
RUN curl -fsSL "${KN_URL}" -o /usr/local/bin/kn && \
    chmod +x /usr/local/bin/kn && \
    /usr/local/bin/kn --version && \
    if ! grep -qaF "ERR_ZIPALIGN_MISSING" /usr/local/bin/kn; then \
        echo "ERRO: kn embutido defasado — marcador ERR_ZIPALIGN_MISSING (kombinat#75) ausente em /usr/local/bin/kn" >&2; \
        exit 1; \
    fi && \
    if [ -n "${KN_SHA256}" ]; then \
        echo "${KN_SHA256}  /usr/local/bin/kn" | sha256sum -c -; \
    fi && \
    curl -fsSL https://gambi.2lp.in/api/packages/lumen/generic/cccp/nightly/cccp -o /usr/local/bin/cccp && \
    chmod +x /usr/local/bin/cccp

ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/tmp/cargo
ENV PATH="/usr/local/bin:${PATH}"
ENV GOSSNAB_DB_PATH=/data/gossnab.db
USER 1000:1000
EXPOSE 8080

ENTRYPOINT ["/usr/local/bin/gossnabd"]
