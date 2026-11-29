use std::io::{self, Stdout};
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Terminal;

pub type Tui = Terminal<CrosstermBackend<Stdout>>;

pub fn init_terminal() -> io::Result<Tui> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    Terminal::new(CrosstermBackend::new(stdout))
}

pub fn restore_terminal(terminal: &mut Tui) -> io::Result<()> {
    disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    terminal.show_cursor()
}

pub fn run_tui() -> Result<(), String> {
    let mut terminal = init_terminal().map_err(|e| e.to_string())?;
    let res = run_app(&mut terminal);
    let _ = restore_terminal(&mut terminal);
    res
}

fn run_app(terminal: &mut Tui) -> Result<(), String> {
    let areas = vec![
        "Appearance",
        "Colors",
        "Window & tabs",
        "Profile",
        "Behavior",
        "Features",
        "Installer",
        "Other",
        "Remove",
        "Done",
    ];
    let mut state = ListState::default();
    state.select(Some(0));

    loop {
        terminal
            .draw(|f| {
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Length(3), Constraint::Min(1), Constraint::Length(3)])
                    .split(f.area());

                let title = Paragraph::new(Line::from(vec![
                    Span::styled(" pimpt ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                    Span::raw("— interactive Windows Terminal setup assistant"),
                ]))
                .block(Block::default().borders(Borders::ALL));
                f.render_widget(title, chunks[0]);

                let items: Vec<ListItem> = areas.iter().map(|a| ListItem::new(*a)).collect();
                let list = List::new(items)
                    .block(Block::default().borders(Borders::ALL).title("Areas"))
                    .highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
                    .highlight_symbol("> ");
                f.render_stateful_widget(list, chunks[1], &mut state);

                let help = Paragraph::new("↑/↓ select · Enter choose · q/Esc quit")
                    .block(Block::default().borders(Borders::ALL));
                f.render_widget(help, chunks[2]);
            })
            .map_err(|e| e.to_string())?;

        if event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
            if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Down => {
                        let i = state.selected().unwrap_or(0);
                        state.select(Some((i + 1).min(areas.len() - 1)));
                    }
                    KeyCode::Up => {
                        let i = state.selected().unwrap_or(0);
                        state.select(Some(i.saturating_sub(1)));
                    }
                    KeyCode::Enter => {
                        if state.selected() == Some(areas.len() - 1) {
                            return Ok(());
                        }
                        // Placeholder: full screen wiring in Task 9/10
                    }
                    _ => {}
                }
            }
        }
    }
}
