use laravel::prelude::*;
use serde_json::json;

use crate::handlers;

/// Rotas do grupo `api` (prefixo /api), iguais às das outras APIs.
pub fn api(route: &mut Router) {
    route.get("/orders/{id}", handlers::show);
    route.get("/orders", handlers::index);
    route.get("/reports/summary", handlers::summary);
    route.get("/export.csv", handlers::export);
}

/// Fora dos grupos: sem prefixo e sem middleware.
pub fn health(route: &mut Router) {
    route.get("/health", async || Json(json!({ "status": "ok", "runtime": "laravel-rust" })));
}
