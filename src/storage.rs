use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app::Session;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct PersistedState {
    pub active_session: Option<Uuid>,
    pub sessions: Vec<Session>,
}

pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Result<PersistedState> {
        if !self.path.exists() {
            return Ok(PersistedState::default());
        }
        let raw = fs::read_to_string(&self.path)
            .with_context(|| format!("could not read {}", self.path.display()))?;
        serde_json::from_str(&raw).with_context(|| format!("invalid {}", self.path.display()))
    }

    pub fn save(&self, state: &PersistedState) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        let raw = serde_json::to_string_pretty(state).context("could not serialize sessions")?;
        fs::write(&self.path, raw)
            .with_context(|| format!("could not write {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads_sessions() {
        let path = std::env::temp_dir().join(format!("olla-store-{}.json", Uuid::new_v4()));
        let store = SessionStore::new(path.clone());
        let state = PersistedState {
            active_session: None,
            sessions: vec![Session::default()],
        };

        store.save(&state).expect("save");
        let loaded = store.load().expect("load");
        let _ = fs::remove_file(path);

        assert_eq!(loaded.sessions.len(), 1);
        assert_eq!(loaded.sessions[0].title, "New chat");
    }
}
