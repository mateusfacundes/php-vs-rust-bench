//! API Rust do benchmark (Axum + sqlx).
//! Mesmos endpoints e mesmo contrato JSON/CSV da API Laravel.

mod handlers;

use std::{env, time::Duration};

use axum::{Router, routing::get};
use sqlx::mysql::MySqlPoolOptions;

#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::MySqlPool,
}

#[tokio::main]
async fn main() {
    let url = env::var("DATABASE_URL").unwrap_or_else(|_| "mysql://bench:bench@mysql:3306/bench".into());
    let pool_size: u32 = env::var("DB_POOL").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    let port = env::var("PORT").unwrap_or_else(|_| "8080".into());

    // O MySQL pode ainda estar subindo (seed); tenta por até ~5 minutos.
    let pool = {
        let mut attempt = 0;
        loop {
            match MySqlPoolOptions::new()
                .max_connections(pool_size)
                .min_connections(pool_size)
                .acquire_timeout(Duration::from_secs(30))
                .connect(&url)
                .await
            {
                Ok(pool) => break pool,
                Err(e) if attempt < 60 => {
                    attempt += 1;
                    eprintln!("aguardando MySQL ({attempt}/60): {e}");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                Err(e) => panic!("não foi possível conectar no MySQL: {e}"),
            }
        }
    };

    let app = Router::new()
        .route("/health", get(handlers::health))
        .route("/api/orders/{id}", get(handlers::order_show))
        .route("/api/orders", get(handlers::order_list))
        .route("/api/reports/summary", get(handlers::summary))
        .route("/api/export.csv", get(handlers::export_csv))
        .with_state(AppState { pool });

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await.unwrap();
    eprintln!("api-rust ouvindo em :{port} (pool={pool_size})");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            // `docker stop` envia SIGTERM
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
            tokio::select! {
                _ = term.recv() => {},
                _ = tokio::signal::ctrl_c() => {},
            }
        })
        .await
        .unwrap();
}
