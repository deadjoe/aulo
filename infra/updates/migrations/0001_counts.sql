-- Usage statistics: one counter per UTC day and name (infra/updates/src/stats.js).
CREATE TABLE IF NOT EXISTS counts (
  day TEXT NOT NULL,
  name TEXT NOT NULL,
  n INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (day, name)
) WITHOUT ROWID;
