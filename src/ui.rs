use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, Padding, Paragraph, Wrap},
};

use crate::app::{App, Focus, Message, Role, format_time};

const BG: Color = Color::Rgb(0x00, 0x00, 0x00);
const PANEL: Color = Color::Rgb(0x08, 0x08, 0x08);
const PANEL_HI: Color = Color::Rgb(0x16, 0x16, 0x16);
const BORDER: Color = Color::Rgb(0x30, 0x30, 0x30);
const TEXT: Color = Color::Rgb(0xcc, 0xcc, 0xcc);
const TITLE: Color = Color::Rgb(0xee, 0xee, 0xee);
const MUTED: Color = Color::Rgb(0x60, 0x60, 0x60);
const INACTIVE: Color = Color::Rgb(0x40, 0x40, 0x40);
const HI: Color = Color::Rgb(0xb5, 0x40, 0x40);
const GREEN: Color = Color::Rgb(0x0d, 0xe7, 0x56);
const MEM: Color = Color::Rgb(0x6c, 0x6c, 0x4b);
const NET: Color = Color::Rgb(0x5c, 0x58, 0x8d);
const AMBER: Color = Color::Rgb(0xcb, 0xc0, 0x6c);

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
    if app.show_help {
        draw_help(frame, area);
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let model = app
        .selected_model_name()
        .unwrap_or_else(|| "no model".to_string());
    let title = Line::from(vec![
        Span::styled(
            "ollama-tui",
            Style::default().fg(HI).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(model, Style::default().fg(TITLE)),
        Span::raw("  "),
        Span::styled(&app.status, Style::default().fg(MUTED)),
        Span::raw("  "),
        Span::styled("?", Style::default().fg(HI)),
        Span::styled(" help", Style::default().fg(MUTED)),
    ]);
    frame.render_widget(
        Paragraph::new(title)
            .block(chrome(" local ollama ", app.focus == Focus::Input))
            .alignment(Alignment::Left),
        area,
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
                    Span::styled(marker, Style::default().fg(HI)),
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
            .block(chrome(
                " sessions - ctrl+d delete ",
                app.focus == Focus::Sessions,
            ))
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
                        Span::styled(marker, Style::default().fg(MEM)),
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
            Style::default().fg(INACTIVE),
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
                    .border_style(Style::default().fg(HI))
                    .style(Style::default().bg(PANEL_HI).fg(TEXT))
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
            Style::default().fg(INACTIVE),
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
                    .border_style(Style::default().fg(HI))
                    .style(Style::default().bg(PANEL_HI).fg(TEXT))
                    .padding(Padding::new(2, 2, 1, 1)),
            )
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_message(message: &Message, width: usize) -> Vec<Line<'static>> {
    let (name, color) = match message.role {
        Role::User => ("you", NET),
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
            Span::styled(app.config.ollama_host.clone(), Style::default().fg(HI)),
        ]),
        Line::from(Span::styled(
            "Press ? for commands, Ctrl+M to choose a model, Ctrl+N for a fresh chat.",
            Style::default().fg(MUTED),
        )),
    ]
}

fn chrome(title: &'static str, focused: bool) -> Block<'static> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if focused { HI } else { BORDER }))
        .style(
            Style::default()
                .bg(if focused { PANEL_HI } else { PANEL })
                .fg(TEXT),
        )
}

fn draw_help(frame: &mut Frame, area: Rect) {
    let popup = centered_rect(area.width.min(76), 19, area);
    frame.render_widget(Clear, popup);
    let rows = vec![
        Line::from(vec![
            Span::styled("?", Style::default().fg(HI).add_modifier(Modifier::BOLD)),
            Span::raw(" / "),
            Span::styled("F1", Style::default().fg(HI).add_modifier(Modifier::BOLD)),
            Span::styled("        Toggle this help", Style::default().fg(TEXT)),
        ]),
        Line::from(vec![
            Span::styled("Tab", Style::default().fg(HI)),
            Span::raw("             Cycle focus"),
        ]),
        Line::from(vec![
            Span::styled("Shift+Tab", Style::default().fg(HI)),
            Span::raw("       Cycle focus backward"),
        ]),
        Line::from(vec![
            Span::styled("Enter", Style::default().fg(HI)),
            Span::raw("           Send prompt or activate selection"),
        ]),
        Line::from(vec![
            Span::styled("Alt+Enter", Style::default().fg(HI)),
            Span::raw("       Insert newline"),
        ]),
        Line::from(vec![
            Span::styled("Ctrl+N", Style::default().fg(HI)),
            Span::raw("          New chat"),
        ]),
        Line::from(vec![
            Span::styled("Ctrl+S", Style::default().fg(HI)),
            Span::raw("          Rename chat"),
        ]),
        Line::from(vec![
            Span::styled("Ctrl+D", Style::default().fg(HI)),
            Span::raw("          Delete selected chat"),
        ]),
        Line::from(vec![
            Span::styled("Ctrl+M", Style::default().fg(HI)),
            Span::raw("          Focus model picker"),
        ]),
        Line::from(vec![
            Span::styled("Up/Down", Style::default().fg(HI)),
            Span::raw("         Select item or scroll transcript"),
        ]),
        Line::from(vec![
            Span::styled("PageUp/PageDown", Style::default().fg(HI)),
            Span::raw(" Scroll transcript faster"),
        ]),
        Line::from(vec![
            Span::styled("Mouse click", Style::default().fg(HI)),
            Span::raw("     Select sessions, models, or composer"),
        ]),
        Line::from(vec![
            Span::styled("Mouse wheel", Style::default().fg(HI)),
            Span::raw("     Scroll transcript"),
        ]),
        Line::from(vec![
            Span::styled("Esc", Style::default().fg(HI)),
            Span::raw("             Close overlay or cancel generation"),
        ]),
        Line::from(vec![
            Span::styled("q / Ctrl+C", Style::default().fg(HI)),
            Span::raw("      Quit when composer is empty"),
        ]),
    ];

    frame.render_widget(
        Paragraph::new(Text::from(rows))
            .block(
                Block::default()
                    .title(" help ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(HI))
                    .style(Style::default().bg(PANEL_HI).fg(TEXT))
                    .padding(Padding::new(2, 2, 1, 1)),
            )
            .wrap(Wrap { trim: false }),
        popup,
    );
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
