use std::process::ExitCode;

// Igual ao skeleton oficial (laravel/rust).
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    app::configure().run()
}
