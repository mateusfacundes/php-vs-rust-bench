use laravel::config::database::Database;
use laravel::config::{self, Env};

// Conexão padrão vinda de DB_CONNECTION, DATABASE_URL e DB_MAX_CONNECTIONS.
#[config::section]
fn database(env: &Env) -> Database {
    Database::from_env(env)
}
