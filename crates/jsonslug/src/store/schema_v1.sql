CREATE TABLE _meta(key TEXT PRIMARY KEY, val TEXT NOT NULL) STRICT, WITHOUT ROWID;
CREATE TABLE _root(slot INTEGER PRIMARY KEY CHECK(slot=0), doc BLOB NOT NULL CHECK(json_valid(doc,8) AND json_type(doc)='object')) STRICT;
CREATE TABLE _collections(name TEXT PRIMARY KEY CHECK(length(name)>0 AND name<>'_projection'), index_paths TEXT NOT NULL, fts_paths TEXT NOT NULL) STRICT, WITHOUT ROWID;
CREATE TABLE _items(id INTEGER PRIMARY KEY, collection TEXT NOT NULL REFERENCES _collections(name), item_key TEXT NOT NULL, doc BLOB NOT NULL CHECK(json_valid(doc,8)), rev BLOB NOT NULL CHECK(length(rev)=8), updated_at_ms INTEGER NOT NULL, UNIQUE(collection,item_key)) STRICT;
CREATE TABLE _idx(collection TEXT NOT NULL, field TEXT NOT NULL, kind INTEGER NOT NULL, v ANY NOT NULL, item_key TEXT NOT NULL, PRIMARY KEY(collection,field,kind,v,item_key), FOREIGN KEY(collection,item_key) REFERENCES _items(collection,item_key) ON DELETE CASCADE) STRICT, WITHOUT ROWID;
CREATE INDEX _idx_by_item ON _idx(collection,item_key,field);
CREATE VIRTUAL TABLE _fts USING fts5(body, tokenize='unicode61');
