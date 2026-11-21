# Multi-stage build para Gossnab conforme padrões GOSPLAN e Kollontai
FROM rust:alpine AS builder

RUN apk add --no-cache musl-dev build-base perl make curl

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src

RUN cargo build --release

FROM alpine:3.20

RUN apk add --no-cache ca-certificates openssh-client curl && \
    adduser -D -u 1000 -g 1000 appuser && \
    mkdir -p /data && chown -R 1000:1000 /data

WORKDIR /app
COPY --from=builder /app/target/release/gossnab /usr/local/bin/gossnab
COPY --from=builder /app/target/release/gossnabd /usr/local/bin/gossnabd

ARG KN_CACHEBUST=1
RUN curl -fsSL https://gambi.2lp.in/api/packages/lumen/generic/kombinat/nightly/kn-linux-amd64 -o /usr/local/bin/kn && \
    chmod +x /usr/local/bin/kn

ENV GOSSNAB_DB_PATH=/data/gossnab.db
USER 1000:1000
EXPOSE 8080

ENTRYPOINT ["/usr/local/bin/gossnabd"]
