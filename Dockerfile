FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev gcc
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY web web
RUN cargo build --release --locked

FROM alpine:3
RUN apk add --no-cache chromaprint
COPY --from=build /src/target/release/tessera /usr/local/bin/tessera
ENV CRATE_DB=/data/crate.db CRATE_NO_BROWSER=1 CRATE_REQUIRE_PASSWORD=1
CMD ["tessera"]
