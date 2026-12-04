#!/usr/bin/env bash
# Junta results/*.json numa tabela em results/RESULTS.md (pronta pra colar num post ou issue).
set -euo pipefail
cd "$(dirname "$0")/.."

shopt -s nullglob
files=(results/*.json)
if [ ${#files[@]} -eq 0 ]; then
  echo "Nenhum resultado em results/. Rode ./bench.sh primeiro."
  exit 0
fi

jq -rs '
  def order: {"php-fpm": 0, "octane": 1, "laravel-rust": 2, "rust": 3}[.target] // 9;
  def torder: {"detail": 0, "list": 1, "eloquent": 2, "summary": 3, "export": 4, "ramp": 5}[.test] // 9;
  def title: {
    "detail": "1. Busca por ID (GET /api/orders/{id})",
    "list": "2. Listagem paginada com join (GET /api/orders)",
    "eloquent": "2b. Listagem via Eloquent (GET /api/eloquent/orders)",
    "summary": "3. Relatório: ~100k linhas agregadas na aplicação",
    "export": "4. Export CSV de 1M de linhas (streaming)",
    "ramp": "5. Rampa até 500 usuários simultâneos"
  }[.] // .;
  "# Resultados\n",
  (group_by(.test) | sort_by(.[0] | torder)[] |
    (map(select(.target == "php-fpm"))[0].rps // null) as $base |
    "## \(.[0].test | title)\n",
    "| Runtime | req/s | vs php-fpm | p50 (ms) | p95 (ms) | p99 (ms) | erros |",
    "|---|---:|---:|---:|---:|---:|---:|",
    (sort_by(order)[] |
      "| \(.target) | \(.rps) | \(if $base and $base > 0 then "\((.rps / $base * 10 | round) / 10)x" else "-" end) | \(.p50_ms) | \(.p95_ms) | \(.p99_ms) | \(.error_rate * 100 * 100 | round / 100)% |"),
    "")
' "${files[@]}" > results/RESULTS.md

cat results/RESULTS.md
