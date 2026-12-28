CREATE TABLE settings (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, prefs TEXT NOT NULL);
INSERT INTO settings VALUES(1,0,'{"currency":"GBP","dark":false,"list":false}');
CREATE TABLE spools (id TEXT PRIMARY KEY NOT NULL, details TEXT NOT NULL);
CREATE TABLE filament_transactions (
  spool TEXT NOT NULL REFERENCES spools(id) ON DELETE CASCADE,
  delta INTEGER NOT NULL,
  balance INTEGER NOT NULL CHECK(balance>=0),
  recorded INTEGER NOT NULL
);
CREATE INDEX spool_history ON filament_transactions(spool);
PRAGMA user_version=1;
