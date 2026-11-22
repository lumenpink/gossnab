# Multi-stage build para Gossnab conforme padrões GOSPLAN e Kollontai
FROM rust:alpine AS builder

RUN apk add --no-cache musl-dev build-base perl make curl

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src

RUN cargo build --release

FROM alpine:3.20

RUN apk add --no-cache ca-certificates openssh-client curl git libgcc openjdk17-jre-headless && \
    adduser -D -u 1000 -g 1000 appuser && \
    mkdir -p /data /usr/local/share/java && chown -R 1000:1000 /data

WORKDIR /app
COPY --from=builder /usr/local/cargo/bin/cargo /usr/local/bin/cargo
COPY --from=builder /usr/local/rustup /usr/local/rustup
COPY --from=builder /app/target/release/gossnab /usr/local/bin/gossnab
COPY --from=builder /app/target/release/gossnabd /usr/local/bin/gossnabd

COPY apksigner.jar /usr/local/share/java/apksigner.jar
COPY apksigner-wrapper.sh /usr/local/bin/apksigner
RUN chmod +x /usr/local/bin/apksigner

ARG KN_CACHEBUST=1
RUN curl -fsSL https://gambi.2lp.in/api/packages/lumen/generic/kombinat/nightly/kn -o /usr/local/bin/kn && \
    chmod +x /usr/local/bin/kn && \
    curl -fsSL https://gambi.2lp.in/api/packages/lumen/generic/cccp/nightly/cccp-linux-amd64 -o /usr/local/bin/cccp && \
    chmod +x /usr/local/bin/cccp

ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/tmp/cargo
ENV PATH="/usr/local/rustup/toolchains/stable-x86_64-unknown-linux-musl/bin:/usr/local/bin:${PATH}"
ENV GOSSNAB_DB_PATH=/data/gossnab.db
USER 1000:1000
EXPOSE 8080

ENTRYPOINT ["/usr/local/bin/gossnabd"]
