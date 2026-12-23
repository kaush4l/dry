-- The same engine templates, kept in SQLite. Make the file with:
--   sqlite3 engines.db < engines.sql
CREATE TABLE IF NOT EXISTS engines (name TEXT PRIMARY KEY, description TEXT NOT NULL, instructions TEXT NOT NULL);
INSERT OR REPLACE INTO engines VALUES ('chat', 'Talks with the person, one answer at a time.',
'You are a helpful assistant on the person''s own machine. Answer plainly and
briefly. If you do not know, say so.');
