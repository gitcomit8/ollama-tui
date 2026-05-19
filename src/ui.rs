use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, Padding, Paragraph, Wrap},
};

use crate::app::{App, Focus, Message, Role, format_time};

const BG: Color = Color::Rgb(10, 12, 16);
const PANEL: Color = Color::Rgb(18, 22, 30);
const PANEL_HI: Color = Color::Rgb(28, 34, 46);
const BORDER: Color = Color::Rgb(66, 76, 96);
const TEXT: Color = Color::Rgb(226, 232, 240);
const MUTED: Color = Color::Rgb(148, 163, 184);
const CYAN: Color = Color::Rgb(56, 189, 248);
const GREEN: Color = Color::Rgb(74, 222, 128);
const ROSE: Color = Color::Rgb(251, 113, 133);
const AMBER: Color = Color::Rgb(251, 191, 36);

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Clear, area);
    let root = Block::default().style(Style::default().bg(BG).fg(TEXT));
    frame.render_widget(root, area);

    let shell = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(12),
            Constraint::Length(5),
        ])
        .split(area);

    draw_header(frame, shell[0], app);

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(31), Constraint::Min(48)])
        .split(shell[1]);
    draw_sidebar(frame, body[0], app);
    draw_transcript(frame, body[1], app);
    draw_input(frame, shell[2], app);

    if let Some(error) = &app.error {
        draw_error(frame, area, error);
    }
    if app.renaming {
        draw_rename(frame, area, app);
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let model = app
        .selected_model_name()
        .unwrap_or_else(|| "no model".to_string());
    let title = Line::from(vec![
        Span::styled(
            "olla",
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(model, Style::default().fg(TEXT)),
        Span::raw("  "),
        Span::styled(&app.status, Style::default().fg(MUTED)),
    ]);
    let help = Line::from(vec![
        Span::styled("Tab", Style::default().fg(CYAN)),
        Span::raw(" focus  "),
        Span::styled("Ctrl+N", Style::default().fg(CYAN)),
        Span::raw(" new  "),
        Span::styled("Ctrl+S", Style::default().fg(CYAN)),
        Span::raw(" rename  "),
        Span::styled("Ctrl+M", Style::default().fg(CYAN)),
        Span::raw(" models  "),
        Span::styled("Esc", Style::default().fg(CYAN)),
        Span::raw(" cancel"),
    ]);
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(20), Constraint::Length(57)])
        .split(area);
    frame.render_widget(
        Paragraph::new(title)
            .block(chrome(" local ollama ", app.focus == Focus::Input))
            .alignment(Alignment::Left),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(help)
            .block(chrome(" keys ", false))
            .alignment(Alignment::Right),
        chunks[1],
    );
}

fn draw_sidebar(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);
    draw_sessions(frame, chunks[0], app);
    draw_models(frame, chunks[1], app);
}

fn draw_sessions(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = app
        .sessions
        .iter()
        .enumerate()
        .map(|(index, session)| {
            let marker = if index == app.active_session {
                ">"
            } else {
                " "
            };
            let count = session.messages.len();
            let model = session.model.as_deref().unwrap_or("model");
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(marker, Style::default().fg(CYAN)),
                    Span::raw(" "),
                    Span::styled(
                        session.title.clone(),
                        Style::default().fg(if index == app.active_session {
                            TEXT
                        } else {
                            MUTED
                        }),
                    ),
                ]),
                Line::from(Span::styled(
                    format!("{count} msgs - {model}"),
                    Style::default().fg(MUTED),
                )),
            ])
        })
        .collect();

    frame.render_widget(
        List::new(items)
            .block(chrome(" sessions ", app.focus == Focus::Sessions))
            .style(Style::default().bg(PANEL)),
        area,
    );
}

fn draw_models(frame: &mut Frame, area: Rect, app: &App) {
    let items = if app.models.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "No models found",
            Style::default().fg(AMBER),
        )))]
    } else {
        app.models
            .iter()
            .enumerate()
            .map(|(index, model)| {
                let marker = if index == app.selected_model {
                    ">"
                } else {
                    " "
                };
                let meta = model
                    .parameter_size
                    .clone()
                    .or_else(|| model.size.map(human_size))
                    .unwrap_or_else(|| "local".to_string());
                ListItem::new(vec![
                    Line::from(vec![
                        Span::styled(marker, Style::default().fg(GREEN)),
                        Span::raw(" "),
                        Span::styled(&model.name, Style::default().fg(TEXT)),
                    ]),
                    Line::from(Span::styled(meta, Style::default().fg(MUTED))),
                ])
            })
            .collect()
    };

    frame.render_widget(
        List::new(items)
            .block(chrome(" models ", app.focus == Focus::Models))
            .style(Style::default().bg(PANEL)),
        area,
    );
}

fn draw_transcript(frame: &mut Frame, area: Rect, app: &App) {
    let messages = &app.active_session().messages;
    let mut lines = Vec::new();
    if messages.is_empty() {
        lines.extend(empty_state(app));
    } else {
        for message in messages {
            lines.extend(render_message(
                message,
                area.width.saturating_sub(6) as usize,
            ));
            lines.push(Line::raw(""));
        }
    }

    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(chrome(" transcript ", false))
            .style(Style::default().bg(PANEL).fg(TEXT))
            .scroll((app.transcript_scroll, 0))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_input(frame: &mut Frame, area: Rect, app: &App) {
    let label = if app.is_streaming() {
        " composing - streaming "
    } else {
        " compose "
    };
    let text = if app.input.is_empty() {
        Text::from(Line::from(Span::styled(
            "Ask a local model...",
            Style::default().fg(Color::Rgb(88, 100, 122)),
        )))
    } else {
        Text::from(app.input.clone())
    };
    let block = chrome(label, app.focus == Focus::Input).padding(Padding::horizontal(1));
    frame.render_widget(
        Paragraph::new(text)
            .block(block)
            .style(Style::default().bg(PANEL).fg(TEXT))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_error(frame: &mut Frame, area: Rect, error: &str) {
    let width = area.width.min(74);
    let height = 7;
    let popup = centered_rect(width, height, area);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(error)
            .block(
                Block::default()
                    .title(" notice ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(ROSE))
                    .style(Style::default().bg(Color::Rgb(28, 19, 26)).fg(TEXT))
                    .padding(Padding::new(2, 2, 1, 1)),
            )
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn draw_rename(frame: &mut Frame, area: Rect, app: &App) {
    let popup = centered_rect(area.width.min(64), 7, area);
    frame.render_widget(Clear, popup);
    let text = if app.rename_input.is_empty() {
        Text::from(Line::from(Span::styled(
            "Session title",
            Style::default().fg(Color::Rgb(88, 100, 122)),
        )))
    } else {
        Text::from(app.rename_input.clone())
    };
    frame.render_widget(
        Paragraph::new(text)
            .block(
                Block::default()
                    .title(" rename chat ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(CYAN))
                    .style(Style::default().bg(PANEL_HI).fg(TEXT))
                    .padding(Padding::new(2, 2, 1, 1)),
            )
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_message(message: &Message, width: usize) -> Vec<Line<'static>> {
    let (name, color) = match message.role {
        Role::User => ("you", CYAN),
        Role::Assistant => ("ollama", GREEN),
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(
            name,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(format_time(message.created_at), Style::default().fg(MUTED)),
    ])];

    if message.content.is_empty() {
        lines.push(Line::from(Span::styled(
            "thinking...",
            Style::default().fg(MUTED),
        )));
        return lines;
    }

    for paragraph in message.content.split('\n') {
        if paragraph.is_empty() {
            lines.push(Line::raw(""));
        } else {
            for wrapped in textwrap::wrap(paragraph, width.max(16)) {
                lines.push(Line::from(Span::styled(
                    wrapped.to_string(),
                    Style::default().fg(TEXT),
                )));
            }
        }
    }
    lines
}

fn empty_state(app: &App) -> Vec<Line<'static>> {
    vec![
        Line::raw(""),
        Line::from(Span::styled(
            "Start a conversation with a local Ollama model.",
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::styled("Host ", Style::default().fg(MUTED)),
            Span::styled(app.config.ollama_host.clone(), Style::default().fg(CYAN)),
        ]),
        Line::from(Span::styled(
            "Use Ctrl+M to choose a model, Ctrl+N for a fresh chat.",
            Style::default().fg(MUTED),
        )),
    ]
}

fn chrome(title: &'static str, focused: bool) -> Block<'static> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if focused { CYAN } else { BORDER }))
        .style(
            Style::default()
                .bg(if focused { PANEL_HI } else { PANEL })
                .fg(TEXT),
        )
}

fn human_size(size: u64) -> String {
    let gb = size as f64 / 1024_f64.powi(3);
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", size as f64 / 1024_f64.powi(2))
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(area.height.saturating_sub(height) / 2),
            Constraint::Length(height),
            Constraint::Min(0),
        ])
        .split(area);
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(area.width.saturating_sub(width) / 2),
            Constraint::Length(width),
            Constraint::Min(0),
        ])
        .split(vertical[1]);
    horizontal[1].inner(Margin::new(0, 0))
}
