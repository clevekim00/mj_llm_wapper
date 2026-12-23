use super::*;
use rusqlite::{Connection, params};
use std::path::Path;

const DB_ERR: &str = "SQLite provider storage failed";
const KEY_ERR: &str = "macOS Keychain access failed. Check permissions or use an environment key.";
trait Vault: Send {
    fn put(&self, id: &str, key: &str) -> Result<(), &'static str>;
    fn get(&self, id: &str) -> Result<String, &'static str>;
    fn remove(&self, id: &str) -> Result<(), &'static str>;
}
struct Keychain;
#[cfg(target_os = "macos")]
const SERVICE: &str = "com.mj.local-llm-hub.providers";
#[cfg(target_os = "macos")]
impl Vault for Keychain {
    fn put(&self, id: &str, key: &str) -> Result<(), &'static str> {
        security_framework::passwords::set_generic_password(SERVICE, id, key.as_bytes())
            .map_err(|_| KEY_ERR)
    }
    fn get(&self, id: &str) -> Result<String, &'static str> {
        let bytes = security_framework::passwords::get_generic_password(SERVICE, id)
            .map_err(|_| KEY_ERR)?;
        String::from_utf8(bytes).map_err(|_| KEY_ERR)
    }
    fn remove(&self, id: &str) -> Result<(), &'static str> {
        match security_framework::passwords::delete_generic_password(SERVICE, id) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()),
            Err(_) => Err(KEY_ERR),
        }
    }
}
#[cfg(not(target_os = "macos"))]
impl Vault for Keychain {
    fn put(&self, _: &str, _: &str) -> Result<(), &'static str> {
        Err(KEY_ERR)
    }
    fn get(&self, _: &str) -> Result<String, &'static str> {
        Err(KEY_ERR)
    }
    fn remove(&self, _: &str) -> Result<(), &'static str> {
        Err(KEY_ERR)
    }
}
pub(super) struct Storage {
    _lock: std::fs::File,
    db: Connection,
    vault: Box<dyn Vault>,
}
impl Storage {
    fn cleanup(&self) {
        let result = (|| -> rusqlite::Result<()> {
            let mut stmt = self.db.prepare("SELECT id FROM pending_delete")?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for id in ids {
                if self.vault.remove(&id).is_ok() {
                    self.db
                        .execute("DELETE FROM pending_delete WHERE id=?", [id])?;
                } else {
                    tracing::warn!("Keychain deletion pending; retrying at next startup");
                }
            }
            Ok(())
        })();
        if result.is_err() {
            tracing::warn!("Keychain cleanup deferred");
        }
    }
    pub(super) fn save(
        &mut self,
        id: &str,
        old: &[Route],
        new: &[Route],
    ) -> Result<(), &'static str> {
        let added = new
            .last()
            .filter(|r| r.managed_key && new.len() > old.len());
        let json = serde_json::to_string(new).map_err(|_| DB_ERR)?;
        let tx = self.db.transaction().map_err(|_| DB_ERR)?;
        if new.is_empty() {
            tx.execute("DELETE FROM routes WHERE alias=?", [id])
                .map_err(|_| DB_ERR)?;
            for r in old {
                tx.execute("DELETE FROM usage WHERE id=?", [&r.version])
                    .map_err(|_| DB_ERR)?;
                if r.managed_key {
                    tx.execute(
                        "INSERT OR IGNORE INTO pending_delete VALUES (?)",
                        [&r.version],
                    )
                    .map_err(|_| DB_ERR)?;
                }
            }
        } else {
            tx.execute(
                "INSERT OR REPLACE INTO routes VALUES (?,?)",
                params![id, json],
            )
            .map_err(|_| DB_ERR)?;
        }
        if let Some(r) = added {
            self.vault
                .put(&r.version, &r.cloud.as_ref().ok_or(KEY_ERR)?.key)?;
        }
        if tx.commit().is_err() {
            if let Some(r) = added {
                let _ = self.vault.remove(&r.version);
            }
            return Err(DB_ERR);
        }
        if new.is_empty() {
            self.cleanup();
        }
        Ok(())
    }
    pub(super) fn record(&self, id: &str, u: &Usage) -> rusqlite::Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO usage VALUES (?,?)",
            params![id, json!(u).to_string()],
        )?;
        Ok(())
    }
}
impl Registry {
    pub fn persistent(self, path: &Path, local: &str) -> Result<Self, Box<dyn std::error::Error>> {
        self.restore(path, local, Box::new(Keychain))
    }
    fn restore(
        mut self,
        path: &Path,
        local: &str,
        vault: Box<dyn Vault>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock().map_err(
            |_| "Provider database is locked. Use a separate MJ_HUB_DATA_DIR for each server.",
        )?;
        let db = Connection::open(path)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS routes(alias TEXT PRIMARY KEY, history TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS usage(id TEXT PRIMARY KEY, totals TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS pending_delete(id TEXT PRIMARY KEY);
 CREATE TABLE IF NOT EXISTS environment(binding TEXT PRIMARY KEY,id TEXT NOT NULL);",
        )?;
        for (alias, r) in &mut self.0 {
            let binding = json!([alias, r.provider, r.base_model, r.model]).to_string();
            db.execute(
                "INSERT OR IGNORE INTO environment VALUES(?,?)",
                params![binding, r.version],
            )?;
            r.version = db.query_row(
                "SELECT id FROM environment WHERE binding=?",
                [binding],
                |row| row.get(0),
            )?;
        }
        let console = self.1.get_mut().unwrap();
        {
            let mut stmt = db.prepare("SELECT id,totals FROM usage")?;
            for row in stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))? {
                let (id, v) = row?;
                console.usage.insert(id, serde_json::from_str(&v)?);
            }
            let mut stmt = db.prepare("SELECT alias,history FROM routes")?;
            for row in
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            {
                let (id, v) = row?;
                if self.0.contains_key(&id) {
                    return Err(format!("Duplicate environment and saved alias: {id}").into());
                }
                let mut routes: Vec<Route> = serde_json::from_str(&v)?;
                for r in &mut routes {
                    if matches!(r.provider.as_str(), "openai" | "gemini") {
                        let target = format!("llm:{}:{}", r.provider, r.model);
                        let result =
                            Self::parse(local, &json!({"saved":target}).to_string(), |name| {
                                if r.managed_key {
                                    vault.get(&r.version).ok()
                                } else {
                                    env::var(name).ok()
                                }
                            });
                        if let Ok(mut restored) = result {
                            r.cloud = restored.0.remove("llm:saved").unwrap().cloud;
                        }
                        r.unavailable = r.cloud.is_none();
                    } else {
                        r.unavailable = r.provider != local && r.provider != "muse";
                    }
                }
                console.versions.insert(id, routes);
            }
        }
        let store = Storage {
            db,
            vault,
            _lock: lock,
        };
        store.cleanup();
        console.storage = Some(store);
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<BTreeMap<String, String>>>);
    impl Vault for Fake {
        fn put(&self, id: &str, key: &str) -> Result<(), &'static str> {
            if key == "deny" {
                return Err(KEY_ERR);
            }
            self.0.lock().unwrap().insert(id.into(), key.into());
            Ok(())
        }
        fn get(&self, id: &str) -> Result<String, &'static str> {
            self.0.lock().unwrap().get(id).cloned().ok_or(KEY_ERR)
        }
        fn remove(&self, id: &str) -> Result<(), &'static str> {
            self.0.lock().unwrap().remove(id);
            Ok(())
        }
    }
    #[test]
    fn restart_rollback_usage_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/providers.sqlite3");
        let vault = Fake::default();
        let open = || {
            Registry::default()
                .restore(&path, "ollama", Box::new(vault.clone()))
                .unwrap()
        };
        let reg = open();
        let save = |model: &str, key: &str| {
            serde_json::from_value(json!({"action":"save","provider":"openai","model":model,"alias":"a","key":key,"options":{"group":"qa","input":1,"output":2}})).unwrap()
        };
        assert!(reg.edit("ollama", save("bad", "deny")).is_err());
        assert!(reg.active().is_empty());
        reg.edit("ollama", save("old", "private-test-value"))
            .unwrap();
        let r = reg.active().remove("llm:a").unwrap();
        reg.record(
            &r,
            32,
            Some(&json!({"usage":{"prompt_tokens":10,"completion_tokens":20}})),
        );
        reg.record(&r, 5, None);
        reg.edit("ollama", save("new", "private-test-value-2"))
            .unwrap();
        drop(reg);
        let reg = open();
        assert_eq!(reg.active()["llm:a"].model, "new");
        reg.edit(
            "ollama",
            serde_json::from_value(json!({"action":"activate","alias":"a","version":r.version}))
                .unwrap(),
        )
        .unwrap();
        drop(reg);
        let reg = open();
        assert_eq!(
            reg.active()["llm:a"].cloud.as_ref().unwrap().key,
            "private-test-value"
        );
        let snapshot = reg.snapshot();
        assert_eq!(snapshot[0]["usage"]["tokens"], 30);
        assert_eq!(snapshot[0]["usage"]["failures"], 1);
        assert_eq!(snapshot[0]["options"]["group"], "qa");
        assert!(!snapshot.to_string().contains("private-test-value"));
        assert!(
            !String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("private-test-value")
        );
        drop(reg);
        vault.0.lock().unwrap().remove(&r.version);
        let reg = open();
        assert!(reg.active().is_empty());
        assert_eq!(reg.snapshot()[0]["unavailable"], true);
        reg.edit(
            "ollama",
            serde_json::from_value(json!({"action":"delete","alias":"a"})).unwrap(),
        )
        .unwrap();
        drop(reg);
        assert!(vault.0.lock().unwrap().is_empty());
        assert_eq!(open().snapshot(), json!([]));
    }
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires access to the login keychain"]
    fn keychain_roundtrip() {
        let id = uuid::Uuid::new_v4().to_string();
        Keychain.put(&id, "temporary-test-only").unwrap();
        let result = Keychain.get(&id);
        Keychain.remove(&id).unwrap();
        assert_eq!(result.unwrap(), "temporary-test-only");
    }
}
