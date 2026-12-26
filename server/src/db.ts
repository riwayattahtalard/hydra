// Two databases: main.db holds what people made (accounts, libraries, chats)
// and is the one to back up; catalogue.db is a copy of public data and can be
// deleted, it downloads again.

import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync, type StatementSync } from "node:sqlite";
import { config } from "./config.ts";

export type Row = Record<string, any>;

export class Db {
  readonly raw: DatabaseSync;
  #statements = new Map<string, StatementSync>();
  #depth = 0;

  constructor(path: string, schema: string) {
    this.raw = new DatabaseSync(path);
    this.raw.exec("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;");
    // In KB, so 32 MB: SQLite's own 2 MB makes a big import crawl
    this.raw.exec("PRAGMA cache_size = -32000; PRAGMA temp_store = MEMORY;");
    this.raw.exec(schema);
  }

  #prepare(sql: string): StatementSync {
    let statement = this.#statements.get(sql);
    if (!statement) {
      statement = this.raw.prepare(sql);
      // Built queries (searches) differ each time: don't keep them all.
      if (this.#statements.size > 500) this.#statements.clear();
      this.#statements.set(sql, statement);
    }
    return statement;
  }

  all<T = Row>(sql: string, ...args: any[]): T[] {
    return this.#prepare(sql).all(...args) as T[];
  }
  get<T = Row>(sql: string, ...args: any[]): T | undefined {
    return this.#prepare(sql).get(...args) as T | undefined;
  }
  run(sql: string, ...args: any[]) {
    return this.#prepare(sql).run(...args);
  }

  /** Runs `work` (synchronous) in a transaction. */
  tx<T>(work: () => T): T {
    if (this.#depth > 0) return work();
    this.raw.exec("BEGIN IMMEDIATE");
    this.#depth++;
    try {
      const result = work();
      this.raw.exec("COMMIT");
      return result;
    } catch (error) {
      this.raw.exec("ROLLBACK");
      throw error;
    } finally {
      this.#depth--;
    }
  }
}

mkdirSync(config.dataDir, { recursive: true, mode: 0o700 });

export const db = new Db(
  join(config.dataDir, "main.db"),
  `
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
INSERT OR IGNORE INTO meta VALUES ('server-id', ${config.serverId ? `'${config.serverId}'` : "lower(hex(randomblob(6)))"});
CREATE TABLE IF NOT EXISTS users (
  id TEXT PRIMARY KEY,
  username TEXT NOT NULL UNIQUE COLLATE NOCASE,
  email TEXT UNIQUE COLLATE NOCASE,
  password TEXT NOT NULL,
  display_name TEXT NOT NULL,
  bio TEXT NOT NULL DEFAULT '',
  profile_image TEXT,
  background_image TEXT,
  profile_visibility TEXT NOT NULL DEFAULT 'PUBLIC',
  souvenirs_visibility TEXT NOT NULL DEFAULT 'PUBLIC',
  settings TEXT NOT NULL DEFAULT '{}',
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  used_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS library (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  title TEXT,
  play_time INTEGER NOT NULL DEFAULT 0,
  manual_play_time INTEGER NOT NULL DEFAULT 0,
  last_played TEXT,
  favorite INTEGER NOT NULL DEFAULT 0,
  pinned_at TEXT,
  hidden INTEGER NOT NULL DEFAULT 0,
  concealed INTEGER NOT NULL DEFAULT 0,
  artwork TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  UNIQUE (user_id, shop, object_id)
);
CREATE TABLE IF NOT EXISTS play_days (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  seconds INTEGER NOT NULL,
  PRIMARY KEY (user_id, day, shop, object_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS collections (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL COLLATE NOCASE,
  created_at INTEGER NOT NULL,
  UNIQUE (user_id, name)
);
CREATE TABLE IF NOT EXISTS collection_games (
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  library_id TEXT NOT NULL REFERENCES library(id) ON DELETE CASCADE,
  position INTEGER,
  PRIMARY KEY (collection_id, library_id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS collection_games_library ON collection_games(library_id);
CREATE TABLE IF NOT EXISTS unlocks (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  name TEXT NOT NULL COLLATE NOCASE,
  unlock_time INTEGER NOT NULL,
  hardcore_time INTEGER,
  PRIMARY KEY (user_id, shop, object_id, name)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS snapshots (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  game_key TEXT NOT NULL,
  version INTEGER NOT NULL,
  aggregate_hash TEXT NOT NULL,
  manifest TEXT NOT NULL,
  file_count INTEGER NOT NULL,
  total_size INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (user_id, game_key)
);
CREATE TABLE IF NOT EXISTS snapshot_history (
  snapshot_id TEXT NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  manifest TEXT NOT NULL,
  aggregate_hash TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (snapshot_id, version)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS pending_snapshots (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  game_key TEXT NOT NULL,
  base_version INTEGER NOT NULL,
  aggregate_hash TEXT NOT NULL,
  manifest TEXT NOT NULL,
  committed TEXT,
  expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS emulation_saves (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  platform TEXT NOT NULL,
  emulator TEXT NOT NULL,
  save_kind TEXT NOT NULL,
  save_identity TEXT NOT NULL,
  shop TEXT,
  object_id TEXT,
  size INTEGER NOT NULL DEFAULT 0,
  file TEXT,
  details TEXT NOT NULL DEFAULT '{}',
  uploaded_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (user_id, platform, emulator, save_kind, save_identity)
);
CREATE TABLE IF NOT EXISTS friendships (
  a TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  b TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  status TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (a, b)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS friendships_b ON friendships(b);
CREATE TABLE IF NOT EXISTS blocks (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  blocked_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  PRIMARY KEY (user_id, blocked_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS messages (
  chat TEXT NOT NULL,
  seq INTEGER NOT NULL,
  sender_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  body TEXT NOT NULL,
  nonce TEXT NOT NULL,
  reply_to INTEGER,
  created_at TEXT NOT NULL,
  PRIMARY KEY (chat, seq),
  UNIQUE (chat, sender_id, nonce)
);
CREATE TABLE IF NOT EXISTS reactions (
  chat TEXT NOT NULL,
  seq INTEGER NOT NULL,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  emoji TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (chat, seq, user_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS chat_reads (
  chat TEXT NOT NULL,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  PRIMARY KEY (chat, user_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS notifications (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  type TEXT NOT NULL,
  variables TEXT NOT NULL,
  picture TEXT,
  url TEXT,
  is_read INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS notifications_user ON notifications(user_id, created_at);
CREATE TABLE IF NOT EXISTS reviews (
  id TEXT PRIMARY KEY,
  parent_id TEXT REFERENCES reviews(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  slug TEXT NOT NULL DEFAULT '',
  html TEXT NOT NULL,
  score INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS reviews_game ON reviews(shop, object_id, slug);
CREATE INDEX IF NOT EXISTS reviews_parent ON reviews(parent_id);
CREATE UNIQUE INDEX IF NOT EXISTS reviews_once ON reviews(user_id, shop, object_id, slug) WHERE parent_id IS NULL;
CREATE TABLE IF NOT EXISTS review_votes (
  review_id TEXT NOT NULL REFERENCES reviews(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  vote INTEGER NOT NULL,
  PRIMARY KEY (review_id, user_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS user_sources (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  url TEXT NOT NULL,
  PRIMARY KEY (user_id, url)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS screenshots (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  client_id TEXT NOT NULL,
  shop TEXT NOT NULL,
  object_id TEXT,
  title TEXT,
  image TEXT NOT NULL,
  thumbnail TEXT NOT NULL,
  width INTEGER NOT NULL,
  height INTEGER NOT NULL,
  description TEXT,
  spoiler INTEGER NOT NULL DEFAULT 0,
  visibility TEXT NOT NULL,
  comments_enabled INTEGER NOT NULL DEFAULT 1,
  captured_at INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  done INTEGER NOT NULL DEFAULT 0,
  UNIQUE (user_id, client_id)
);
CREATE INDEX IF NOT EXISTS screenshots_game ON screenshots(shop, object_id);
CREATE TABLE IF NOT EXISTS screenshot_likes (
  screenshot_id TEXT NOT NULL REFERENCES screenshots(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (screenshot_id, user_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS screenshot_comments (
  id TEXT PRIMARY KEY,
  screenshot_id TEXT NOT NULL REFERENCES screenshots(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  html TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  edited_at INTEGER
);
CREATE INDEX IF NOT EXISTS screenshot_comments_of ON screenshot_comments(screenshot_id, created_at);
CREATE TABLE IF NOT EXISTS screenshot_comment_votes (
  comment_id TEXT NOT NULL REFERENCES screenshot_comments(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  vote INTEGER NOT NULL,
  PRIMARY KEY (comment_id, user_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS souvenirs (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  client_id TEXT NOT NULL,
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  image TEXT NOT NULL,
  type TEXT NOT NULL,
  names TEXT NOT NULL,
  visibility TEXT NOT NULL DEFAULT 'PUBLIC',
  captured_at INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE (user_id, client_id)
);
CREATE TABLE IF NOT EXISTS souvenir_likes (
  souvenir_id TEXT NOT NULL REFERENCES souvenirs(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (souvenir_id, user_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS chat_files (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  chat TEXT NOT NULL,
  seq INTEGER,
  position INTEGER NOT NULL DEFAULT 0,
  file TEXT NOT NULL,
  type TEXT NOT NULL,
  size INTEGER NOT NULL,
  width INTEGER,
  height INTEGER,
  spoiler INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS chat_files_of ON chat_files(chat, seq);
CREATE TABLE IF NOT EXISTS user_badges (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  unlocked_at INTEGER NOT NULL,
  PRIMARY KEY (user_id, name)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS links (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  provider TEXT NOT NULL,
  id TEXT NOT NULL,
  account_id TEXT NOT NULL,
  name TEXT NOT NULL,
  picture TEXT,
  secret TEXT,
  active INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL DEFAULT 'active',
  created_at TEXT NOT NULL,
  synced_at TEXT,
  PRIMARY KEY (user_id, provider)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS imports (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  provider TEXT NOT NULL,
  object_id TEXT NOT NULL,
  play_time INTEGER NOT NULL,
  last_played TEXT,
  details TEXT NOT NULL DEFAULT '{}',
  PRIMARY KEY (user_id, provider, object_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_runs (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  provider TEXT NOT NULL,
  trigger_name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'PENDING',
  parts INTEGER NOT NULL DEFAULT 0,
  games_count INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  completed_at TEXT
);
CREATE INDEX IF NOT EXISTS sync_runs_user ON sync_runs(user_id, provider);
CREATE TABLE IF NOT EXISTS sync_parts (
  run_id TEXT NOT NULL REFERENCES sync_runs(id) ON DELETE CASCADE,
  part INTEGER NOT NULL,
  games TEXT NOT NULL,
  PRIMARY KEY (run_id, part)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS admins (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS support_threads (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id TEXT NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
  status TEXT NOT NULL DEFAULT 'open',
  about TEXT NOT NULL DEFAULT '{}',
  user_seen_at INTEGER NOT NULL DEFAULT 0,
  team_seen_id INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS support_messages (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  thread_id INTEGER NOT NULL REFERENCES support_threads(id) ON DELETE CASCADE,
  type INTEGER NOT NULL,
  author_id TEXT,
  content TEXT NOT NULL,
  content_type TEXT NOT NULL DEFAULT 'text',
  attributes TEXT NOT NULL DEFAULT '{}',
  files TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS support_messages_thread ON support_messages(thread_id, id);
CREATE TABLE IF NOT EXISTS feedback (
  id TEXT PRIMARY KEY,
  user_id TEXT,
  kind TEXT NOT NULL,
  body TEXT NOT NULL,
  created_at TEXT NOT NULL,
  files TEXT NOT NULL DEFAULT '[]',
  done INTEGER NOT NULL DEFAULT 0
);
`,
);
/** Adds a column a database made by an earlier version doesn't have. */
function addColumn(table: string, column: string, definition: string) {
  const known = db.all(`SELECT name FROM pragma_table_info('${table}')`).some((row) => row.name === column);
  if (!known) db.raw.exec(`ALTER TABLE ${table} ADD COLUMN ${column} ${definition}`);
}
addColumn("feedback", "files", "TEXT NOT NULL DEFAULT '[]'");
addColumn("feedback", "done", "INTEGER NOT NULL DEFAULT 0");
addColumn("play_days", "sessions", "INTEGER NOT NULL DEFAULT 0");
// The part of `seconds` that Steam or Epic counts in its own total
addColumn("play_days", "account_seconds", "INTEGER NOT NULL DEFAULT 0");
addColumn("review_votes", "created_at", "INTEGER NOT NULL DEFAULT 0");
// What came from a linked account, apart from what was played with Marelle
addColumn("library", "source", "TEXT NOT NULL DEFAULT 'hydra'");
addColumn("library", "import_time", "INTEGER NOT NULL DEFAULT 0");
addColumn("library", "import_last", "TEXT");
addColumn("unlocks", "origin", "TEXT NOT NULL DEFAULT ''");
// To play, playing, finished, given up; NULL as long as nobody said, 'none' once taken back
addColumn("library", "play_status", "TEXT");
addColumn("library", "play_status_at", "TEXT");

export const catalogue = new Db(
  join(config.dataDir, "catalogue.db"),
  `
CREATE TABLE IF NOT EXISTS games (
  id INTEGER PRIMARY KEY,
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  title TEXT NOT NULL,
  norm TEXT NOT NULL,
  platform TEXT,
  released INTEGER,
  year INTEGER,
  popularity REAL NOT NULL DEFAULT 0,
  rating REAL,
  achievements INTEGER NOT NULL DEFAULT 0,
  deck INTEGER NOT NULL DEFAULT 0,
  adult INTEGER NOT NULL DEFAULT 0,
  description TEXT,
  developers TEXT NOT NULL DEFAULT '[]',
  publishers TEXT NOT NULL DEFAULT '[]',
  genres TEXT NOT NULL DEFAULT '[]',
  assets TEXT NOT NULL DEFAULT '{}',
  screenshots TEXT NOT NULL DEFAULT '[]',
  seen INTEGER NOT NULL DEFAULT 0,
  UNIQUE (shop, object_id)
);
CREATE INDEX IF NOT EXISTS games_norm ON games(norm);
CREATE INDEX IF NOT EXISTS games_popular ON games(shop, adult, popularity DESC, id, year, deck, platform, achievements);
CREATE INDEX IF NOT EXISTS games_recent ON games(shop, adult, released, popularity DESC, year, deck, platform);
CREATE INDEX IF NOT EXISTS games_rated ON games(shop, adult, rating, popularity DESC, year, deck, platform);
CREATE INDEX IF NOT EXISTS games_named ON games(shop, adult, norm, popularity DESC, year, deck, platform);
CREATE VIRTUAL TABLE IF NOT EXISTS games_fts USING fts5(title, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2', prefix='2 3');
CREATE TABLE IF NOT EXISTS labels (
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
  PRIMARY KEY (kind, name, game_id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS labels_game ON labels(game_id, kind);
CREATE TABLE IF NOT EXISTS roms (
  kind TEXT NOT NULL,
  value TEXT NOT NULL,
  platform TEXT NOT NULL,
  shown TEXT NOT NULL,
  game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
  PRIMARY KEY (kind, value, platform, game_id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS roms_game ON roms(game_id, kind);
CREATE TABLE IF NOT EXISTS sources (
  id TEXT PRIMARY KEY,
  url TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  status TEXT NOT NULL,
  download_count INTEGER NOT NULL DEFAULT 0,
  content_hash TEXT,
  created_at TEXT NOT NULL,
  checked_at INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS repacks (
  id TEXT PRIMARY KEY,
  source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  uris TEXT NOT NULL,
  uri_groups TEXT,
  file_size TEXT,
  upload_date TEXT,
  created_at TEXT NOT NULL,
  game_id INTEGER REFERENCES games(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS repacks_game ON repacks(game_id, source_id);
CREATE INDEX IF NOT EXISTS repacks_source ON repacks(source_id);
CREATE TABLE IF NOT EXISTS executables (
  app_id TEXT NOT NULL,
  os TEXT NOT NULL,
  name TEXT NOT NULL,
  PRIMARY KEY (app_id, os, name)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS executables_name ON executables(os, name);
CREATE TABLE IF NOT EXISTS save_rules (app_id TEXT PRIMARY KEY, rules TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS covers (object_id TEXT PRIMARY KEY, repo TEXT NOT NULL, cover TEXT, shot TEXT, logo TEXT) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS downloads (
  shop TEXT NOT NULL,
  object_id TEXT NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (shop, object_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS cache (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  at INTEGER NOT NULL
) WITHOUT ROWID;
`,
);
