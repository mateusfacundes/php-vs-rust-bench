FROM rust:1-bookworm AS build
WORKDIR /src
# Cache das dependências
COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release && rm -rf src
COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim
COPY --from=build /src/target/release/bench-api-rust /usr/local/bin/bench-api-rust
EXPOSE 8080
CMD ["bench-api-rust"]
