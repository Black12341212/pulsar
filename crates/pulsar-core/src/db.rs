use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

use crate::now_ms;
use crate::types::{ChatMessage, LibraryPage, LibraryStats, MessageMeta, Session};

pub struct Database {
    conn: Connection,
    fts: bool,
}

pub struct PageRecord {
    pub id: String,
    pub url: String,
    pub title: String,
    pub domain: String,
    pub text: String,
    pub snippet: String,
    pub chunks: Vec<String>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).with_context(|| format!("open db {}", path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON;
             PRAGMA busy_timeout=5000;",
        )?;
        let mut db = Self { conn, fts: false };
        db.migrate()?;
        Ok(db)
    }

    pub fn has_fts(&self) -> bool {
        self.fts
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                mode TEXT NOT NULL DEFAULT 'answer',
                pinned INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                meta TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_messages_session
                ON messages(session_id, created_at);
            CREATE TABLE IF NOT EXISTS pages (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                domain TEXT NOT NULL,
                text TEXT NOT NULL,
                snippet TEXT NOT NULL,
                fetched_at INTEGER NOT NULL,
                chunk_count INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS chunks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                page_id TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
                ord INTEGER NOT NULL,
                text TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_chunks_page ON chunks(page_id, ord);
            CREATE TABLE IF NOT EXISTS search_cache (
                key TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS meta (
                k TEXT PRIMARY KEY,
                v TEXT NOT NULL
            );",
        )?;

        let fts_sql = "CREATE VIRTUAL TABLE IF NOT EXISTS pages_fts
                USING fts5(page_id UNINDEXED, title, text, tokenize='unicode61');";
        let chunks_sql = "CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts
                USING fts5(page_id UNINDEXED, chunk_id UNINDEXED, text, tokenize='unicode61');";
        self.fts =
            self.conn.execute_batch(fts_sql).is_ok() && self.conn.execute_batch(chunks_sql).is_ok();
        Ok(())
    }

    // ── Sessions ──────────────────────────────────────────────────────────

    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.title, s.created_at, s.updated_at, s.mode, s.pinned,
                    (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id)
             FROM sessions s
             ORDER BY s.updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Session {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
                mode: row.get(4)?,
                pinned: row.get::<_, i64>(5)? != 0,
                message_count: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn get_session(&self, id: &str) -> Result<Option<Session>> {
        let session = self
            .conn
            .query_row(
                "SELECT s.id, s.title, s.created_at, s.updated_at, s.mode, s.pinned,
                        (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id)
                 FROM sessions s WHERE s.id = ?1",
                params![id],
                |row| {
                    Ok(Session {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        created_at: row.get(2)?,
                        updated_at: row.get(3)?,
                        mode: row.get(4)?,
                        pinned: row.get::<_, i64>(5)? != 0,
                        message_count: row.get(6)?,
                    })
                },
            )
            .optional()?;
        Ok(session)
    }

    pub fn create_session(&self, title: &str, mode: &str) -> Result<Session> {
        let now = now_ms();
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO sessions (id, title, created_at, updated_at, mode, pinned)
             VALUES (?1, ?2, ?3, ?3, ?4, 0)",
            params![id, title, now, mode],
        )?;
        Ok(Session {
            id,
            title: title.to_string(),
            created_at: now,
            updated_at: now,
            mode: mode.to_string(),
            pinned: false,
            message_count: 0,
        })
    }

    pub fn rename_session(&self, id: &str, title: &str) -> Result<Option<Session>> {
        self.conn.execute(
            "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, now_ms(), id],
        )?;
        self.get_session(id)
    }

    pub fn touch_session(&self, id: &str, title: Option<&str>, mode: &str) -> Result<()> {
        let now = now_ms();
        match title {
            Some(title) => self.conn.execute(
                "UPDATE sessions SET updated_at = ?1, mode = ?2, title = ?3 WHERE id = ?4",
                params![now, mode, title, id],
            )?,
            None => self.conn.execute(
                "UPDATE sessions SET updated_at = ?1, mode = ?2 WHERE id = ?3",
                params![now, mode, id],
            )?,
        };
        Ok(())
    }

    pub fn delete_session(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn search_sessions(&self, query: &str) -> Result<Vec<Session>> {
        let pattern = format!("%{}%", query.trim());
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.title, s.created_at, s.updated_at, s.mode, s.pinned,
                    (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id)
             FROM sessions s
             WHERE s.title LIKE ?1
             ORDER BY s.updated_at DESC
             LIMIT 50",
        )?;
        let rows = stmt.query_map(params![pattern], |row| {
            Ok(Session {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
                mode: row.get(4)?,
                pinned: row.get::<_, i64>(5)? != 0,
                message_count: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ── Messages ──────────────────────────────────────────────────────────

    pub fn list_messages(&self, session_id: &str) -> Result<Vec<ChatMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, role, content, created_at, meta
             FROM messages WHERE session_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![session_id], map_message)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn recent_messages(&self, session_id: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM (
                SELECT id, session_id, role, content, created_at, meta
                FROM messages WHERE session_id = ?1
                ORDER BY created_at DESC LIMIT ?2
             ) ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![session_id, limit as i64], map_message)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn add_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        meta: Option<&MessageMeta>,
    ) -> Result<ChatMessage> {
        let message = ChatMessage {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            role: role.to_string(),
            content: content.to_string(),
            created_at: now_ms(),
            meta: meta.cloned(),
        };
        let meta_json = meta.map(serde_json::to_string).transpose()?;
        self.conn.execute(
            "INSERT INTO messages (id, session_id, role, content, created_at, meta)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                message.id,
                message.session_id,
                message.role,
                message.content,
                message.created_at,
                meta_json
            ],
        )?;
        Ok(message)
    }

    pub fn update_message_meta(&self, id: &str, meta: &MessageMeta) -> Result<()> {
        self.conn.execute(
            "UPDATE messages SET meta = ?1 WHERE id = ?2",
            params![serde_json::to_string(meta)?, id],
        )?;
        Ok(())
    }

    pub fn export_session(&self, session_id: &str) -> Result<String> {
        let session = self.get_session(session_id)?;
        let messages = self.list_messages(session_id)?;
        let mut out = String::new();
        if let Some(session) = session {
            out.push_str(&format!("# {}\n\n", session.title));
        }
        for message in messages {
            match message.role.as_str() {
                "user" => out.push_str(&format!("**Вы:** {}\n\n", message.content)),
                "assistant" => out.push_str(&format!("**Pulsar:** {}\n\n", message.content)),
                _ => {}
            }
        }
        Ok(out)
    }

    pub fn clear_history(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM messages; DELETE FROM sessions;")?;
        Ok(())
    }

    // ── Library / index ───────────────────────────────────────────────────

    pub fn upsert_page(&self, page: &PageRecord) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if self.fts {
            tx.execute("DELETE FROM pages_fts WHERE page_id = ?1", params![page.id])?;
            tx.execute(
                "DELETE FROM chunks_fts WHERE page_id = ?1",
                params![page.id],
            )?;
            tx.execute(
                "INSERT INTO pages_fts (page_id, title, text) VALUES (?1, ?2, ?3)",
                params![page.id, page.title, page.text],
            )?;
        }
        tx.execute("DELETE FROM chunks WHERE page_id = ?1", params![page.id])?;
        tx.execute(
            "INSERT INTO pages (id, url, title, domain, text, snippet, fetched_at, chunk_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                url = excluded.url,
                title = excluded.title,
                domain = excluded.domain,
                text = excluded.text,
                snippet = excluded.snippet,
                fetched_at = excluded.fetched_at,
                chunk_count = excluded.chunk_count",
            params![
                page.id,
                page.url,
                page.title,
                page.domain,
                page.text,
                page.snippet,
                now_ms(),
                page.chunks.len() as i64
            ],
        )?;
        for (ord, chunk) in page.chunks.iter().enumerate() {
            tx.execute(
                "INSERT INTO chunks (page_id, ord, text) VALUES (?1, ?2, ?3)",
                params![page.id, ord as i64, chunk],
            )?;
            if self.fts {
                tx.execute(
                    "INSERT INTO chunks_fts (page_id, chunk_id, text) VALUES (?1, ?2, ?3)",
                    params![page.id, format!("{}:{ord}", page.id), chunk],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn library_search(&self, query: &str, limit: usize) -> Result<Vec<LibraryPage>> {
        let query = query.trim();
        if query.is_empty() {
            return self.recent_pages(limit);
        }
        if self.fts {
            if let Some(match_query) = fts_query(query) {
                let mut stmt = self.conn.prepare(
                    "SELECT p.id, p.url, p.title, p.domain,
                            snippet(pages_fts, 2, '', '', '…', 14),
                            p.fetched_at, p.chunk_count
                     FROM pages_fts
                     JOIN pages p ON p.id = pages_fts.page_id
                     WHERE pages_fts MATCH ?1
                     ORDER BY rank
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![match_query, limit as i64], |row| {
                    Ok(LibraryPage {
                        id: row.get(0)?,
                        url: row.get(1)?,
                        title: row.get(2)?,
                        domain: row.get(3)?,
                        snippet: row.get(4)?,
                        fetched_at: row.get(5)?,
                        chunk_count: row.get(6)?,
                    })
                })?;
                let rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
                if !rows.is_empty() {
                    return Ok(rows);
                }
            }
        }
        let pattern = format!("%{}%", query);
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, domain, snippet, fetched_at, chunk_count
             FROM pages
             WHERE title LIKE ?1 OR text LIKE ?1
             ORDER BY fetched_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pattern, limit as i64], |row| {
            Ok(LibraryPage {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                domain: row.get(3)?,
                snippet: row.get(4)?,
                fetched_at: row.get(5)?,
                chunk_count: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn recent_pages(&self, limit: usize) -> Result<Vec<LibraryPage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, domain, snippet, fetched_at, chunk_count
             FROM pages ORDER BY fetched_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(LibraryPage {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                domain: row.get(3)?,
                snippet: row.get(4)?,
                fetched_at: row.get(5)?,
                chunk_count: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn library_stats(&self) -> Result<LibraryStats> {
        let pages: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM pages", [], |row| row.get(0))?;
        let chunks: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM chunks", [], |row| row.get(0))?;
        let bytes: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(LENGTH(text)), 0) FROM pages",
            [],
            |row| row.get(0),
        )?;
        let searches: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM search_cache", [], |row| row.get(0))?;
        let cache_hits: i64 = self
            .conn
            .query_row(
                "SELECT CAST(v AS INTEGER) FROM meta WHERE k = 'cache_hits'",
                [],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        Ok(LibraryStats {
            pages,
            chunks,
            bytes,
            searches,
            cache_hits,
        })
    }

    pub fn clear_index(&self) -> Result<()> {
        if self.fts {
            self.conn
                .execute_batch("DELETE FROM pages_fts; DELETE FROM chunks_fts;")?;
        }
        self.conn
            .execute_batch("DELETE FROM chunks; DELETE FROM pages;")?;
        Ok(())
    }

    // ── Search cache ──────────────────────────────────────────────────────

    pub fn cache_get(&self, key: &str, max_age_ms: i64) -> Result<Option<String>> {
        let row: Option<(String, i64)> = self
            .conn
            .query_row(
                "SELECT payload, created_at FROM search_cache WHERE key = ?1",
                params![key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match row {
            Some((payload, created_at)) if now_ms() - created_at <= max_age_ms => {
                self.conn.execute(
                    "INSERT INTO meta (k, v) VALUES ('cache_hits', '1')
                     ON CONFLICT(k) DO UPDATE SET v = CAST(CAST(v AS INTEGER) + 1 AS TEXT)",
                    [],
                )?;
                Ok(Some(payload))
            }
            Some(_) => {
                self.conn
                    .execute("DELETE FROM search_cache WHERE key = ?1", params![key])?;
                Ok(None)
            }
            None => Ok(None),
        }
    }

    pub fn cache_put(&self, key: &str, payload: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO search_cache (key, payload, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET payload = excluded.payload, created_at = excluded.created_at",
            params![key, payload, now_ms()],
        )?;
        Ok(())
    }

    pub fn clear_cache(&self) -> Result<()> {
        self.conn.execute("DELETE FROM search_cache", [])?;
        Ok(())
    }
}

fn map_message(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatMessage> {
    let meta_json: Option<String> = row.get(5)?;
    let meta = meta_json.and_then(|raw| serde_json::from_str::<MessageMeta>(&raw).ok());
    Ok(ChatMessage {
        id: row.get(0)?,
        session_id: row.get(1)?,
        role: row.get(2)?,
        content: row.get(3)?,
        created_at: row.get(4)?,
        meta,
    })
}

fn fts_query(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| token.chars().count() >= 2)
        .take(16)
        .map(|token| format!("\"{}\"", token.replace('"', "")))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" OR "))
    }
}

pub fn chunk_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for paragraph in text.split('\n') {
        let paragraph = paragraph.trim();
        if paragraph.is_empty() {
            continue;
        }
        if !current.is_empty()
            && current.chars().count() + paragraph.chars().count() + 1 > max_chars
        {
            chunks.push(std::mem::take(&mut current));
        }
        if paragraph.chars().count() > max_chars {
            for piece in split_chars(paragraph, max_chars) {
                if !current.is_empty() {
                    chunks.push(std::mem::take(&mut current));
                }
                chunks.push(piece);
            }
            continue;
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(paragraph);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn split_chars(text: &str, max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if !current.is_empty() && current.chars().count() + word.chars().count() + 1 > max_chars {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
