#!/bin/sh
set -e
cd /app
export OCTANE_WORKERS="${OCTANE_WORKERS:-16}"

php artisan config:cache
php artisan route:cache

echo "octane (frankenphp): ${OCTANE_WORKERS} workers"
exec php artisan octane:frankenphp \
    --host=0.0.0.0 \
    --port=8080 \
    --admin-port=2019 \
    --workers="${OCTANE_WORKERS}" \
    --max-requests=10000 \
    --log-level=ERROR
