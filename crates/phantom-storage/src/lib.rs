use std::path::Path;

use chrono::Utc;
use phantom_core::{ExecutionLogEntry, PhantomMacro, WindowProfile};
use rusqlite::{params, Connection};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite 错误: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON 序列化错误: {0}")]
    Serde(#[from] serde_json::Error),
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        let storage = Self { conn };
        storage.init_schema()?;
        storage.seed_defaults()?;
        Ok(storage)
    }

    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        let storage = Self { conn };
        storage.init_schema()?;
        storage.seed_defaults()?;
        Ok(storage)
    }

    fn init_schema(&self) -> Result<(), StorageError> {
        self.conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS macros (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 ir_json TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS window_profiles (
                 id TEXT PRIMARY KEY,
                 alias TEXT NOT NULL,
                 profile_json TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS execution_logs (
                 id TEXT PRIMARY KEY,
                 task_id TEXT NOT NULL,
                 macro_name TEXT NOT NULL,
                 log_json TEXT NOT NULL,
                 started_at TEXT NOT NULL
             );",
        )?;
        Ok(())
    }

    fn seed_defaults(&self) -> Result<(), StorageError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM macros", [], |r| r.get(0))?;
        if count == 0 {
            self.upsert_macro(&PhantomMacro::sample_game_combo())?;
            self.upsert_macro(&PhantomMacro::sample_background_ping())?;
        }
        Ok(())
    }

    pub fn list_macros(&self) -> Result<Vec<PhantomMacro>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT ir_json FROM macros ORDER BY updated_at DESC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let raw = row?;
            out.push(serde_json::from_str(&raw)?);
        }
        Ok(out)
    }

    pub fn get_macro(&self, id: &str) -> Result<Option<PhantomMacro>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT ir_json FROM macros WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            let raw: String = row.get(0)?;
            Ok(Some(serde_json::from_str(&raw)?))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_macro(&self, m: &PhantomMacro) -> Result<(), StorageError> {
        let json = serde_json::to_string(m)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO macros (id, name, ir_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, ir_json = excluded.ir_json, updated_at = excluded.updated_at",
            params![m.id, m.name, json, now],
        )?;
        Ok(())
    }

    pub fn delete_macro(&self, id: &str) -> Result<bool, StorageError> {
        let changed = self
            .conn
            .execute("DELETE FROM macros WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn list_window_profiles(&self) -> Result<Vec<WindowProfile>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT profile_json FROM window_profiles ORDER BY updated_at DESC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let raw = row?;
            out.push(serde_json::from_str(&raw)?);
        }
        Ok(out)
    }

    pub fn upsert_window_profile(&self, p: &WindowProfile) -> Result<(), StorageError> {
        let json = serde_json::to_string(p)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO window_profiles (id, alias, profile_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET alias = excluded.alias, profile_json = excluded.profile_json, updated_at = excluded.updated_at",
            params![p.id, p.alias, json, now],
        )?;
        Ok(())
    }

    pub fn delete_window_profile(&self, id: &str) -> Result<bool, StorageError> {
        let changed = self
            .conn
            .execute("DELETE FROM window_profiles WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn append_log(&self, entry: &ExecutionLogEntry) -> Result<(), StorageError> {
        let json = serde_json::to_string(entry)?;
        self.conn.execute(
            "INSERT INTO execution_logs (id, task_id, macro_name, log_json, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![entry.id, entry.task_id, entry.macro_name, json, entry.started_at],
        )?;
        Ok(())
    }

    pub fn list_recent_logs(&self, limit: usize) -> Result<Vec<ExecutionLogEntry>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT log_json FROM execution_logs ORDER BY started_at DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let raw = row?;
            out.push(serde_json::from_str(&raw)?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phantom_core::{CoordSpace, EngineMode};

    #[test]
    fn storage_seeds_and_crud_works() {
        let db = Storage::open_in_memory().unwrap();
        let macros = db.list_macros().unwrap();
        assert_eq!(macros.len(), 2);

        let mut m = macros[0].clone();
        m.name = "已修改的连招".to_string();
        db.upsert_macro(&m).unwrap();
        let fetched = db.get_macro(&m.id).unwrap().unwrap();
        assert_eq!(fetched.name, "已修改的连招");

        let wp = WindowProfile {
            id: "wp-1".into(),
            alias: "测试游戏".into(),
            exe_name: "game.exe".into(),
            class_name: "UnityWndClass".into(),
            title_pattern: "TestGame".into(),
            coord_space: CoordSpace::WindowClient,
            spoof_activate: true,
            preferred_engine: EngineMode::Win32Background,
            last_hwnd: Some(12345),
        };
        db.upsert_window_profile(&wp).unwrap();
        assert_eq!(db.list_window_profiles().unwrap().len(), 1);
        assert!(db.delete_window_profile("wp-1").unwrap());
    }
}
