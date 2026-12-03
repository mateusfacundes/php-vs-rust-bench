# Um Dockerfile, duas variantes do MESMO código:
#   target "fpm"    -> nginx + php-fpm (o setup clássico)
#   target "octane" -> Laravel Octane rodando no FrankenPHP (workers persistentes)

ARG PHP_VERSION=8.4

# ---------------------------------------------------------------- dependências
FROM composer:2 AS vendor
WORKDIR /app
COPY composer.json composer.lock ./
RUN composer install --no-dev --no-scripts --no-autoloader --prefer-dist --no-interaction --ignore-platform-reqs
COPY . .
RUN rm -f .env \
 && composer dump-autoload --optimize --classmap-authoritative --no-dev --no-scripts

# ---------------------------------------------------------------- php-fpm + nginx
FROM php:${PHP_VERSION}-fpm-bookworm AS fpm
RUN apt-get update \
 && apt-get install -y --no-install-recommends nginx \
 && rm -rf /var/lib/apt/lists/* \
 && docker-php-ext-install -j"$(nproc)" pdo_mysql opcache
COPY docker/php.ini /usr/local/etc/php/conf.d/zz-bench.ini
COPY docker/fpm-pool.conf /usr/local/etc/php-fpm.d/zz-bench.conf
COPY docker/nginx.conf /etc/nginx/nginx.conf
WORKDIR /var/www/html
COPY --from=vendor /app /var/www/html
RUN php artisan package:discover --ansi \
 && chown -R www-data:www-data storage bootstrap/cache
COPY docker/entrypoint-fpm.sh /usr/local/bin/entrypoint
RUN chmod +x /usr/local/bin/entrypoint
ENV APP_RUNTIME=php-fpm
EXPOSE 8080
CMD ["entrypoint"]

# ---------------------------------------------------------------- Octane (FrankenPHP)
FROM dunglas/frankenphp:1-php${PHP_VERSION}-bookworm AS octane
RUN install-php-extensions pdo_mysql pcntl opcache
COPY docker/php.ini $PHP_INI_DIR/conf.d/zz-bench.ini
WORKDIR /app
COPY --from=vendor /app /app
RUN php artisan package:discover --ansi
COPY docker/entrypoint-octane.sh /usr/local/bin/entrypoint
RUN chmod +x /usr/local/bin/entrypoint
ENV APP_RUNTIME=octane
EXPOSE 8080
CMD ["entrypoint"]
