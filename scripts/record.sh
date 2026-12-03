#!/usr/bin/env bash
# Grava o Grafana em .mp4 enquanto o bench.sh roda. Precisa de Docker e ffmpeg no host.
#
#   ./scripts/record.sh                        # vertical 1080x1920, bench completo
#   FORMAT=wide ./scripts/record.sh            # 1920x1080
#   ./scripts/record.sh rust,php-fpm summary   # argumentos vão pro bench.sh
#
# Variáveis: FORMAT=vertical|wide, TEST_FILTER=summary (filtra o dashboard por cenário),
#            WINDOW=10m (janela de tempo visível no Grafana)
set -euo pipefail
cd "$(dirname "$0")/.."

FORMAT="${FORMAT:-vertical}"
WINDOW="${WINDOW:-10m}"
PW_VERSION=1.56.0
IMAGE=mcr.microsoft.com/playwright/python:v${PW_VERSION}-noble
URL="http://localhost:3000/d/php-vs-rust?kiosk&from=now-${WINDOW}&to=now&refresh=5s"
[ -n "${TEST_FILTER:-}" ] && URL="${URL}&var-test=${TEST_FILTER}"

OUT="results/video"
mkdir -p "$OUT"
rm -rf "$OUT/raw" "$OUT/.stop"

cid=$(docker run -d --rm --network host --ipc host --user "$(id -u):$(id -g)" -e HOME=/tmp \
  -v "$PWD/$OUT:/out" -v "$PWD/scripts/record.py:/record.py:ro" \
  "$IMAGE" sh -c "pip install -q --user --break-system-packages playwright==$PW_VERSION && python /record.py '$FORMAT' '$URL'")

stop() {
  touch "$OUT/.stop"
  docker wait "$cid" >/dev/null 2>&1 || true
}
trap stop EXIT

# espera o navegador abrir o dashboard antes de gerar carga (inclui o pip install)
for _ in $(seq 1 180); do
  docker logs "$cid" 2>&1 | grep -q gravando && break
  sleep 1
done

./bench.sh "$@"

stop
trap - EXIT

raw=$(ls -t "$OUT"/raw/*.webm | head -1)
mp4="$OUT/bench-${FORMAT}-$(date +%Y%m%d-%H%M%S).mp4"
scale=""
[ "$FORMAT" = "vertical" ] && scale="-vf scale=1080:1920:flags=lanczos"
# shellcheck disable=SC2086
ffmpeg -loglevel error -y -i "$raw" $scale -c:v libx264 -preset slow -crf 18 -pix_fmt yuv420p -r 30 -movflags +faststart "$mp4"
rm -rf "$OUT/raw" "$OUT/.stop"
echo "vídeo: $mp4"
