FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY agent agent
COPY core core
COPY server server
COPY desktop desktop
RUN cargo build --locked --release -p tether-relay

FROM debian:trixie-slim
RUN useradd --system --uid 10001 tether && install -d -o tether /data
COPY --from=build /src/target/release/tether-relay /usr/local/bin/
USER tether
ENV TETHER_DATA_DIR=/data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["tether-relay"]
