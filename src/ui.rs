use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Gauge, List, ListItem, Paragraph};

use crate::app::App;

const ACCENT: Color = Color::Cyan;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let [list_area, now_area, help_area] = Layout::vertical([
        Constraint::Min(5),
        Constraint::Length(4),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_library(frame, app, list_area);
    draw_now_playing(frame, app, now_area);
    draw_help(frame, app, help_area);
}

fn draw_library(frame: &mut Frame, app: &mut App, area: ratatui::layout::Rect) {
    let items: Vec<ListItem> = app
        .visible
        .iter()
        .map(|&i| {
            let t = &app.tracks[i];
            let playing = app.current == Some(i);
            let marker = if playing { "▶ " } else { "  " };
            let mut spans = vec![
                Span::styled(marker, Style::new().fg(ACCENT)),
                Span::raw(t.title.clone()),
            ];
            if !t.folder.is_empty() {
                spans.push(Span::styled(
                    format!("  {}", t.folder),
                    Style::new().dark_gray(),
                ));
            }
            let line = Line::from(spans);
            if playing {
                ListItem::new(line).style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD))
            } else {
                ListItem::new(line)
            }
        })
        .collect();

    let title = if app.searching || !app.search.is_empty() {
        format!(
            " Library — search: {}{} ",
            app.search,
            if app.searching { "█" } else { "" }
        )
    } else {
        format!(" Library ({} tracks) ", app.tracks.len())
    };

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(title)
                .border_style(Style::new().fg(ACCENT)),
        )
        .highlight_style(
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");

    frame.render_stateful_widget(list, area, &mut app.list_state);
}

fn draw_now_playing(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Now Playing ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [info_area, gauge_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(inner);

    let state = match app.current {
        None => "■",
        Some(_) if app.is_paused() => "⏸",
        Some(_) => "▶",
    };
    let title = app
        .current
        .map(|i| app.tracks[i].title.as_str())
        .unwrap_or("—");
    let info = Line::from(vec![
        Span::styled(format!("{state} "), Style::new().fg(ACCENT)),
        Span::styled(title.to_string(), Style::new().bold()),
        Span::styled(
            format!(
                "   vol {:.0}%  shuffle {}  repeat {}",
                app.volume * 100.0,
                if app.shuffle { "on" } else { "off" },
                app.repeat.label()
            ),
            Style::new().dark_gray(),
        ),
    ]);
    frame.render_widget(Paragraph::new(info), info_area);

    let pos = app.position();
    let ratio = match app.duration {
        Some(d) if !d.is_zero() => (pos.as_secs_f64() / d.as_secs_f64()).clamp(0.0, 1.0),
        _ => 0.0,
    };
    let label = format!(
        "{} / {}",
        fmt_time(pos),
        app.duration.map(fmt_time).unwrap_or_else(|| "--:--".into())
    );
    let gauge = Gauge::default()
        .gauge_style(Style::new().fg(ACCENT).bg(Color::Black))
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, gauge_area);
}

fn draw_help(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let text = if app.searching {
        "type to filter · Enter keep · Esc clear".to_string()
    } else {
        format!(
            "{}  │  ⏎ play · space pause · n/p next/prev · ←/→ seek · +/- vol · s shuffle · r repeat · / search · c current · q quit",
            app.status
        )
    };
    frame.render_widget(Paragraph::new(text).dark_gray(), area);
}

fn fmt_time(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
