-- The customers of the showcase's pages (#38): the same 10,000 the applications make in memory (`customers.rs` and
-- `Customers.java`), with the indexes the table's sorts and its search need.
CREATE EXTENSION IF NOT EXISTS pg_trgm;
DROP TABLE IF EXISTS customer;
CREATE TABLE customer (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NOT NULL,
    city TEXT NOT NULL,
    credit INTEGER NOT NULL
);
INSERT INTO customer (id, name, email, city, credit)
SELECT id,
       'Customer ' || lpad((id * 7919 % 10007)::text, 5, '0'),
       'customer' || id || '@example.com',
       (ARRAY['Panama', 'Colon', 'David', 'Santiago', 'Chitre', 'Las Tablas', 'Penonome', 'Aguadulce', 'Boquete',
              'Bocas'])[id * 7 % 10 + 1],
       id * 13 % 5000
FROM generate_series(1, 10000) AS id;
CREATE INDEX customer_name ON customer (name, id);
CREATE INDEX customer_city ON customer (city, id);
CREATE INDEX customer_name_trigrams ON customer USING gin (name gin_trgm_ops);
VACUUM ANALYZE customer;
