FROM rust:1-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates
WORKDIR /app
COPY . .
RUN cargo build --release --locked

FROM debian:bookworm-slim
COPY --from=build /app/target/release/one-proof /usr/local/bin/one-proof
ENV ONE_PROOF_ADDR=0.0.0.0:4100
EXPOSE 4100
USER nobody
CMD ["one-proof"]
