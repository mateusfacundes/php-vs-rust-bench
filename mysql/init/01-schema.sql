-- Schema do benchmark. Executado automaticamente na primeira subida do container MySQL.
CREATE DATABASE IF NOT EXISTS bench CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;
USE bench;

CREATE TABLE customers (
    id         INT UNSIGNED NOT NULL PRIMARY KEY,
    name       VARCHAR(100) NOT NULL,
    email      VARCHAR(150) NOT NULL,
    city       VARCHAR(60)  NOT NULL,
    created_at DATETIME     NOT NULL
) ENGINE=InnoDB;

CREATE TABLE products (
    id          INT UNSIGNED NOT NULL PRIMARY KEY,
    name        VARCHAR(120) NOT NULL,
    price_cents INT UNSIGNED NOT NULL
) ENGINE=InnoDB;

CREATE TABLE orders (
    id          INT UNSIGNED NOT NULL PRIMARY KEY,
    customer_id INT UNSIGNED NOT NULL,
    status      ENUM('pending','paid','shipped','delivered','canceled') NOT NULL,
    total_cents INT UNSIGNED NOT NULL DEFAULT 0,
    created_at  DATETIME     NOT NULL
) ENGINE=InnoDB;

CREATE TABLE order_items (
    id               INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    order_id         INT UNSIGNED NOT NULL,
    product_id       INT UNSIGNED NOT NULL,
    quantity         TINYINT UNSIGNED NOT NULL,
    unit_price_cents INT UNSIGNED NOT NULL
) ENGINE=InnoDB;
