//! API do benchmark em Laravel for Rust.
//! Mesmos endpoints e mesmo contrato JSON/CSV das outras três APIs.

mod config;
mod handlers;
mod routes;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_routing(|routing, _| {
            routing.api(routes::api).routes(routes::health);
        })
        .with_middleware(|middleware, _| {
            // Em produção o Laravel só atende o host do APP_URL; o k6 chama pelo nome do container.
            middleware.trust_hosts(["localhost", "api-laravel-rust"]);
        })
}
