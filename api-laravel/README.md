# API Laravel do benchmark

Laravel 13 enxuto: só o framework e o Octane. O que importa pro benchmark:

- `routes/api.php`: rotas
- `app/Http/Controllers/BenchController.php`: endpoints (Query Builder + variante Eloquent)
- `app/Bench/SummaryAggregator.php`: agregação do relatório (mesmas regras do Rust)
- `Dockerfile` + `docker/`: variantes `fpm` (nginx + php-fpm) e `octane` (FrankenPHP)

Como rodar: veja o README da raiz do repositório.
