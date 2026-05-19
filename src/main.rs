mod app;
mod config;
mod ollama;
mod storage;
mod ui;

use std::{io, time::Duration};

use anyhow::Result;
use app::{App, AppEvent, Focus};
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ollama::OllamaClient;
use ratatui::{Terminal, backend::CrosstermBackend};
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> Result<()> {
    let config = config::Config::load()?;
    let store = storage::SessionStore::new(config.data_path.clone());
    let mut app = App::new(config.clone(), store.load().unwrap_or_default());
    let client = OllamaClient::new(config.ollama_host.clone());

    let (tx, mut rx) = mpsc::unbounded_channel();
    spawn_model_refresh(client.clone(), tx.clone());

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    let result = run(&mut terminal, &mut app, &client, tx, &mut rx).await;
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    result
}

async fn run(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    client: &OllamaClient,
    tx: mpsc::UnboundedSender<AppEvent>,
    rx: &mut mpsc::UnboundedReceiver<AppEvent>,
) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;

        while let Ok(event) = rx.try_recv() {
            app.apply_event(event);
            app.persist()?;
        }

        if app.should_quit {
            app.persist()?;
            return Ok(());
        }

        if event::poll(Duration::from_millis(40))?
            && let Event::Key(key) = event::read()?
        {
            handle_key(app, client, &tx, key)?;
            app.persist()?;
        }
    }
}

fn handle_key(
    app: &mut App,
    client: &OllamaClient,
    tx: &mpsc::UnboundedSender<AppEvent>,
    key: KeyEvent,
) -> Result<()> {
    if app.renaming {
        match (key.modifiers, key.code) {
            (_, KeyCode::Esc) => app.cancel_rename(),
            (_, KeyCode::Enter) => app.finish_rename(),
            (_, KeyCode::Backspace) => {
                app.rename_input.pop();
            }
            (_, KeyCode::Char(ch)) => app.rename_input.push(ch),
            _ => {}
        }
        return Ok(());
    }

    match (key.modifiers, key.code) {
        (KeyModifiers::CONTROL, KeyCode::Char('c')) => app.quit(),
        (KeyModifiers::CONTROL, KeyCode::Char('n')) => app.new_session(),
        (KeyModifiers::CONTROL, KeyCode::Char('s')) => app.begin_rename(),
        (KeyModifiers::CONTROL, KeyCode::Char('m')) => app.focus = Focus::Models,
        (KeyModifiers::ALT, KeyCode::Enter) | (KeyModifiers::SHIFT, KeyCode::Enter) => {
            app.input.push('\n');
        }
        (_, KeyCode::Esc) => app.cancel_generation(),
        (_, KeyCode::Tab) => app.next_focus(),
        (_, KeyCode::BackTab) => app.previous_focus(),
        (_, KeyCode::PageUp) => app.scroll_up(6),
        (_, KeyCode::PageDown) => app.scroll_down(6),
        (_, KeyCode::Up) => app.move_selection(-1),
        (_, KeyCode::Down) => app.move_selection(1),
        (_, KeyCode::Enter) => {
            if app.focus == Focus::Input {
                send_prompt(app, client.clone(), tx.clone())?;
            } else {
                app.activate_selection();
            }
        }
        (_, KeyCode::Backspace) => {
            app.input.pop();
        }
        (_, KeyCode::Char('q')) if app.input.is_empty() && !app.is_streaming() => app.quit(),
        (_, KeyCode::Char(ch)) if app.focus == Focus::Input => {
            app.input.push(ch);
        }
        _ => {}
    }
    Ok(())
}

fn send_prompt(
    app: &mut App,
    client: OllamaClient,
    tx: mpsc::UnboundedSender<AppEvent>,
) -> Result<()> {
    let Some(request) = app.prepare_send() else {
        return Ok(());
    };

    let handle = tokio::spawn(async move {
        if let Err(error) = client.chat_stream(request, tx.clone()).await {
            let _ = tx.send(AppEvent::StreamError(error.to_string()));
        }
    });
    app.generation = Some(handle);
    Ok(())
}

fn spawn_model_refresh(client: OllamaClient, tx: mpsc::UnboundedSender<AppEvent>) {
    tokio::spawn(async move {
        match client.list_models().await {
            Ok(models) => {
                let _ = tx.send(AppEvent::ModelsLoaded(models));
            }
            Err(error) => {
                let _ = tx.send(AppEvent::ModelsFailed(error.to_string()));
            }
        }
    });
}
