use std::{env, path::PathBuf};

use anyhow::{Context, Result};

#[derive(Clone, Debug)]
pub struct Config {
    pub ollama_host: String,
    pub data_path: PathBuf,
}

impl Config {
    pub fn load() -> Result<Self> {
        let ollama_host = env::var("OLLAMA_HOST")
            .unwrap_or_else(|_| "http://localhost:11434".to_string())
            .trim_end_matches('/')
            .to_string();

        let data_root = env::var("OLLA_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|_| dirs::data_local_dir().context("could not locate a local data directory"))
            .context("set OLLA_DATA_DIR to choose where sessions are stored")?;

        Ok(Self {
            ollama_host,
            data_path: data_root.join("ollama-tui").join("sessions.json"),
        })
    }
}
