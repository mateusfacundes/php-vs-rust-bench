FROM rust:1-bookworm AS build
WORKDIR /src
# Cache das dependências
COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs && cargo build --release && rm -rf src
COPY src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release

FROM debian:bookworm-slim
# O binário roda a partir do diretório da aplicação (public/, resources/, storage/).
WORKDIR /app
RUN mkdir -p public resources/views storage/app storage/logs
COPY --from=build /src/target/release/bench-api-laravel-rust /usr/local/bin/bench-api-laravel-rust
EXPOSE 8080
CMD ["bench-api-laravel-rust"]
