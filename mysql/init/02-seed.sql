-- Seed determinístico: 100k clientes, 1k produtos, 1M pedidos, ~2M itens.
-- Sem RAND(): os valores vêm de hashes do id, então qualquer pessoa que rodar
-- o projeto terá exatamente o mesmo banco (bom pra reprodutibilidade do vídeo).
USE bench;
SET SESSION unique_checks = 0;
SET SESSION foreign_key_checks = 0;

-- Sequência 1..1.000.000 a partir de dígitos
CREATE TABLE digits (d TINYINT UNSIGNED NOT NULL) ENGINE=InnoDB;
INSERT INTO digits VALUES (0),(1),(2),(3),(4),(5),(6),(7),(8),(9);

CREATE TABLE seq (n INT UNSIGNED NOT NULL PRIMARY KEY) ENGINE=InnoDB;
INSERT INTO seq (n)
SELECT a.d + b.d*10 + c.d*100 + d.d*1000 + e.d*10000 + f.d*100000 + 1
FROM digits a, digits b, digits c, digits d, digits e, digits f;

-- Clientes (100.000)
INSERT INTO customers (id, name, email, city, created_at)
SELECT
    n,
    CONCAT(
        ELT(1 + n % 20, 'Ana','Bruno','Carla','Diego','Elisa','Felipe','Gabriela','Hugo','Isabela','João',
                         'Karen','Lucas','Mariana','Nicolas','Olívia','Pedro','Rafaela','Samuel','Tatiane','Vinícius'),
        ' ',
        ELT(1 + (n DIV 20) % 20, 'Silva','Santos','Oliveira','Souza','Rodrigues','Ferreira','Alves','Pereira','Lima','Gomes',
                                  'Costa','Ribeiro','Martins','Carvalho','Araújo','Melo','Barbosa','Cardoso','Rocha','Nascimento')
    ),
    CONCAT('cliente', n, '@exemplo.com.br'),
    ELT(1 + (n * 7) % 15, 'Teresina','Parnaíba','Picos','São Luís','Fortaleza','Recife','Salvador','Natal',
                          'Belém','Brasília','São Paulo','Rio de Janeiro','Belo Horizonte','Curitiba','Porto Alegre'),
    TIMESTAMP('2019-01-01 00:00:00') + INTERVAL ((n * 2654435761) % 63072000) SECOND
FROM seq
WHERE n <= 100000;

-- Produtos (1.000)
INSERT INTO products (id, name, price_cents)
SELECT
    n,
    CONCAT(
        ELT(1 + n % 10, 'Camiseta','Tênis','Notebook','Fone','Mochila','Cafeteira','Livro','Relógio','Monitor','Teclado'),
        ' ',
        ELT(1 + (n DIV 10) % 10, 'Básico','Pro','Max','Lite','Plus','Ultra','Slim','Eco','Prime','Sport'),
        ' #', n
    ),
    990 + (n * 7907) % 49010
FROM seq
WHERE n <= 1000;

-- Pedidos (1.000.000), espalhados entre 2021-01-01 e 2025-12-31.
-- customer_id tem distribuição enviesada (alguns clientes compram muito mais),
-- o que deixa o "top clientes" do relatório mais interessante.
INSERT INTO orders (id, customer_id, status, total_cents, created_at)
SELECT
    n,
    1 + FLOOR(POW(((n * 40503) % 1000003) / 1000003, 2) * 100000),
    CASE
        WHEN (n * 2654435761) % 100 < 60 THEN 'delivered'
        WHEN (n * 2654435761) % 100 < 75 THEN 'shipped'
        WHEN (n * 2654435761) % 100 < 88 THEN 'paid'
        WHEN (n * 2654435761) % 100 < 95 THEN 'pending'
        ELSE 'canceled'
    END,
    0,
    TIMESTAMP('2021-01-01 00:00:00') + INTERVAL ((n * 2246822519) % 157766400) SECOND
FROM seq;

-- Itens: 1 a 3 por pedido (~2M linhas)
INSERT INTO order_items (order_id, product_id, quantity, unit_price_cents)
SELECT o.id, p.id, 1 + (o.id * 13 + k.k * 7) % 5, p.price_cents
FROM orders o
JOIN (SELECT 1 AS k UNION ALL SELECT 2 UNION ALL SELECT 3) k ON k.k <= 1 + o.id % 3
JOIN products p ON p.id = 1 + (o.id * 31 + k.k * 977) % 1000
ORDER BY o.id, k.k;

CREATE INDEX idx_items_order ON order_items (order_id);

UPDATE orders o
JOIN (
    SELECT order_id, SUM(quantity * unit_price_cents) AS s
    FROM order_items
    GROUP BY order_id
) t ON t.order_id = o.id
SET o.total_cents = t.s;

CREATE INDEX idx_orders_created ON orders (created_at);
CREATE INDEX idx_orders_customer ON orders (customer_id);

DROP TABLE seq, digits;
ANALYZE TABLE customers, products, orders, order_items;
