FROM rust:1.98-alpine AS builder
WORKDIR /app
RUN apk add --no-cache musl-dev
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked && rm -rf src
COPY src src
RUN touch src/main.rs && cargo build --release --locked

FROM alpine:3.22 AS runtime
RUN apk add --no-cache ca-certificates && adduser -D -H -u 10001 typserif
USER typserif
ENV MCP_TRANSPORT=http
ENV MCP_HOST=0.0.0.0
ENV MCP_PORT=8080
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s CMD wget -q -O /dev/null "http://127.0.0.1:${MCP_PORT}/health" || exit 1
ENTRYPOINT ["typserif-mcp"]

FROM runtime AS release
ARG TARGETARCH
COPY ${TARGETARCH}/typserif-mcp /usr/local/bin/typserif-mcp

FROM runtime
COPY --from=builder /app/target/release/typserif-mcp /usr/local/bin/typserif-mcp
