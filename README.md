# PHP vs Rust: mesma API, mesmo banco, 1 milhão de registros

Quatro implementações da **mesma API** rodam contra o **mesmo MySQL**, com os mesmos recursos.
O banco tem 100 mil clientes, 1 milhão de pedidos e 2 milhões de itens. O k6 gera a carga e o
Grafana mostra tudo em tempo real.

| Alvo | Stack | Porta |
|---|---|---|
| `php-fpm` | Laravel 13 + nginx + php-fpm (PHP 8.4, OPcache) | 8001 |
| `octane` | Laravel 13 + Octane no FrankenPHP (workers persistentes) | 8002 |
| `laravel-rust` | [Laravel for Rust](https://laravel.com/rust/docs/installation) 0.1.6 (beta) | 8004 |
| `rust` | Rust + Axum + sqlx, sem framework full-stack | 8003 |

```
                         ┌────────────┐
   k6 ──── HTTP ────────▶│  api-*     │──── SQL ───▶ MySQL 8.4 (1M+ linhas)
    │                    └────────────┘                   ▲
    │ remote write             ▲ docker stats             │
    ▼                          │                          │
 Prometheus ◀──── scrape ── exporter (CPU/RAM de cada container)
    │
    ▼
 Grafana (dashboard pronto em http://localhost:3000)
```

## Pré-requisitos

- Docker com Compose v2 (Docker Desktop no Mac/Windows ou Docker Engine no Linux)
- `curl` e `jq` no host (no Windows, use o WSL)
- Pelo menos 4 núcleos e ~6 GB de RAM livres pro Docker (cada API recebe 2 núcleos e 2 GB)

## Rodando

```bash
# 1. Sobe tudo. Na primeira vez o MySQL gera os dados (~1–2 min) antes de ficar "healthy".
docker compose up -d --build
docker compose ps            # espere o mysql ficar (healthy)

# 2. Prova que as quatro APIs devolvem exatamente os mesmos dados
./scripts/parity-check.sh

# 3. Abra o Grafana: http://localhost:3000 (abre direto no dashboard, sem login)

# 4. Roda os cenários (4 alvos x 5 cenários, ~35 min)
./bench.sh
```

Pra rodar só uma parte:

```bash
./bench.sh rust detail
./bench.sh php-fpm,octane eloquent
DURATION=30s COOLDOWN=10 ./bench.sh all summary
```

No fim, `results/RESULTS.md` traz uma tabela por cenário com req/s, p50/p95/p99, taxa de erro
e o ganho sobre o php-fpm.

Pra recomeçar do zero, inclusive o banco: `docker compose down -v`.

## Os cenários

Cada cenário roda nos quatro alvos em sequência, com uma pausa entre eles. No Grafana isso vira
quatro "morros" lado a lado.

| # | Cenário | Endpoint | Carga | O que ele mede |
|---|---|---|---|---|
| 1 | `detail` | `GET /api/orders/{id}` | 50 usuários | Busca por PK + itens. O banco responde em ~1 ms, então sobra o custo do runtime. |
| 2 | `list` | `GET /api/orders?page=N` | 50 usuários | Join + serialização de 50 linhas. |
| 2b | `eloquent` | `GET /api/eloquent/orders?page=N` | 50 usuários | A mesma resposta do `list`, escrita com Eloquent. Só Laravel PHP: mostra o custo do ORM. |
| 3 | `summary` | `GET /api/reports/summary?from=&to=` | 16 usuários | ~100 mil pedidos agregados **na aplicação** (por status, por mês, top 10 clientes, percentis). |
| 4 | `export` | `GET /api/export.csv` | 4 usuários | Streaming de 1M de linhas em CSV. O destaque é a memória. |
| 5 | `ramp` | `GET /api/orders?page=N` | 10 → 500 usuários | Onde cada runtime começa a degradar (p99 e erros). |

Os cenários 1 a 4 rodam 60 s com carga fechada: N usuários em loop, sem pausa. Ou seja, medem o
throughput máximo de cada runtime com os mesmos recursos.

## Por que o teste é justo

- **Mesmo contrato.** O `parity-check.sh` compara as respostas JSON e o CSV byte a byte nos quatro
  alvos. O relatório segue as mesmas regras em todas, inclusive o percentil
  (nearest-rank com aritmética inteira).
- **Mesmos recursos.** `cpus`, `cpuset` e `mem_limit` iguais pras quatro APIs. São 16 workers no
  php-fpm, 16 no Octane e 16 conexões no pool das duas APIs Rust. O limite vale só pras APIs: o
  MySQL e o k6 rodam na mesma máquina, sem limite de CPU, iguais pras quatro.
- **PHP em modo produção.** OPcache com `validate_timestamps=0`, `APP_DEBUG=false`,
  `config:cache`, `route:cache` e php-fpm com `pm = static`. Só o framework e o Octane estão
  instalados, sem pacotes de desenvolvimento.
- **Rust em modo release.** `--release` com LTO, nas duas APIs Rust.
- **Código do dia a dia.** O Laravel PHP usa Query Builder (e Eloquent no 2b), não SQL otimizado à mão.
  O Laravel for Rust usa o Query Builder dele (`db::table`) e SQL cru só no export, igual à versão
  PHP. Ele segue a estrutura do skeleton oficial (`laravel/rust`), só com as rotas de API, sem web,
  sessão ou Inertia. Do skeleton também vem o alocador `mimalloc`, que o Rust puro não usa. O Rust
  puro usa sqlx com structs, sem truques.
- **Aquecimento** antes de cada rodada (OPcache, pool de conexões, buffer pool do MySQL). A API é
  reiniciada antes de cada rodada, então a memória parte do zero.
- **Um alvo por vez** recebe carga, então as APIs nunca disputam o banco.
- **Banco em memória.** `innodb_buffer_pool_size=1G` comporta o dataset inteiro, então o disco da
  máquina não entra na conta.
- **Dados determinísticos.** O seed não usa `RAND()`: quem clonar o repo terá exatamente o mesmo banco.

### Um tropeço que virou regra: `cpuset`

A primeira versão limitava as APIs só com `cpus: 2`. Isso é uma cota de tempo de CPU, não de
núcleos: o container continua vendo todos os núcleos da máquina. O FrankenPHP roda os workers como
threads de um único processo, e essas threads rodavam em paralelo em todos os núcleos. Assim a cota
se esgotava em poucos milissegundos, e o kernel congelava o processo inteiro até a próxima janela
(throttling do CFS). No relatório e no export, o Octane ficava até **5x mais lento que o php-fpm**.

Fixar os núcleos com `cpuset` melhorou bastante o Octane, e a regra vale pras quatro APIs. Mesmo
assim, no relatório e no export (trabalho pesado de CPU) ele continua abaixo do php-fpm, como mostram
os resultados abaixo. Se for limitar CPU de um runtime baseado em threads, fixe os núcleos também.

### Laravel for Rust atrás de um nome de container

Em produção, o Laravel for Rust só atende o host do `APP_URL`. Como o k6 chama a API pelo nome do
container (`api-laravel-rust`), esse host está liberado em `api-laravel-rust/src/lib.rs`
(`trust_hosts`). Sem isso, toda requisição volta `400` e o benchmark mede erros.

## Resultados

Rodada de 3 de dezembro de 2026, numa máquina só: AMD Ryzen 5 5500 (6 núcleos / 12 threads),
32 GB de RAM, Linux 7.2, Docker 29. Versões: PHP 8.4, Laravel 13.45, Octane 2.26 (FrankenPHP
1.14), Laravel for Rust 0.1.6, Axum 0.8.9, sqlx 0.8.6, Rust 1.100, MySQL 8.4. Erros: 0% em
todos os cenários. Valores em requisições por segundo (ganho sobre o php-fpm).

| Cenário | php-fpm | Octane | Laravel for Rust | Rust puro |
|---|---:|---:|---:|---:|
| Busca por ID | 447 | 1.309 (2,9x) | 12.316 (27,6x) | 13.976 (31,3x) |
| Listagem com join | 380 | 766 (2x) | 906 (2,4x) | 906 (2,4x) |
| Relatório (100 mil linhas) | 7,6 | 5,3 (0,7x) | 16 (2,1x) | 27,6 (3,6x) |
| Export CSV (1M linhas) | 2,9 | 1,0 (0,3x) | 1,5 (0,5x) | 2,7 (0,9x) |
| Rampa até 500 usuários | 420 | 801 (1,9x) | 899 (2,1x) | 909 (2,2x) |
| Memória (média dos picos) | 431 MiB | 515 MiB | 79 MiB | 54 MiB |

O que dá pra ler deles:

- **Busca por ID:** o banco responde rápido e as APIs usam os 2 núcleos inteiros. O custo é o do
  runtime: o php-fpm sobe o Laravel a cada request (~4,5 ms de CPU por request), o Rust puro gasta
  ~0,14 ms.
- **Listagem e rampa:** o gargalo é o MySQL. As APIs Rust ficam em ~0,3 núcleo enquanto o MySQL
  usa ~11, por isso as duas empatam.
- **Relatório e export:** o Laravel for Rust fica com cerca de metade do Rust puro. O ganho sobre o
  PHP continua, mas a camada de banco do framework (em beta) custa nesses cenários.

Os números variam de máquina pra máquina. Rode o `./bench.sh` e compare com o seu `results/RESULTS.md`.

## Rodadas extras

- **JIT do PHP:** descomente as linhas de `opcache.jit` em `api-laravel/docker/php.ini` e rode
  `docker compose up -d --build api-php-fpm api-octane`.
- **Mais ou menos recursos:** copie `.env.example` pra `.env` e ajuste `API_CPUS`, `API_CPUSET`
  e `API_MEM`. Depois rode `docker compose up -d` (recria as APIs) e o `./bench.sh`.

## Contrato da API

Todos os valores em dinheiro estão em **centavos** (inteiros), pra não haver diferença de
arredondamento entre as linguagens.

```jsonc
// GET /api/orders/123456
{ "id": 123456, "status": "delivered", "total_cents": 20208, "created_at": "2024-02-15 16:54:24",
  "customer": { "id": 10457, "name": "Samuel Oliveira", "email": "cliente10457@exemplo.com.br", "city": "Porto Alegre" },
  "items": [ { "product_id": 114, "product_name": "Mochila Pro #114", "quantity": 1, "unit_price_cents": 20208 } ] }

// GET /api/orders?page=3  (50 por página, mais recentes primeiro)
{ "page": 3, "per_page": 50, "data": [ { "id": 999900, "status": "delivered", "total_cents": 98778,
  "created_at": "2022-04-21 04:15:00", "customer_name": "Nicolas Gomes" } ] }

// GET /api/reports/summary?from=2024-01-01&to=2024-07-01  ("to" exclusivo; cancelados ficam fora da receita)
{ "from": "2024-01-01", "to": "2024-07-01", "orders": 99673, "billable_orders": 94692,
  "revenue_cents": 14399897873, "avg_ticket_cents": 152070,
  "percentiles": { "p50": 147745, "p90": 274708, "p99": 366559 },
  "by_status": { "delivered": { "orders": 59799, "revenue_cents": 9130644880 } },
  "by_month": [ { "month": "2024-01", "orders": 16132, "revenue_cents": 2450462515 } ],
  "top_customers": [ { "customer_id": 1, "orders": 291, "revenue_cents": 43335261 } ] }

// GET /api/export.csv?limit=N  (padrão e máximo: 1.000.000)
id,customer_id,status,total_cents,created_at
1,165,shipped,37249,2022-03-17 21:21:59
```

`GET /health` devolve `{"status":"ok","runtime":"php-fpm|octane|laravel-rust|rust"}`.

## Estrutura

```
docker-compose.yml        stack completa
bench.sh                  roda os cenários (aquecimento, reinício, pausa)
mysql/init/               schema + seed determinístico (1M pedidos, 2M itens)
mysql/conf.d/             tuning do MySQL
api-laravel/              Laravel 13 (Dockerfile com os targets fpm e octane)
api-laravel-rust/         Laravel for Rust (beta)
api-rust/                 Axum + sqlx, sem framework full-stack
k6/bench.js               cenários de carga
exporter/                 CPU/RAM dos containers pro Prometheus (lê o docker stats)
prometheus/               config do Prometheus (recebe o remote write do k6)
grafana/                  datasource, dashboard provisionado e o script que gera o dashboard
scripts/parity-check.sh   prova que as 4 APIs respondem igual
scripts/report.sh         gera results/RESULTS.md
```

## Problemas comuns

- **APIs reiniciando no começo:** é normal enquanto o MySQL ainda gera os dados. Acompanhe com
  `docker compose logs -f mysql`.
- **Porta ocupada:** as portas do host são 3000, 3307, 8001–8004 e 9090. Troque no
  `docker-compose.yml` se precisar.
- **"range of CPUs is from 0.01 to N" ou erro de `cpuset`:** sua máquina tem menos núcleos do que
  o configurado. Ajuste `API_CPUS` e `API_CPUSET` no `.env` (ex.: `API_CPUSET=0,1`).
- **Gráficos de CPU/RAM vazios:** confira `docker compose logs exporter`. Ele precisa do
  `/var/run/docker.sock` montado.
- **Quer mudar o dashboard?** O JSON é gerado por `grafana/build_dashboard.py`. Edite lá e rode
  `python3 grafana/build_dashboard.py`.
