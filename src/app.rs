use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::{config::Config, ollama::ChatRequest, storage::PersistedState};

#[derive(Debug)]
pub enum AppEvent {
    ModelsLoaded(Vec<ModelInfo>),
    ModelsFailed(String),
    StreamDelta(String),
    StreamDone,
    StreamError(String),
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct ModelInfo {
    pub name: String,
    pub size: Option<u64>,
    pub parameter_size: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Session {
    pub id: Uuid,
    pub title: String,
    pub model: Option<String>,
    pub messages: Vec<Message>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Default for Session {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            title: "New chat".to_string(),
            model: None,
            messages: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Sessions,
    Models,
    Input,
}

pub struct App {
    pub config: Config,
    pub sessions: Vec<Session>,
    pub active_session: usize,
    pub models: Vec<ModelInfo>,
    pub selected_model: usize,
    pub input: String,
    pub rename_input: String,
    pub renaming: bool,
    pub show_help: bool,
    pub focus: Focus,
    pub status: String,
    pub error: Option<String>,
    pub transcript_scroll: u16,
    pub should_quit: bool,
    pub generation: Option<JoinHandle<()>>,
}

impl App {
    pub fn new(config: Config, persisted: PersistedState) -> Self {
        let mut sessions = persisted.sessions;
        if sessions.is_empty() {
            sessions.push(Session::default());
        }
        let active_session = persisted
            .active_session
            .and_then(|id| sessions.iter().position(|session| session.id == id))
            .unwrap_or(0);

        Self {
            config,
            sessions,
            active_session,
            models: Vec::new(),
            selected_model: 0,
            input: String::new(),
            rename_input: String::new(),
            renaming: false,
            show_help: false,
            focus: Focus::Input,
            status: "Connecting to Ollama...".to_string(),
            error: None,
            transcript_scroll: 0,
            should_quit: false,
            generation: None,
        }
    }

    pub fn active_session(&self) -> &Session {
        &self.sessions[self.active_session]
    }

    pub fn active_session_mut(&mut self) -> &mut Session {
        &mut self.sessions[self.active_session]
    }

    pub fn is_streaming(&self) -> bool {
        self.generation.is_some()
    }

    pub fn persist(&mut self) {
        if let Err(error) =
            crate::storage::SessionStore::new(self.config.data_path.clone()).save(&PersistedState {
                active_session: Some(self.active_session().id),
                sessions: self.sessions.clone(),
            })
        {
            self.status = "Session save failed".to_string();
            self.error = Some(format!(
                "{error}. Set OLLA_DATA_DIR to a writable directory to enable saved chats."
            ));
        }
    }

    pub fn apply_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::ModelsLoaded(models) => {
                self.models = models;
                self.error = None;
                if let Some(model) = self.models.first() {
                    self.status = format!("Ready - {}", model.name);
                    if self.active_session().model.is_none() {
                        self.active_session_mut().model = Some(model.name.clone());
                    }
                } else {
                    self.status = "No local Ollama models found".to_string();
                    self.error = Some(
                        "Run `ollama pull <model>` and restart or open the model picker."
                            .to_string(),
                    );
                }
                self.sync_selected_model();
            }
            AppEvent::ModelsFailed(error) => {
                self.status = "Ollama is offline".to_string();
                self.error = Some(format!(
                    "{error}. Start Ollama or set OLLAMA_HOST; current host is {}.",
                    self.config.ollama_host
                ));
            }
            AppEvent::StreamDelta(delta) => {
                if let Some(message) = self.active_session_mut().messages.last_mut() {
                    message.content.push_str(&delta);
                    message.created_at = Utc::now();
                }
                self.active_session_mut().updated_at = Utc::now();
                self.status = "Streaming response... Esc cancels".to_string();
            }
            AppEvent::StreamDone => {
                self.generation = None;
                self.active_session_mut().updated_at = Utc::now();
                self.status = "Ready".to_string();
            }
            AppEvent::StreamError(error) => {
                self.generation = None;
                self.status = "Request failed".to_string();
                self.error = Some(error);
                if let Some(message) = self.active_session_mut().messages.last_mut()
                    && message.role == Role::Assistant
                    && message.content.is_empty()
                {
                    message.content = "[request failed]".to_string();
                }
            }
        }
    }

    pub fn prepare_send(&mut self) -> Option<ChatRequest> {
        if self.is_streaming() {
            return None;
        }
        let prompt = self.input.trim().to_string();
        if prompt.is_empty() {
            return None;
        }
        let model = self.selected_model_name()?;
        self.input.clear();
        self.error = None;

        let now = Utc::now();
        let should_title = self.active_session().messages.is_empty();
        {
            let session = self.active_session_mut();
            if session.model.is_none() {
                session.model = Some(model.clone());
            }
            session.messages.push(Message {
                role: Role::User,
                content: prompt.clone(),
                created_at: now,
            });
            session.messages.push(Message {
                role: Role::Assistant,
                content: String::new(),
                created_at: now,
            });
            session.updated_at = now;
            if should_title {
                session.title = title_from_prompt(&prompt);
            }
        }
        self.status = format!("Sending to {model}...");
        let messages = self.active_session().messages[..self.active_session().messages.len() - 1]
            .iter()
            .map(|message| crate::ollama::ChatMessage {
                role: match message.role {
                    Role::User => "user".to_string(),
                    Role::Assistant => "assistant".to_string(),
                },
                content: message.content.clone(),
            })
            .collect();

        Some(ChatRequest { model, messages })
    }

    pub fn cancel_generation(&mut self) {
        if let Some(handle) = self.generation.take() {
            handle.abort();
            self.status = "Generation canceled".to_string();
            if let Some(message) = self.active_session_mut().messages.last_mut()
                && message.role == Role::Assistant
                && message.content.is_empty()
            {
                message.content = "[canceled]".to_string();
            }
        } else {
            self.error = None;
        }
    }

    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
        if self.show_help {
            self.error = None;
            self.status = "Help".to_string();
        } else {
            self.status = "Ready".to_string();
        }
    }

    pub fn close_overlay(&mut self) -> bool {
        if self.show_help {
            self.show_help = false;
            self.status = "Ready".to_string();
            return true;
        }
        if self.error.is_some() {
            self.error = None;
            return true;
        }
        false
    }

    pub fn begin_rename(&mut self) {
        self.rename_input = self.active_session().title.clone();
        self.renaming = true;
        self.status = "Rename chat".to_string();
    }

    pub fn cancel_rename(&mut self) {
        self.rename_input.clear();
        self.renaming = false;
        self.status = "Ready".to_string();
    }

    pub fn finish_rename(&mut self) {
        let title = self.rename_input.trim().to_string();
        if !title.is_empty() {
            let session = self.active_session_mut();
            session.title = title;
            session.updated_at = Utc::now();
        }
        self.rename_input.clear();
        self.renaming = false;
        self.status = "Chat renamed".to_string();
    }

    pub fn quit(&mut self) {
        self.cancel_generation();
        self.should_quit = true;
    }

    pub fn new_session(&mut self) {
        self.cancel_generation();
        let session = Session {
            model: self.selected_model_name(),
            ..Session::default()
        };
        self.sessions.insert(0, session);
        self.active_session = 0;
        self.focus = Focus::Input;
        self.transcript_scroll = 0;
        self.status = "New chat".to_string();
    }

    pub fn delete_active_session(&mut self) {
        if self.is_streaming() {
            self.status = "Cancel generation before deleting chat".to_string();
            return;
        }
        if self.sessions.len() == 1 {
            self.sessions[0] = Session {
                model: self.selected_model_name(),
                ..Session::default()
            };
            self.active_session = 0;
            self.status = "Chat cleared".to_string();
            return;
        }

        self.sessions.remove(self.active_session);
        self.active_session = self
            .active_session
            .min(self.sessions.len().saturating_sub(1));
        self.transcript_scroll = 0;
        self.sync_selected_model();
        self.status = "Chat deleted".to_string();
    }

    pub fn next_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Sessions => Focus::Models,
            Focus::Models => Focus::Input,
            Focus::Input => Focus::Sessions,
        };
    }

    pub fn previous_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Sessions => Focus::Input,
            Focus::Models => Focus::Sessions,
            Focus::Input => Focus::Models,
        };
    }

    pub fn move_selection(&mut self, delta: isize) {
        match self.focus {
            Focus::Sessions => {
                self.active_session = move_index(self.active_session, self.sessions.len(), delta);
                self.sync_selected_model();
                self.transcript_scroll = 0;
            }
            Focus::Models => {
                self.selected_model = move_index(self.selected_model, self.models.len(), delta);
            }
            Focus::Input => {
                if delta < 0 {
                    self.scroll_up(1);
                } else {
                    self.scroll_down(1);
                }
            }
        }
    }

    pub fn select_session(&mut self, index: usize) {
        if index < self.sessions.len() {
            self.active_session = index;
            self.focus = Focus::Sessions;
            self.transcript_scroll = 0;
            self.sync_selected_model();
        }
    }

    pub fn select_model(&mut self, index: usize) {
        if index < self.models.len() {
            self.selected_model = index;
            self.focus = Focus::Models;
            self.activate_selection();
        }
    }

    pub fn activate_selection(&mut self) {
        if self.focus == Focus::Models
            && let Some(model) = self.models.get(self.selected_model)
        {
            let name = model.name.clone();
            self.active_session_mut().model = Some(name.clone());
            self.status = format!("Model set to {name}");
            self.focus = Focus::Input;
        }
    }

    pub fn scroll_up(&mut self, amount: u16) {
        self.transcript_scroll = self.transcript_scroll.saturating_add(amount);
    }

    pub fn scroll_down(&mut self, amount: u16) {
        self.transcript_scroll = self.transcript_scroll.saturating_sub(amount);
    }

    pub fn selected_model_name(&self) -> Option<String> {
        self.active_session().model.clone().or_else(|| {
            self.models
                .get(self.selected_model)
                .map(|model| model.name.clone())
        })
    }

    fn sync_selected_model(&mut self) {
        if let Some(active_model) = self.active_session().model.as_deref()
            && let Some(index) = self
                .models
                .iter()
                .position(|model| model.name == active_model)
        {
            self.selected_model = index;
        }
    }
}

fn move_index(current: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    let next = current as isize + delta;
    next.clamp(0, len.saturating_sub(1) as isize) as usize
}

fn title_from_prompt(prompt: &str) -> String {
    let cleaned = prompt.replace('\n', " ");
    let title: String = cleaned.chars().take(42).collect();
    if cleaned.chars().count() > 42 {
        format!("{title}...")
    } else {
        title
    }
}

pub fn format_time(timestamp: DateTime<Utc>) -> String {
    timestamp
        .with_timezone(&Local)
        .format("%b %-d, %-I:%M %p")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let config = Config {
            ollama_host: "http://localhost:11434".to_string(),
            data_path: std::env::temp_dir().join(format!("olla-test-{}.json", Uuid::new_v4())),
        };
        let mut app = App::new(config, PersistedState::default());
        app.apply_event(AppEvent::ModelsLoaded(vec![ModelInfo {
            name: "llama3.2".to_string(),
            size: None,
            parameter_size: Some("3B".to_string()),
        }]));
        app
    }

    #[test]
    fn prepare_send_adds_user_and_assistant_placeholder() {
        let mut app = test_app();
        app.input = "Explain Rust ownership".to_string();

        let request = app.prepare_send().expect("request");

        assert_eq!(request.model, "llama3.2");
        assert_eq!(request.messages.len(), 1);
        assert_eq!(app.active_session().messages.len(), 2);
        assert_eq!(app.active_session().messages[0].role, Role::User);
        assert_eq!(app.active_session().messages[1].role, Role::Assistant);
    }

    #[test]
    fn stream_delta_updates_last_assistant_message() {
        let mut app = test_app();
        app.input = "hello".to_string();
        app.prepare_send();

        app.apply_event(AppEvent::StreamDelta("hi".to_string()));
        app.apply_event(AppEvent::StreamDelta(" there".to_string()));

        assert_eq!(
            app.active_session().messages.last().unwrap().content,
            "hi there"
        );
    }
}
