CREATE TABLE projects (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;
CREATE TABLE threads (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;
CREATE TABLE turns (
    position INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL,
    data TEXT NOT NULL
) STRICT;
CREATE INDEX turns_by_thread ON turns (thread, position);
CREATE TABLE items (
    position INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL,
    data TEXT NOT NULL
) STRICT;
CREATE INDEX items_by_thread ON items (thread, position);
CREATE TABLE requests (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;
-- A limited window, for clients that reconnect. Numbers are never reused.
CREATE TABLE events (seq INTEGER PRIMARY KEY AUTOINCREMENT, data TEXT NOT NULL) STRICT;
CREATE TABLE receipts (command TEXT PRIMARY KEY, body TEXT NOT NULL, seq INTEGER NOT NULL, at INTEGER NOT NULL) STRICT;
CREATE TABLE outbox (id INTEGER PRIMARY KEY AUTOINCREMENT, effect TEXT NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL) STRICT;
CREATE INDEX outbox_by_state ON outbox (state);
