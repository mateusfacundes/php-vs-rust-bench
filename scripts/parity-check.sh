#!/usr/bin/env bash
# Prova que as 4 APIs devolvem EXATAMENTE os mesmos dados (o teste é justo).
# Rode com a stack no ar: ./scripts/parity-check.sh
set -uo pipefail

APIS=("php-fpm:8001" "octane:8002" "rust:8003" "laravel-rust:8004")
URLS=(
  "/api/orders/1"
  "/api/orders/123456"
  "/api/orders/1000000"
  "/api/orders/9999999"
  "/api/orders?page=1"
  "/api/orders?page=777"
  "/api/reports/summary?from=2024-01-01&to=2024-07-01"
  "/api/reports/summary?from=2021-01-01&to=2021-02-01"
  "/api/reports/summary?from=2030-01-01&to=2030-02-01"
)
ok=0
fail=0

for url in "${URLS[@]}"; do
  ref=""
  for api in "${APIS[@]}"; do
    name=${api%%:*}
    port=${api##*:}
    body=$(curl -s "localhost:$port$url" | jq -S . 2>/dev/null || echo "RESPOSTA INVÁLIDA")
    if [ -z "$ref" ]; then
      ref=$body
      refname=$name
    elif [ "$body" != "$ref" ]; then
      echo "DIFERENTE: $url ($name vs $refname)"
      diff <(echo "$ref") <(echo "$body") | head -10
      fail=$((fail + 1))
      continue
    fi
    ok=$((ok + 1))
  done
done

# Eloquent x Query Builder (mesma resposta, caminhos diferentes)
for api in "php-fpm:8001" "octane:8002"; do
  port=${api##*:}
  if [ "$(curl -s "localhost:$port/api/orders?page=42" | jq -S .)" = "$(curl -s "localhost:$port/api/eloquent/orders?page=42" | jq -S .)" ]; then
    ok=$((ok + 1))
  else
    echo "DIFERENTE: eloquent vs query builder (${api%%:*})"
    fail=$((fail + 1))
  fi
done

# CSV byte a byte
ref=""
for api in "${APIS[@]}"; do
  sum=$(curl -s "localhost:${api##*:}/api/export.csv?limit=5000" | md5sum | cut -d' ' -f1)
  if [ -z "$ref" ]; then ref=$sum; ok=$((ok + 1)); continue; fi
  if [ "$sum" = "$ref" ]; then ok=$((ok + 1)); else echo "DIFERENTE: export.csv (${api%%:*})"; fail=$((fail + 1)); fi
done

echo
echo "iguais: $ok | diferentes: $fail"
[ "$fail" -eq 0 ]
