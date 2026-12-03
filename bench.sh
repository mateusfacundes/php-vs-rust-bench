#!/usr/bin/env bash
# Roda os cenários de carga, um alvo por vez, e grava results/*.json.
#
#   ./bench.sh                       # tudo: 4 alvos x 5 cenários (~35 min)
#   ./bench.sh rust detail           # só um alvo e um cenário
#   ./bench.sh php-fpm,rust summary,export
#
# Alvos:    php-fpm, octane, laravel-rust, rust
# Cenários: detail, list, eloquent (só PHP), summary, export, ramp
#
# Variáveis opcionais:
#   DURATION=60s   duração de cada cenário de carga constante
#   VUS=50         sobrescreve o número de usuários virtuais
#   COOLDOWN=20    segundos de pausa entre rodadas (separa os "morros" no Grafana)
#   RESTART=1      reinicia a API antes de cada rodada (memória parte do zero)
set -euo pipefail
cd "$(dirname "$0")"

TARGETS="${1:-all}"
TESTS="${2:-all}"
[ "$TARGETS" = "all" ] && TARGETS="php-fpm,octane,laravel-rust,rust"
[ "$TESTS" = "all" ] && TESTS="detail,list,summary,export,ramp"
DURATION="${DURATION:-60s}"
VUS="${VUS:-}"
COOLDOWN="${COOLDOWN:-20}"
RESTART="${RESTART:-1}"

port_of() {
  case "$1" in
    php-fpm) echo 8001 ;;
    octane) echo 8002 ;;
    rust) echo 8003 ;;
    laravel-rust) echo 8004 ;;
    *) echo "alvo inválido: $1" >&2; exit 1 ;;
  esac
}

wait_healthy() {
  for _ in $(seq 1 90); do
    curl -fs "localhost:$1/health" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "A API na porta $1 não respondeu. Veja: docker compose logs" >&2
  exit 1
}

warmup() {
  # Aquece OPcache/JIT, pool de conexões e o buffer pool do MySQL antes de medir.
  local port=$1
  seq 1 400 | xargs -P 8 -I{} sh -c \
    "curl -s -o /dev/null localhost:$port/api/orders/\$(( ({} * 3331) % 1000000 + 1 )); \
     curl -s -o /dev/null 'localhost:$port/api/orders?page={}'"
  for _ in 1 2 3; do curl -s -o /dev/null "localhost:$port/api/reports/summary"; done
  curl -s -o /dev/null "localhost:$port/api/export.csv?limit=20000"
}

mkdir -p results
chmod 777 results 2>/dev/null || true

IFS=',' read -ra TEST_LIST <<< "$TESTS"
IFS=',' read -ra TARGET_LIST <<< "$TARGETS"

for test in "${TEST_LIST[@]}"; do
  for target in "${TARGET_LIST[@]}"; do
    if [ "$test" = "eloquent" ] && { [ "$target" = "rust" ] || [ "$target" = "laravel-rust" ]; }; then
      echo "pulando eloquent/$target (Eloquent só existe no Laravel PHP)"
      continue
    fi

    port=$(port_of "$target")
    echo
    echo "==> $test @ $target"

    if [ "$RESTART" = "1" ]; then
      docker compose restart "api-$target" >/dev/null
    fi
    wait_healthy "$port"
    warmup "$port"

    docker compose run --rm k6 run --quiet --no-color \
      -o experimental-prometheus-rw \
      --tag "target=$target" --tag "test=$test" \
      -e "TEST=$test" -e "TARGET=$target" -e "BASE_URL=http://api-$target:8080" \
      -e "DURATION=$DURATION" -e "VUS=$VUS" \
      /scripts/bench.js

    sleep "$COOLDOWN"
  done
done

./scripts/report.sh
