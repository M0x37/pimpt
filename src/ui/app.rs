use std::collections::HashMap;
use std::io::{self, Stdout};
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Terminal;

use crate::installer::{apply_answers, read_configured_answers, ApplyOptions};
use crate::settings::{Prompt, SettingValue, SETTINGS, SettingGroup, BACKGROUND_CUSTOM, normalize_hex};
use crate::summary::build_summary_sections;
use crate::wtsettings::{find_settings_path, list_settings_backups, restore_settings_backup};

pub type Tui = Terminal<CrosstermBackend<Stdout>>;

#[derive(Clone)]
enum Screen {
    Areas,
    Settings { group: SettingGroup },
    Prompt { setting_id: &'static str },
    Summary,
    ConfirmApply,
    Other,
    RestoreBackup,
    Installer,
    Remove,
    Message { title: String, body: String, is_error: bool },
}

struct App {
    screen: Screen,
    areas: Vec<(&'static str, SettingGroupOrSpecial)>,
    area_idx: usize,
    list_idx: usize,
    answers: HashMap<String, SettingValue>,
    settings_path: Option<String>,
    input: String,
    prompt_idx: usize,
    confirm_yes: bool,
    message_next: Option<Box<Screen>>,
    status: String,
}

#[derive(Clone, Copy)]
enum SettingGroupOrSpecial {
    Group(SettingGroup),
    Installer,
    Other,
    Remove,
    Done,
}

impl App {
    fn new() -> Self {
        let settings_path = find_settings_path();
        let answers = read_configured_answers(settings_path.as_deref());
        Self {
            screen: Screen::Areas,
            areas: vec![
                ("Appearance", SettingGroupOrSpecial::Group(SettingGroup::Appearance)),
                ("Colors", SettingGroupOrSpecial::Group(SettingGroup::Colors)),
                ("Window & tabs", SettingGroupOrSpecial::Group(SettingGroup::WindowTabs)),
                ("Profile", SettingGroupOrSpecial::Group(SettingGroup::Profile)),
                ("Behavior", SettingGroupOrSpecial::Group(SettingGroup::Behavior)),
                ("Features", SettingGroupOrSpecial::Group(SettingGroup::Features)),
                ("Installer", SettingGroupOrSpecial::Installer),
                ("Other", SettingGroupOrSpecial::Other),
                ("Remove", SettingGroupOrSpecial::Remove),
                ("Done", SettingGroupOrSpecial::Done),
            ],
            area_idx: 0,
            list_idx: 0,
            answers,
            settings_path,
            input: String::new(),
            prompt_idx: 0,
            confirm_yes: true,
            message_next: None,
            status: String::new(),
        }
    }

    fn settings_for_group(&self, group: SettingGroup) -> Vec<&'static crate::settings::SettingDefinition> {
        SETTINGS.iter().filter(|s| s.group == group).collect()
    }
}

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
    let mut app = App::new();

    loop {
        terminal.draw(|f| draw(f, &mut app)).map_err(|e| e.to_string())?;

        if !event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
            continue;
        }
        let ev = event::read().map_err(|e| e.to_string())?;
        let Event::Key(key) = ev else { continue; };
        if key.kind != KeyEventKind::Press {
            continue;
        }

        if let Screen::Message { .. } = &app.screen {
            match key.code {
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') => {
                    if let Some(next) = app.message_next.take() {
                        app.screen = *next;
                    } else {
                        app.screen = Screen::Areas;
                    }
                }
                _ => {}
            }
            continue;
        }

        match key.code {
            KeyCode::Char('q') if !matches!(app.screen, Screen::Prompt { .. }) => return Ok(()),
            KeyCode::Esc => {
                app.screen = Screen::Areas;
                app.status.clear();
            }
            KeyCode::Down => move_sel(&mut app, 1),
            KeyCode::Up => move_sel(&mut app, -1),
            KeyCode::Enter => {
                if handle_enter(&mut app)? {
                    return Ok(());
                }
            }
            KeyCode::Backspace => {
                if let Screen::Prompt { .. } = app.screen {
                    app.input.pop();
                }
            }
            KeyCode::Char(c) => {
                if let Screen::Prompt { setting_id } = app.screen {
                    if let Some(setting) = SETTINGS.iter().find(|s| s.id == setting_id) {
                        match setting.prompt {
                            Prompt::Text { .. } => app.input.push(c),
                            Prompt::Confirm { .. } => {
                                if c == 'y' || c == 'Y' { app.confirm_yes = true; }
                                if c == 'n' || c == 'N' { app.confirm_yes = false; }
                            }
                            Prompt::Select { .. } => {}
                        }
                    }
                }
            }
            KeyCode::Left | KeyCode::Right => {
                if let Screen::Prompt { setting_id } = app.screen {
                    if let Some(setting) = SETTINGS.iter().find(|s| s.id == setting_id) {
                        if matches!(setting.prompt, Prompt::Confirm { .. }) {
                            app.confirm_yes = !app.confirm_yes;
                        }
                    }
                }
                if matches!(app.screen, Screen::ConfirmApply) {
                    app.confirm_yes = !app.confirm_yes;
                }
            }
            _ => {}
        }
    }
}

fn move_sel(app: &mut App, delta: i32) {
    let len = current_list_len(app);
    if len == 0 { return; }
    let cur = app.list_idx as i32;
    let next = (cur + delta).clamp(0, len as i32 - 1) as usize;
    app.list_idx = next;
    if let Screen::Prompt { setting_id } = app.screen {
        if let Some(setting) = SETTINGS.iter().find(|s| s.id == setting_id) {
            if let Prompt::Select { .. } = setting.prompt {
                app.prompt_idx = app.list_idx;
            }
        }
    }
}

fn current_list_len(app: &App) -> usize {
    match &app.screen {
        Screen::Areas => app.areas.len(),
        Screen::Settings { group } => app.settings_for_group(*group).len() + 1, // + Back
        Screen::Prompt { setting_id } => {
            if let Some(setting) = SETTINGS.iter().find(|s| s.id == *setting_id) {
                match setting.prompt {
                    Prompt::Select { options, .. } => options.len(),
                    _ => 0,
                }
            } else { 0 }
        }
        Screen::Other => 2,
        Screen::RestoreBackup => {
            let n = app.settings_path.as_deref().map(|p| list_settings_backups(p).len()).unwrap_or(0);
            n + 1
        }
        Screen::Installer => 6, // 5 programs + back
        Screen::Remove => 7, // 6 features + back
        Screen::Summary | Screen::ConfirmApply | Screen::Message { .. } => 0,
    }
}

fn handle_enter(app: &mut App) -> Result<bool, String> {
    match app.screen.clone() {
        Screen::Areas => {
            match app.areas[app.area_idx].1 {
                SettingGroupOrSpecial::Group(g) => {
                    app.screen = Screen::Settings { group: g };
                    app.list_idx = 0;
                }
                SettingGroupOrSpecial::Installer => { app.screen = Screen::Installer; app.list_idx = 0; }
                SettingGroupOrSpecial::Other => { app.screen = Screen::Other; app.list_idx = 0; }
                SettingGroupOrSpecial::Remove => { app.screen = Screen::Remove; app.list_idx = 0; }
                SettingGroupOrSpecial::Done => {
                    app.screen = Screen::Summary;
                }
            }
        }
        Screen::Settings { group } => {
            let settings = app.settings_for_group(group);
            if app.list_idx >= settings.len() {
                app.screen = Screen::Areas;
            } else {
                let setting = settings[app.list_idx];
                app.screen = Screen::Prompt { setting_id: setting.id };
                app.list_idx = 0;
                app.prompt_idx = 0;
                app.input = app.answers.get(setting.id).map(|v| v.to_string_lossy()).unwrap_or_default();
                app.confirm_yes = match &setting.prompt {
                    Prompt::Confirm { initial_value, .. } => app.answers.get(setting.id).and_then(|v| v.as_bool()).unwrap_or(*initial_value),
                    _ => true,
                };
            }
        }
        Screen::Prompt { setting_id } => {
            let setting = SETTINGS.iter().find(|s| s.id == setting_id).unwrap();
            match &setting.prompt {
                Prompt::Select { options, .. } => {
                    let choice = options[app.prompt_idx.min(options.len()-1)].value;
                    if setting_id == "background" && choice == BACKGROUND_CUSTOM {
                        app.input.clear();
                        // reuse prompt as text by storing sentinel; simpler: set as custom text prompt state
                        app.answers.insert(setting_id.to_string(), SettingValue::Str(BACKGROUND_CUSTOM.to_string()));
                        app.status = "Type hex color like #1E1E2E and press Enter".to_string();
                        // convert to text-like input mode
                        app.screen = Screen::Prompt { setting_id }; // keep, but handle below via sentinel
                        // We'll handle sentinel in char/enter: if background==custom and input mode
                        app.input = "#".to_string();
                        // mark special
                        app.answers.insert("__bg_custom_input".to_string(), SettingValue::Bool(true));
                        return Ok(false);
                    }
                    if app.answers.get("__bg_custom_input") == Some(&SettingValue::Bool(true)) && setting_id == "background" {
                        let hex = normalize_hex(&app.input);
                        if !regex_like_hex(&hex) {
                            app.status = "Use a 6-digit hex color, e.g. #1E1E2E".to_string();
                            return Ok(false);
                        }
                        app.answers.remove("__bg_custom_input");
                        app.answers.insert(setting_id.to_string(), SettingValue::Str(hex));
                        app.status.clear();
                        app.screen = Screen::Settings { group: setting.group };
                        app.list_idx = 0;
                        return Ok(false);
                    }
                    app.answers.insert(setting_id.to_string(), SettingValue::Str(choice.to_string()));
                    app.screen = Screen::Settings { group: setting.group };
                    app.list_idx = 0;
                }
                Prompt::Text { .. } => {
                    if setting_id == "background" && app.answers.get("__bg_custom_input") == Some(&SettingValue::Bool(true)) {
                        let hex = normalize_hex(&app.input);
                        if !regex_like_hex(&hex) {
                            app.status = "Use a 6-digit hex color, e.g. #1E1E2E".to_string();
                            return Ok(false);
                        }
                        app.answers.remove("__bg_custom_input");
                        app.answers.insert(setting_id.to_string(), SettingValue::Str(hex));
                        app.status.clear();
                        app.screen = Screen::Settings { group: setting.group };
                        app.list_idx = 0;
                        return Ok(false);
                    }
                    app.answers.insert(setting_id.to_string(), SettingValue::Str(app.input.clone()));
                    app.screen = Screen::Settings { group: setting.group };
                    app.list_idx = 0;
                }
                Prompt::Confirm { .. } => {
                    app.answers.insert(setting_id.to_string(), SettingValue::Bool(app.confirm_yes));
                    app.screen = Screen::Settings { group: setting.group };
                    app.list_idx = 0;
                }
            }
        }
        Screen::Summary => { app.screen = Screen::ConfirmApply; app.confirm_yes = true; }
        Screen::ConfirmApply => {
            if app.confirm_yes {
                let options = ApplyOptions { dry_run: false, profile_index: None };
                match apply_answers(&app.answers, app.settings_path.as_deref(), &options) {
                    Ok(()) => {
                        app.message_next = None;
                        app.screen = Screen::Message {
                            title: "Success".to_string(),
                            body: "Configuration applied successfully.".to_string(),
                            is_error: false,
                        };
                    }
                    Err(e) => {
                        app.screen = Screen::Message { title: "Error".to_string(), body: e, is_error: true };
                    }
                }
            } else {
                app.screen = Screen::Areas;
            }
        }
        Screen::Other => {
            if app.list_idx == 0 { app.screen = Screen::RestoreBackup; app.list_idx = 0; }
            else { app.screen = Screen::Areas; }
        }
        Screen::RestoreBackup => {
            let backups = app.settings_path.as_deref().map(|p| list_settings_backups(p)).unwrap_or_default();
            if app.list_idx >= backups.len() { app.screen = Screen::Other; app.list_idx = 0; }
            else if let Some(sp) = &app.settings_path {
                match restore_settings_backup(sp, &backups[app.list_idx].path) {
                    Ok(safety) => {
                        app.screen = Screen::Message { title: "Restored".to_string(), body: format!("Backup restored. Safety backup: {}", safety), is_error: false };
                    }
                    Err(e) => { app.screen = Screen::Message { title: "Error".to_string(), body: e, is_error: true }; }
                }
            }
        }
        Screen::Installer => {
            app.screen = Screen::Message { title: "Installer".to_string(), body: "Winget installer is available via non-interactive flow in this build; full TUI installer wiring is pending.".to_string(), is_error: false };
        }
        Screen::Remove => {
            app.screen = Screen::Message { title: "Remove".to_string(), body: "Feature removal is available via PowerShell profile block removal; full TUI remove wiring is pending.".to_string(), is_error: false };
        }
        Screen::Message { .. } => {}
    }
    Ok(false)
}

fn regex_like_hex(s: &str) -> bool {
    let s = s.strip_prefix('#').unwrap_or(s);
    s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn draw(f: &mut ratatui::Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1), Constraint::Length(3)])
        .split(f.area());

    let title = Paragraph::new(Line::from(vec![
        Span::styled(" pimpt ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::raw("— Windows Terminal setup assistant"),
    ])).block(Block::default().borders(Borders::ALL));
    f.render_widget(title, chunks[0]);

    match &app.screen.clone() {
        Screen::Areas => {
            let items: Vec<ListItem> = app.areas.iter().map(|(l, _)| ListItem::new(*l)).collect();
            let (list, mut state) = list_state("Areas", items, app.area_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.area_idx = state.selected().unwrap_or(0);
            f.render_widget(help("↑/↓ select · Enter open · q quit"), chunks[2]);
        }
        Screen::Settings { group } => {
            let mut items: Vec<ListItem> = app.settings_for_group(*group).iter().map(|s| {
                let mark = if app.answers.contains_key(s.id) { "● " } else { "  " };
                ListItem::new(format!("{}{}", mark, s.label))
            }).collect();
            items.push(ListItem::new("Back"));
            let (list, mut state) = list_state(group.as_str(), items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("↑/↓ select · Enter edit · Esc back"), chunks[2]);
        }
        Screen::Prompt { setting_id } => {
            let setting = SETTINGS.iter().find(|s| s.id == *setting_id).unwrap();
            render_prompt(f, chunks[1], app, setting);
            f.render_widget(help("Enter confirm · Esc cancel · q quit (text prompts: type value)"), chunks[2]);
        }
        Screen::Summary => {
            let sections = build_summary_sections(&app.answers);
            let mut lines = Vec::new();
            for sec in sections {
                lines.push(Line::from(Span::styled(sec.group, Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))));
                for (k, v) in sec.rows { lines.push(Line::from(format!("  {}: {}", k, v))); }
                lines.push(Line::from(""));
            }
            if lines.is_empty() { lines.push(Line::from("No settings selected.")); }
            let p = Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title("Summary")).wrap(Wrap { trim: false });
            f.render_widget(p, chunks[1]);
            f.render_widget(help("Enter continue · Esc back"), chunks[2]);
        }
        Screen::ConfirmApply => {
            let msg = if app.confirm_yes { "Apply these settings? [Yes] /  No " } else { "Apply these settings?  Yes  / [No]" };
            let p = Paragraph::new(msg).block(Block::default().borders(Borders::ALL).title("Confirm"));
            f.render_widget(p, chunks[1]);
            f.render_widget(help("←/→ toggle · Enter confirm · Esc cancel"), chunks[2]);
        }
        Screen::Other => {
            let items = vec![ListItem::new("Restore settings backup"), ListItem::new("Back")];
            let (list, mut state) = list_state("Other", items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("Enter select · Esc back"), chunks[2]);
        }
        Screen::RestoreBackup => {
            let backups = app.settings_path.as_deref().map(|p| list_settings_backups(p)).unwrap_or_default();
            let mut items: Vec<ListItem> = backups.iter().map(|b| ListItem::new(format!("{} - {}", b.created_at, b.path))).collect();
            if items.is_empty() { items.push(ListItem::new("No backups found")); }
            items.push(ListItem::new("Back"));
            let (list, mut state) = list_state("Restore backup", items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("Enter restore · Esc back"), chunks[2]);
        }
        Screen::Installer | Screen::Remove => {
            let (title, items) = if matches!(app.screen, Screen::Installer) {
                ("Installer", vec!["Git","Python","Node.js","VS Code","Docker Desktop","Back"])
            } else {
                ("Remove", vec!["Terminal Icons","History Preview","Lazy Git","Cross-drive cd","Tree listing","PowerShell aliases","Back"])
            };
            let items: Vec<ListItem> = items.into_iter().map(ListItem::new).collect();
            let (list, mut state) = list_state(title, items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("Enter select · Esc back"), chunks[2]);
        }
        Screen::Message { title, body, is_error } => {
            let color = if *is_error { Color::Red } else { Color::Green };
            let p = Paragraph::new(body.clone()).style(Style::default().fg(color))
                .block(Block::default().borders(Borders::ALL).title(title.clone()))
                .wrap(Wrap { trim: false });
            f.render_widget(p, chunks[1]);
            f.render_widget(help("Enter/Esc continue"), chunks[2]);
        }
    }

    if !app.status.is_empty() {
        let area = centered_rect(60, 20, f.area());
        f.render_widget(Clear, area);
        f.render_widget(Paragraph::new(app.status.clone()).block(Block::default().borders(Borders::ALL).title("Note")), area);
    }
}

fn render_prompt(f: &mut ratatui::Frame, area: Rect, app: &mut App, setting: &crate::settings::SettingDefinition) {
    match &setting.prompt {
        Prompt::Select { message, options, .. } => {
            let items: Vec<ListItem> = options.iter().map(|o| ListItem::new(format!("{} — {}", o.label, o.hint))).collect();
            let (list, mut state) = list_state(message, items, app.prompt_idx);
            f.render_stateful_widget(list, area, &mut state);
            app.prompt_idx = state.selected().unwrap_or(0);
            app.list_idx = app.prompt_idx;
        }
        Prompt::Text { message, placeholder, .. } => {
            let body = if app.input.is_empty() { format!("{} (e.g. {})", message, placeholder) } else { app.input.clone() };
            let p = Paragraph::new(body).block(Block::default().borders(Borders::ALL).title(*message)).wrap(Wrap { trim: false });
            f.render_widget(p, area);
        }
        Prompt::Confirm { message, .. } => {
            let msg = if app.confirm_yes { format!("{}: [Yes] /  No ", message) } else { format!("{}:  Yes  / [No]", message) };
            let p = Paragraph::new(msg).block(Block::default().borders(Borders::ALL).title("Confirm"));
            f.render_widget(p, area);
        }
    }
}

fn list_state<'a>(title: &'a str, items: Vec<ListItem<'a>>, selected: usize) -> (List<'a>, ListState) {
    let mut state = ListState::default();
    if !items.is_empty() { state.select(Some(selected.min(items.len() - 1))); }
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
        .highlight_symbol("> ");
    (list, state)
}

fn help(text: &str) -> Paragraph<'_> {
    Paragraph::new(text).style(Style::default().fg(Color::DarkGray)).block(Block::default().borders(Borders::ALL))
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default().direction(Direction::Vertical)
        .constraints([Constraint::Percentage((100 - percent_y) / 2), Constraint::Percentage(percent_y), Constraint::Percentage((100 - percent_y) / 2)]).split(r);
    Layout::default().direction(Direction::Horizontal)
        .constraints([Constraint::Percentage((100 - percent_x) / 2), Constraint::Percentage(percent_x), Constraint::Percentage((100 - percent_x) / 2)]).split(popup_layout[1])[1]
}
