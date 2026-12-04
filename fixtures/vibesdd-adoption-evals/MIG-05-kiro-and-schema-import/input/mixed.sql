ALTER TABLE foo DROP COLUMN bar;
CREATE TABLE broken (bad TEXT;
-- CREATE TABLE pretend(id INT);
CREATE TABLE notes ("a,b" TEXT UNIQUE, parent INT NULL, FOREIGN KEY (parent) REFERENCES orders(id), CHECK (("a,b" <> 'it''s -- /*,;)')));
