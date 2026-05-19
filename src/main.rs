mod app;
mod config;
mod ollama;
mod storage;
mod ui;

use std::{io, time::Duration};

use anyhow::Result;
use app::{App, AppEvent, Focus};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyModifiers,
        MouseButton, MouseEvent, MouseEventKind,
    },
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
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    let result = run(&mut terminal, &mut app, &client, tx, &mut rx).await;
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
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
            app.persist();
        }

        if app.should_quit {
            app.persist();
            return Ok(());
        }

        if event::poll(Duration::from_millis(40))? {
            match event::read()? {
                Event::Key(key) => {
                    handle_key(app, client, &tx, key)?;
                    app.persist();
                }
                Event::Mouse(mouse) => {
                    handle_mouse(app, mouse);
                    app.persist();
                }
                _ => {}
            }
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

    if app.show_help {
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('h') => {
                app.toggle_help();
            }
            _ => {}
        }
        return Ok(());
    }

    match (key.modifiers, key.code) {
        (KeyModifiers::CONTROL, KeyCode::Char('c')) => app.quit(),
        (KeyModifiers::CONTROL, KeyCode::Char('n')) => app.new_session(),
        (KeyModifiers::CONTROL, KeyCode::Char('s')) => app.begin_rename(),
        (KeyModifiers::CONTROL, KeyCode::Char('m')) => app.focus = Focus::Models,
        (KeyModifiers::CONTROL, KeyCode::Char('d')) => app.delete_active_session(),
        (_, KeyCode::Char('?')) | (_, KeyCode::F(1)) => app.toggle_help(),
        (KeyModifiers::ALT, KeyCode::Enter) | (KeyModifiers::SHIFT, KeyCode::Enter) => {
            app.input.push('\n');
        }
        (_, KeyCode::Esc) if !app.close_overlay() => {
            app.cancel_generation();
        }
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

fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    if matches!(mouse.kind, MouseEventKind::ScrollUp) {
        app.scroll_up(3);
        return;
    }
    if matches!(mouse.kind, MouseEventKind::ScrollDown) {
        app.scroll_down(3);
        return;
    }
    if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
        return;
    }

    if app.show_help || app.error.is_some() {
        app.close_overlay();
        return;
    }

    let column = mouse.column;
    let row = mouse.row;
    if row >= 4 && column < 31 {
        let session_index = row.saturating_sub(5) / 2;
        if session_index < app.sessions.len() as u16 {
            app.select_session(session_index as usize);
        } else if row >= 14 {
            let model_index = row.saturating_sub(14) / 2;
            app.select_model(model_index as usize);
        }
    } else if row >= 20 {
        app.focus = Focus::Input;
    }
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
