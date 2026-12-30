-- Deliberately independent of the 15 rows shown in Recent prints.
CREATE TABLE IF NOT EXISTS settled(identity TEXT PRIMARY KEY, job TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sync_state(k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS outbox(id TEXT PRIMARY KEY, payload TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS products(code TEXT PRIMARY KEY, details TEXT NOT NULL);
PRAGMA user_version=3;
