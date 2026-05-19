use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::app::{AppEvent, ModelInfo};

#[derive(Clone)]
pub struct OllamaClient {
    base_url: String,
    http: reqwest::Client,
}

impl OllamaClient {
    pub fn new(base_url: String) -> Self {
        Self {
            base_url,
            http: reqwest::Client::new(),
        }
    }

    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let response = self
            .http
            .get(format!("{}/api/tags", self.base_url))
            .send()
            .await
            .context("could not connect to Ollama")?
            .error_for_status()
            .context("Ollama returned an error while listing models")?;

        let tags: TagsResponse = response
            .json()
            .await
            .context("invalid model list response")?;
        Ok(tags
            .models
            .into_iter()
            .map(|model| ModelInfo {
                name: if model.name.is_empty() {
                    model.model
                } else {
                    model.name
                },
                size: model.size,
                parameter_size: model.details.and_then(|details| details.parameter_size),
            })
            .collect())
    }

    pub async fn chat_stream(
        &self,
        request: ChatRequest,
        tx: mpsc::UnboundedSender<AppEvent>,
    ) -> Result<()> {
        let response = self
            .http
            .post(format!("{}/api/chat", self.base_url))
            .json(&ChatBody {
                model: request.model,
                messages: request.messages,
                stream: true,
            })
            .send()
            .await
            .context("could not send chat request to Ollama")?
            .error_for_status()
            .context("Ollama rejected the chat request")?;

        let mut pending = String::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("Ollama stream failed")?;
            pending.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(newline) = pending.find('\n') {
                let line = pending[..newline].trim().to_string();
                pending = pending[newline + 1..].to_string();
                if !line.is_empty() {
                    handle_stream_line(&line, &tx)?;
                }
            }
        }
        if !pending.trim().is_empty() {
            handle_stream_line(pending.trim(), &tx)?;
        }
        let _ = tx.send(AppEvent::StreamDone);
        Ok(())
    }
}

fn handle_stream_line(line: &str, tx: &mpsc::UnboundedSender<AppEvent>) -> Result<()> {
    let chunk = parse_chat_chunk(line)?;
    if let Some(message) = chunk.message {
        if !message.content.is_empty() {
            let _ = tx.send(AppEvent::StreamDelta(message.content));
        }
    }
    if chunk.done {
        let _ = tx.send(AppEvent::StreamDone);
    }
    Ok(())
}

pub fn parse_chat_chunk(line: &str) -> Result<ChatChunk> {
    let chunk: ChatChunk = serde_json::from_str(line).context("invalid Ollama stream chunk")?;
    if let Some(error) = chunk.error.as_deref() {
        bail!(error.to_string());
    }
    Ok(chunk)
}

#[derive(Clone, Debug, Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Serialize)]
struct ChatBody {
    model: String,
    messages: Vec<ChatMessage>,
    stream: bool,
}

#[derive(Deserialize)]
struct TagsResponse {
    models: Vec<TagModel>,
}

#[derive(Deserialize)]
struct TagModel {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    size: Option<u64>,
    details: Option<TagDetails>,
}

#[derive(Deserialize)]
struct TagDetails {
    parameter_size: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChatChunk {
    #[serde(default)]
    pub message: Option<ChunkMessage>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkMessage {
    #[serde(default)]
    pub content: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stream_chunk_content() {
        let chunk =
            parse_chat_chunk(r#"{"message":{"role":"assistant","content":"hello"},"done":false}"#)
                .expect("chunk");

        assert_eq!(chunk.message.unwrap().content, "hello");
        assert!(!chunk.done);
    }

    #[test]
    fn parses_stream_error() {
        let error = parse_chat_chunk(r#"{"error":"model not found"}"#).unwrap_err();

        assert!(error.to_string().contains("model not found"));
    }
}
