#!/bin/sh
set -e
cd /var/www/html
export FPM_WORKERS="${FPM_WORKERS:-16}"

# Cache de config/rotas com as variáveis do docker-compose (boas práticas de produção).
php artisan config:cache
php artisan route:cache
chown -R www-data:www-data storage bootstrap/cache

echo "php-fpm: ${FPM_WORKERS} workers"
php-fpm -D
exec nginx -g 'daemon off;'
