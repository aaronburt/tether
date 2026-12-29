FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY agent agent
COPY core core
COPY server server
COPY desktop desktop
RUN cargo build --locked --release -p tether-agent

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/tether-agent /usr/local/bin/
ENV TETHER_DATA_DIR=/data
ENTRYPOINT ["tether-agent"]
