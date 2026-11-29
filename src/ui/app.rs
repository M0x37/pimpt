use std::collections::HashMap;
use std::io::{self, Stdout};
use std::process::Command;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Terminal;

use crate::fonts::{can_install_font, install_font, is_font_installed};
use crate::installer::{apply_answers, read_configured_answers, ApplyOptions};
use crate::powershell::remove_powershell_profile_blocks;
use crate::settings::{
    normalize_hex, Prompt, SettingGroup, SettingValue, BACKGROUND_CUSTOM, SETTINGS,
};
use crate::summary::build_summary_sections;
use crate::wtsettings::{find_settings_path, list_settings_backups, restore_settings_backup};

pub type Tui = Terminal<CrosstermBackend<Stdout>>;

#[derive(Clone)]
enum Screen {
    Areas,
    Settings {
        group: SettingGroup,
    },
    Prompt {
        setting_id: &'static str,
    },
    FontInstallConfirm {
        font_family: String,
        setting_id: &'static str,
    },
    Summary,
    ConfirmApply,
    Other,
    RestoreBackup,
    ConfirmRestore {
        backup_path: String,
        backup_label: String,
    },
    Installer,
    Remove,
    Message {
        title: String,
        body: String,
        is_error: bool,
    },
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
    bg_custom_input: bool,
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
                (
                    "Appearance",
                    SettingGroupOrSpecial::Group(SettingGroup::Appearance),
                ),
                ("Colors", SettingGroupOrSpecial::Group(SettingGroup::Colors)),
                (
                    "Window & tabs",
                    SettingGroupOrSpecial::Group(SettingGroup::WindowTabs),
                ),
                (
                    "Profile",
                    SettingGroupOrSpecial::Group(SettingGroup::Profile),
                ),
                (
                    "Behavior",
                    SettingGroupOrSpecial::Group(SettingGroup::Behavior),
                ),
                (
                    "Features",
                    SettingGroupOrSpecial::Group(SettingGroup::Features),
                ),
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
            bg_custom_input: false,
        }
    }

    fn settings_for_group(
        &self,
        group: SettingGroup,
    ) -> Vec<&'static crate::settings::SettingDefinition> {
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

struct TerminalGuard {
    terminal: Tui,
}

impl TerminalGuard {
    fn enter() -> Result<Self, String> {
        Ok(Self {
            terminal: init_terminal().map_err(|e| e.to_string())?,
        })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = restore_terminal(&mut self.terminal);
    }
}

pub fn run_tui() -> Result<(), String> {
    let mut guard = TerminalGuard::enter()?;
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_app(&mut guard.terminal)
    }));
    match res {
        Ok(r) => r,
        Err(panic) => {
            drop(guard);
            std::panic::resume_unwind(panic);
        }
    }
}

fn run_app(terminal: &mut Tui) -> Result<(), String> {
    let mut app = App::new();

    loop {
        terminal
            .draw(|f| draw(f, &mut app))
            .map_err(|e| e.to_string())?;

        if !event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
            continue;
        }
        let ev = event::read().map_err(|e| e.to_string())?;
        let Event::Key(key) = ev else {
            continue;
        };
        if matches!(key.kind, KeyEventKind::Release) {
            continue;
        }

        if key
            .modifiers
            .contains(crossterm::event::KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
        {
            return Ok(());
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
            KeyCode::Char('Q') if !matches!(app.screen, Screen::Prompt { .. }) => return Ok(()),
            KeyCode::Esc => {
                match &app.screen {
                    Screen::ConfirmRestore { .. } => app.screen = Screen::RestoreBackup,
                    Screen::Settings { .. }
                    | Screen::Other
                    | Screen::RestoreBackup
                    | Screen::Installer
                    | Screen::Remove
                    | Screen::Summary
                    | Screen::ConfirmApply => {
                        app.screen = Screen::Areas;
                    }
                    Screen::Prompt { setting_id } => {
                        if let Some(setting) = SETTINGS.iter().find(|s| s.id == *setting_id) {
                            app.screen = Screen::Settings {
                                group: setting.group,
                            };
                        } else {
                            app.screen = Screen::Areas;
                        }
                    }
                    Screen::FontInstallConfirm { setting_id, .. } => {
                        app.screen = Screen::Prompt { setting_id };
                    }
                    Screen::Areas | Screen::Message { .. } => {}
                }
                app.status.clear();
            }
            KeyCode::Down | KeyCode::Char('j') if !matches!(app.screen, Screen::Prompt { setting_id } if matches!(SETTINGS.iter().find(|s| s.id == setting_id).map(|s| &s.prompt), Some(Prompt::Text { .. })) || (setting_id == "background" && app.bg_custom_input)) => {
                move_sel(&mut app, 1)
            }
            KeyCode::Up | KeyCode::Char('k') if !matches!(app.screen, Screen::Prompt { setting_id } if matches!(SETTINGS.iter().find(|s| s.id == setting_id).map(|s| &s.prompt), Some(Prompt::Text { .. })) || (setting_id == "background" && app.bg_custom_input)) => {
                move_sel(&mut app, -1)
            }
            KeyCode::Home => {
                app.list_idx = 0;
                app.prompt_idx = 0;
                if matches!(app.screen, Screen::Areas) {
                    app.area_idx = 0;
                }
            }
            KeyCode::End => {
                let len = current_list_len(&app);
                if len > 0 {
                    app.list_idx = len - 1;
                    app.prompt_idx = app.list_idx;
                    if matches!(app.screen, Screen::Areas) {
                        app.area_idx = app.list_idx;
                    }
                }
            }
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
            KeyCode::Char('r') | KeyCode::Char('R')
                if matches!(app.screen, Screen::Settings { .. }) =>
            {
                if let Screen::Settings { group } = app.screen {
                    let settings = app.settings_for_group(group);
                    if app.list_idx < settings.len() {
                        let setting = settings[app.list_idx];
                        if app.answers.remove(setting.id).is_some() {
                            app.status = format!("Reset {}", setting.label);
                        } else {
                            app.status = format!("{} is already at default", setting.label);
                        }
                    }
                }
            }
            KeyCode::Char(c) => match &app.screen {
                Screen::Prompt { setting_id } => {
                    if let Some(setting) = SETTINGS.iter().find(|s| s.id == *setting_id) {
                        let is_text = matches!(setting.prompt, Prompt::Text { .. })
                            || (setting.id == "background" && app.bg_custom_input);
                        match setting.prompt {
                            Prompt::Confirm { .. } => {
                                if c == 'y' || c == 'Y' {
                                    app.confirm_yes = true;
                                }
                                if c == 'n' || c == 'N' {
                                    app.confirm_yes = false;
                                }
                            }
                            _ if is_text => app.input.push(c),
                            _ => {}
                        }
                    }
                }
                Screen::FontInstallConfirm { .. }
                | Screen::ConfirmApply
                | Screen::ConfirmRestore { .. } => {
                    if c == 'y' || c == 'Y' {
                        app.confirm_yes = true;
                    }
                    if c == 'n' || c == 'N' {
                        app.confirm_yes = false;
                    }
                }
                _ => {}
            },
            KeyCode::Left | KeyCode::Right => {
                if let Screen::Prompt { setting_id } = app.screen {
                    if let Some(setting) = SETTINGS.iter().find(|s| s.id == setting_id) {
                        if matches!(setting.prompt, Prompt::Confirm { .. }) {
                            app.confirm_yes = !app.confirm_yes;
                        }
                    }
                }
                if matches!(
                    app.screen,
                    Screen::ConfirmApply
                        | Screen::ConfirmRestore { .. }
                        | Screen::FontInstallConfirm { .. }
                ) {
                    app.confirm_yes = !app.confirm_yes;
                }
            }
            _ => {}
        }
    }
}

fn move_sel(app: &mut App, delta: i32) {
    let len = current_list_len(app);
    if len == 0 {
        return;
    }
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
        Screen::Settings { group } => app.settings_for_group(*group).len() + 1, // settings + Back
        Screen::Prompt { setting_id } => {
            if app.bg_custom_input && *setting_id == "background" {
                return 0;
            }
            if let Some(setting) = SETTINGS.iter().find(|s| s.id == *setting_id) {
                match setting.prompt {
                    Prompt::Select { options, .. } => options.len(),
                    _ => 0,
                }
            } else {
                0
            }
        }
        Screen::Other => 2,
        Screen::RestoreBackup => {
            let n = app
                .settings_path
                .as_deref()
                .map(list_settings_backups)
                .map(|v| v.len())
                .unwrap_or(0);
            n + 1
        }
        Screen::Installer => 6,
        Screen::Remove => 7,
        Screen::Summary
        | Screen::ConfirmApply
        | Screen::ConfirmRestore { .. }
        | Screen::FontInstallConfirm { .. }
        | Screen::Message { .. } => 0,
    }
}

fn handle_enter(app: &mut App) -> Result<bool, String> {
    match app.screen.clone() {
        Screen::Areas => match app.areas[app.area_idx].1 {
            SettingGroupOrSpecial::Group(g) => {
                app.screen = Screen::Settings { group: g };
                app.list_idx = 0;
            }
            SettingGroupOrSpecial::Installer => {
                app.screen = Screen::Installer;
                app.list_idx = 0;
            }
            SettingGroupOrSpecial::Other => {
                app.screen = Screen::Other;
                app.list_idx = 0;
            }
            SettingGroupOrSpecial::Remove => {
                app.screen = Screen::Remove;
                app.list_idx = 0;
            }
            SettingGroupOrSpecial::Done => {
                app.screen = Screen::Summary;
            }
        },
        Screen::Settings { group } => {
            let settings = app.settings_for_group(group);
            if app.list_idx >= settings.len() {
                app.screen = Screen::Areas;
            } else {
                let setting = settings[app.list_idx];
                app.screen = Screen::Prompt {
                    setting_id: setting.id,
                };
                app.list_idx = 0;
                app.prompt_idx = 0;
                app.bg_custom_input = false;
                app.input = app
                    .answers
                    .get(setting.id)
                    .map(|v| v.to_string_lossy())
                    .unwrap_or_default();
                app.confirm_yes = match &setting.prompt {
                    Prompt::Confirm { initial_value, .. } => app
                        .answers
                        .get(setting.id)
                        .and_then(|v| v.as_bool())
                        .unwrap_or(*initial_value),
                    _ => true,
                };
                if let Prompt::Select { options, .. } = setting.prompt {
                    if let Some(cur) = app.answers.get(setting.id).and_then(|v| v.as_str()) {
                        if let Some(i) = options.iter().position(|o| o.value == cur) {
                            app.prompt_idx = i;
                            app.list_idx = i;
                        }
                    }
                }
            }
        }
        Screen::Prompt { setting_id } => {
            let setting = SETTINGS.iter().find(|s| s.id == setting_id).unwrap();
            match &setting.prompt {
                Prompt::Select { options, .. } => {
                    if app.bg_custom_input && setting_id == "background" {
                        let hex = normalize_hex(&app.input);
                        if !regex_like_hex(&hex) {
                            app.status = "Use a 6-digit hex color, e.g. #1E1E2E".to_string();
                            return Ok(false);
                        }
                        app.bg_custom_input = false;
                        app.answers
                            .insert(setting_id.to_string(), SettingValue::Str(hex));
                        app.status.clear();
                        app.screen = Screen::Settings {
                            group: setting.group,
                        };
                        app.list_idx = 0;
                        return Ok(false);
                    }
                    let choice = options[app.prompt_idx.min(options.len() - 1)]
                        .value
                        .to_string();
                    if setting_id == "background" && choice == BACKGROUND_CUSTOM {
                        app.bg_custom_input = true;
                        app.input = "#".to_string();
                        app.status = "Type hex color like #1E1E2E and press Enter".to_string();
                        return Ok(false);
                    }
                    if setting_id == "fontFace" && choice != "keep" && !is_font_installed(&choice) {
                        if !can_install_font(&choice) {
                            app.status = format!("{} is not installed and cannot be installed automatically. Choose another font.", choice);
                            return Ok(false);
                        }
                        app.screen = Screen::FontInstallConfirm {
                            font_family: choice,
                            setting_id,
                        };
                        app.confirm_yes = true;
                        return Ok(false);
                    }
                    app.answers
                        .insert(setting_id.to_string(), SettingValue::Str(choice));
                    if setting_id == "terminalIcons" {
                        // handled in confirm prompt path normally; select not used
                    }
                    app.screen = Screen::Settings {
                        group: setting.group,
                    };
                    app.list_idx = 0;
                }
                Prompt::Text { validate, .. } => {
                    let value = app.input.clone();
                    if let Some(vf) = validate {
                        if let Some(err) = vf(&value) {
                            app.status = err;
                            return Ok(false);
                        }
                    }
                    let stored = if setting_id == "startingDirectory" {
                        let trimmed = value.trim().to_string();
                        trimmed
                    } else {
                        value
                    };
                    app.answers
                        .insert(setting_id.to_string(), SettingValue::Str(stored));
                    app.status.clear();
                    app.screen = Screen::Settings {
                        group: setting.group,
                    };
                    app.list_idx = 0;
                }
                Prompt::Confirm { .. } => {
                    app.answers
                        .insert(setting_id.to_string(), SettingValue::Bool(app.confirm_yes));
                    if setting_id == "terminalIcons" && app.confirm_yes {
                        app.answers.insert(
                            "fontFace".to_string(),
                            SettingValue::Str(crate::fonts::NERD_FONT_FAMILY.to_string()),
                        );
                    }
                    app.screen = Screen::Settings {
                        group: setting.group,
                    };
                    app.list_idx = 0;
                }
            }
        }
        Screen::FontInstallConfirm {
            font_family,
            setting_id,
        } => {
            let setting = SETTINGS.iter().find(|s| s.id == setting_id).unwrap();
            if app.confirm_yes {
                match install_font(&font_family) {
                    Ok(()) => {
                        app.answers.insert(
                            setting_id.to_string(),
                            SettingValue::Str(font_family.clone()),
                        );
                        app.status = format!(
                            "{} installed. Restart Windows Terminal to use it.",
                            font_family
                        );
                        app.screen = Screen::Settings {
                            group: setting.group,
                        };
                        app.list_idx = 0;
                    }
                    Err(e) => {
                        app.status = format!("Could not install {}: {}", font_family, e);
                        app.screen = Screen::Prompt { setting_id };
                    }
                }
            } else {
                app.screen = Screen::Prompt { setting_id };
            }
        }
        Screen::Summary => {
            app.screen = Screen::ConfirmApply;
            app.confirm_yes = true;
        }
        Screen::ConfirmApply => {
            if app.confirm_yes {
                let options = ApplyOptions {
                    dry_run: false,
                    profile_index: None,
                };
                match apply_answers(&app.answers, app.settings_path.as_deref(), &options) {
                    Ok(()) => {
                        maybe_open_new_tab(&app.answers);
                        app.screen = Screen::Message {
                            title: "Success".to_string(),
                            body: "Configuration applied successfully.".to_string(),
                            is_error: false,
                        };
                    }
                    Err(e) => {
                        app.screen = Screen::Message {
                            title: "Error".to_string(),
                            body: e,
                            is_error: true,
                        };
                    }
                }
            } else {
                app.screen = Screen::Areas;
            }
        }
        Screen::Other => {
            if app.list_idx == 0 {
                app.screen = Screen::RestoreBackup;
                app.list_idx = 0;
            } else {
                app.screen = Screen::Areas;
            }
        }
        Screen::RestoreBackup => {
            let backups = app
                .settings_path
                .as_deref()
                .map(list_settings_backups)
                .unwrap_or_default();
            if app.list_idx >= backups.len() {
                app.screen = Screen::Other;
                app.list_idx = 0;
            } else {
                let b = &backups[app.list_idx];
                app.confirm_yes = false;
                app.screen = Screen::ConfirmRestore {
                    backup_path: b.path.clone(),
                    backup_label: b.created_at.to_string(),
                };
            }
        }
        Screen::ConfirmRestore {
            backup_path,
            backup_label: _,
        } => {
            if app.confirm_yes {
                if let Some(sp) = &app.settings_path {
                    match restore_settings_backup(sp, &backup_path) {
                        Ok(safety) => {
                            app.screen = Screen::Message {
                                title: "Restored".to_string(),
                                body: format!("Backup restored. Safety backup: {}", safety),
                                is_error: false,
                            };
                        }
                        Err(e) => {
                            app.screen = Screen::Message {
                                title: "Error".to_string(),
                                body: e,
                                is_error: true,
                            };
                        }
                    }
                }
            } else {
                app.screen = Screen::RestoreBackup;
            }
        }
        Screen::Installer => {
            let programs = installer_programs();
            if app.list_idx >= programs.len() {
                app.screen = Screen::Areas;
            } else {
                let (label, winget_id) = programs[app.list_idx];
                if !is_winget_available() {
                    app.screen = Screen::Message {
                        title: "Installer".to_string(),
                        body: "winget is not available on this system. Install App Installer to use this feature.".to_string(),
                        is_error: true,
                    };
                } else {
                    let result = Command::new("winget.exe")
                        .args([
                            "install",
                            "--accept-package-agreements",
                            "--accept-source-agreements",
                            "--silent",
                            winget_id,
                        ])
                        .output();
                    match result {
                        Ok(out) if out.status.success() => {
                            app.screen = Screen::Message {
                                title: "Installer".to_string(),
                                body: format!("{} installed successfully.", label),
                                is_error: false,
                            };
                        }
                        Ok(out) => {
                            let text = format!(
                                "{}{}",
                                String::from_utf8_lossy(&out.stdout),
                                String::from_utf8_lossy(&out.stderr)
                            );
                            if text.to_lowercase().contains("already installed")
                                || text.to_lowercase().contains("no newer package")
                                || text.to_lowercase().contains("no available upgrade")
                            {
                                app.screen = Screen::Message {
                                    title: "Installer".to_string(),
                                    body: format!("{} is already installed.", label),
                                    is_error: false,
                                };
                            } else {
                                app.screen = Screen::Message {
                                    title: "Installer".to_string(),
                                    body: format!("Failed to install {}: {}", label, text.trim()),
                                    is_error: true,
                                };
                            }
                        }
                        Err(e) => {
                            app.screen = Screen::Message {
                                title: "Installer".to_string(),
                                body: format!("Failed to install {}: {}", label, e),
                                is_error: true,
                            };
                        }
                    }
                }
            }
        }
        Screen::Remove => {
            let features = removable_features();
            if app.list_idx >= features.len() {
                app.screen = Screen::Areas;
            } else {
                let (id, label, blocks) = features[app.list_idx];
                match remove_powershell_profile_blocks(blocks) {
                    Ok(true) => {
                        app.answers.remove(id);
                        app.screen = Screen::Message {
                            title: "Remove".to_string(),
                            body: format!("Removed {}.", label),
                            is_error: false,
                        };
                    }
                    Ok(false) => {
                        app.screen = Screen::Message {
                            title: "Remove".to_string(),
                            body: format!("{} was not found in the PowerShell profile.", label),
                            is_error: false,
                        };
                    }
                    Err(e) => {
                        app.screen = Screen::Message {
                            title: "Remove".to_string(),
                            body: format!("Could not remove {}: {}", label, e),
                            is_error: true,
                        };
                    }
                }
            }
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
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(f.area());

    let modified = app.answers.len();
    let title = Paragraph::new(Line::from(vec![
        Span::styled(
            "  ✦ PIMPT  ",
            Style::default()
                .fg(Color::Rgb(20, 20, 30))
                .bg(Color::Rgb(120, 220, 255))
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            "Windows Terminal, beautifully configured",
            Style::default().fg(Color::Rgb(220, 235, 255)),
        ),
        Span::raw("   "),
        Span::styled("◆ ", Style::default().fg(Color::Rgb(120, 220, 255))),
        Span::styled(
            format!("{} customized", modified),
            Style::default().fg(Color::Rgb(160, 170, 190)),
        ),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Rgb(80, 140, 180))),
    );
    f.render_widget(title, chunks[0]);

    match &app.screen.clone() {
        Screen::Areas => {
            let items: Vec<ListItem> = app
                .areas
                .iter()
                .enumerate()
                .map(|(i, (label, kind))| {
                    let hint = match kind {
                        SettingGroupOrSpecial::Group(_) => "Configure settings",
                        SettingGroupOrSpecial::Installer => "Install programs via winget",
                        SettingGroupOrSpecial::Other => "Backups and recovery",
                        SettingGroupOrSpecial::Remove => "Remove PowerShell features",
                        SettingGroupOrSpecial::Done => "Review and apply",
                    };
                    let style = if i == app.list_idx {
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::White)
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{:<16}", label), style),
                        Span::styled(format!("  {}", hint), Style::default().fg(Color::DarkGray)),
                    ]))
                })
                .collect();
            let (list, mut state) = list_state("pimpt — choose an area", items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(app.list_idx);
            app.area_idx = app.list_idx;
            f.render_widget(
                help("↑/↓ navigate · Enter open · q quit · make it yours"),
                chunks[2],
            );
        }
        Screen::Settings { group } => {
            let settings = app.settings_for_group(*group);
            let mut items: Vec<ListItem> = Vec::new();
            for s in &settings {
                let selected = app.answers.get(s.id);
                let value = selected
                    .map(|v| (s.summarize)(v))
                    .unwrap_or_else(|| "default".to_string());
                let (marker, marker_style, value_style) = if selected.is_some() {
                    (
                        "?",
                        Style::default().fg(Color::Rgb(120, 220, 255)),
                        Style::default()
                            .fg(Color::Rgb(180, 230, 255))
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    (
                        "?",
                        Style::default().fg(Color::Rgb(90, 100, 120)),
                        Style::default().fg(Color::Rgb(120, 130, 150)),
                    )
                };
                items.push(ListItem::new(Line::from(vec![
                    Span::styled(format!(" {}  ", marker), marker_style),
                    Span::styled(
                        format!("{:<28}", s.label),
                        Style::default().fg(Color::Rgb(235, 240, 245)),
                    ),
                    Span::styled(value, value_style),
                ])));
            }
            items.push(ListItem::new(Line::from(vec![
                Span::styled(" ?  ", Style::default().fg(Color::Rgb(120, 130, 150))),
                Span::styled(
                    "Back to areas",
                    Style::default().fg(Color::Rgb(150, 160, 175)),
                ),
            ])));

            let title = format!("{}  ?  {} settings", group.as_str(), settings.len());
            let (list, mut state) = list_state(&title, items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);

            let detail = if app.list_idx < settings.len() {
                let s = settings[app.list_idx];
                let cur = app
                    .answers
                    .get(s.id)
                    .map(|v| (s.summarize)(v))
                    .unwrap_or_else(|| "default".to_string());
                format!(
                    "{}  ?  {}  ?  Enter edit  ?  r reset  ?  Esc back",
                    s.label, cur
                )
            } else {
                "Enter to go back  ?  Esc areas".to_string()
            };
            f.render_widget(help(&detail), chunks[2]);
        }
        Screen::Prompt { setting_id } => {
            let setting = SETTINGS.iter().find(|s| s.id == *setting_id).unwrap();
            render_prompt(f, chunks[1], app, setting);
            f.render_widget(
                help("Enter confirm · Esc cancel · q quit (text prompts: type value)"),
                chunks[2],
            );
        }
        Screen::Summary => {
            let sections = build_summary_sections(&app.answers);
            let mut lines = Vec::new();
            for sec in sections {
                lines.push(Line::from(Span::styled(
                    sec.group,
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )));
                for (k, v) in sec.rows {
                    lines.push(Line::from(format!("  {}: {}", k, v)));
                }
                lines.push(Line::from(""));
            }
            if lines.is_empty() {
                lines.push(Line::from("No settings selected."));
            }
            let p = Paragraph::new(lines)
                .block(Block::default().borders(Borders::ALL).title("Summary"))
                .wrap(Wrap { trim: false });
            f.render_widget(p, chunks[1]);
            f.render_widget(help("Enter continue · Esc back"), chunks[2]);
        }
        Screen::ConfirmApply => {
            let lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "Apply these settings to Windows Terminal?",
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        if app.confirm_yes {
                            " [ Yes ] "
                        } else {
                            "   Yes   "
                        },
                        if app.confirm_yes {
                            Style::default()
                                .fg(Color::Black)
                                .bg(Color::Green)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                    Span::raw("   "),
                    Span::styled(
                        if !app.confirm_yes {
                            " [ No ] "
                        } else {
                            "   No   "
                        },
                        if !app.confirm_yes {
                            Style::default()
                                .fg(Color::Black)
                                .bg(Color::Red)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    "A backup is created before writing settings.json.",
                    Style::default().fg(Color::DarkGray),
                )),
            ];
            let p = Paragraph::new(lines)
                .alignment(ratatui::layout::Alignment::Center)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Yellow))
                        .title(" Confirm "),
                );
            f.render_widget(p, chunks[1]);
            f.render_widget(
                help("←/→ or y/n toggle · Enter confirm · Esc cancel"),
                chunks[2],
            );
        }
        Screen::Other => {
            let items = vec![
                ListItem::new("Restore settings backup"),
                ListItem::new("Back"),
            ];
            let (list, mut state) = list_state("Other", items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("Enter select · Esc back"), chunks[2]);
        }
        Screen::RestoreBackup => {
            let backups = app
                .settings_path
                .as_deref()
                .map(list_settings_backups)
                .unwrap_or_default();
            let mut items: Vec<ListItem> = backups
                .iter()
                .map(|b| ListItem::new(format!("{} - {}", b.created_at, b.path)))
                .collect();
            if items.is_empty() {
                items.push(ListItem::new("No backups found"));
            }
            items.push(ListItem::new("Back"));
            let (list, mut state) = list_state("Restore backup", items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("Enter restore · Esc back"), chunks[2]);
        }
        Screen::Installer | Screen::Remove => {
            let (title, items) = if matches!(app.screen, Screen::Installer) {
                (
                    "Installer",
                    vec![
                        "Git",
                        "Python",
                        "Node.js",
                        "VS Code",
                        "Docker Desktop",
                        "Back",
                    ],
                )
            } else {
                (
                    "Remove",
                    vec![
                        "Terminal Icons",
                        "History Preview",
                        "Lazy Git",
                        "Cross-drive cd",
                        "Tree listing",
                        "PowerShell aliases",
                        "Back",
                    ],
                )
            };
            let items: Vec<ListItem> = items.into_iter().map(ListItem::new).collect();
            let (list, mut state) = list_state(title, items, app.list_idx);
            f.render_stateful_widget(list, chunks[1], &mut state);
            app.list_idx = state.selected().unwrap_or(0);
            f.render_widget(help("Enter select · Esc back"), chunks[2]);
        }
        Screen::FontInstallConfirm { font_family, .. } => {
            let msg = if app.confirm_yes {
                format!(
                    "{} is not installed. Install it now? [Yes] /  No ",
                    font_family
                )
            } else {
                format!(
                    "{} is not installed. Install it now?  Yes  / [No]",
                    font_family
                )
            };
            let p = Paragraph::new(msg)
                .block(Block::default().borders(Borders::ALL).title("Install font"));
            f.render_widget(p, chunks[1]);
            f.render_widget(
                help("?/? or y/n toggle ? Enter confirm ? Esc back"),
                chunks[2],
            );
        }
        Screen::ConfirmRestore { backup_label, .. } => {
            let lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "Restore this settings backup?",
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    backup_label.clone(),
                    Style::default().fg(Color::DarkGray),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        if app.confirm_yes {
                            " [ Yes ] "
                        } else {
                            "   Yes   "
                        },
                        if app.confirm_yes {
                            Style::default()
                                .fg(Color::Black)
                                .bg(Color::Green)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                    Span::raw("   "),
                    Span::styled(
                        if !app.confirm_yes {
                            " [ No ] "
                        } else {
                            "   No   "
                        },
                        if !app.confirm_yes {
                            Style::default()
                                .fg(Color::Black)
                                .bg(Color::Red)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                ]),
            ];
            let p = Paragraph::new(lines)
                .alignment(ratatui::layout::Alignment::Center)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Yellow))
                        .title(" Confirm restore "),
                );
            f.render_widget(p, chunks[1]);
            f.render_widget(
                help("?/? or y/n toggle ? Enter confirm ? Esc cancel"),
                chunks[2],
            );
        }
        Screen::Message {
            title,
            body,
            is_error,
        } => {
            let color = if *is_error { Color::Red } else { Color::Green };
            let p = Paragraph::new(body.clone())
                .style(Style::default().fg(color))
                .block(Block::default().borders(Borders::ALL).title(title.clone()))
                .wrap(Wrap { trim: false });
            f.render_widget(p, chunks[1]);
            f.render_widget(help("Enter/Esc continue"), chunks[2]);
        }
    }

    if !app.status.is_empty() {
        let area = centered_rect(60, 20, f.area());
        f.render_widget(Clear, area);
        f.render_widget(
            Paragraph::new(app.status.clone())
                .block(Block::default().borders(Borders::ALL).title("Note")),
            area,
        );
    }
}

fn render_prompt(
    f: &mut ratatui::Frame,
    area: Rect,
    app: &mut App,
    setting: &crate::settings::SettingDefinition,
) {
    match &setting.prompt {
        Prompt::Select {
            message, options, ..
        } => {
            let items: Vec<ListItem> = options
                .iter()
                .map(|o| ListItem::new(format!("{} — {}", o.label, o.hint)))
                .collect();
            let (list, mut state) = list_state(message, items, app.prompt_idx);
            f.render_stateful_widget(list, area, &mut state);
            app.prompt_idx = state.selected().unwrap_or(0);
            app.list_idx = app.prompt_idx;
        }
        Prompt::Text {
            message,
            placeholder,
            ..
        } => {
            let body = if app.input.is_empty() {
                format!("{} (e.g. {})", message, placeholder)
            } else {
                app.input.clone()
            };
            let p = Paragraph::new(body)
                .block(Block::default().borders(Borders::ALL).title(*message))
                .wrap(Wrap { trim: false });
            f.render_widget(p, area);
        }
        Prompt::Confirm { message, .. } => {
            let msg = if app.confirm_yes {
                format!("{}: [Yes] /  No ", message)
            } else {
                format!("{}:  Yes  / [No]", message)
            };
            let p =
                Paragraph::new(msg).block(Block::default().borders(Borders::ALL).title("Confirm"));
            f.render_widget(p, area);
        }
    }
}

fn list_state<'a>(
    title: &'a str,
    items: Vec<ListItem<'a>>,
    selected: usize,
) -> (List<'a>, ListState) {
    let mut state = ListState::default();
    if !items.is_empty() {
        state.select(Some(selected.min(items.len() - 1)));
    }
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Rgb(70, 90, 120)))
                .title(Line::from(vec![
                    Span::styled(" ╭─ ", Style::default().fg(Color::Rgb(120, 220, 255))),
                    Span::styled(
                        title,
                        Style::default()
                            .fg(Color::Rgb(180, 230, 255))
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" ─╮ ", Style::default().fg(Color::Rgb(120, 220, 255))),
                ])),
        )
        .highlight_style(
            Style::default()
                .fg(Color::Rgb(15, 20, 30))
                .bg(Color::Rgb(120, 220, 255))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("  ▸ ");
    (list, state)
}

fn help(text: &str) -> Paragraph<'_> {
    Paragraph::new(Line::from(vec![
        Span::styled(
            "  keys  ",
            Style::default()
                .fg(Color::Rgb(20, 20, 30))
                .bg(Color::Rgb(120, 220, 255))
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(text, Style::default().fg(Color::Rgb(170, 185, 205))),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Rgb(70, 90, 120))),
    )
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn installer_programs() -> [(&'static str, &'static str); 5] {
    [
        ("Git", "Git.Git"),
        ("Python", "Python.Python.3"),
        ("Node.js", "OpenJS.NodeJS"),
        ("Visual Studio Code", "Microsoft.VisualStudioCode"),
        ("Docker Desktop", "Docker.DockerDesktop"),
    ]
}

fn removable_features() -> [(&'static str, &'static str, &'static [&'static str]); 6] {
    [
        (
            "terminalIcons",
            "PowerShell file icons",
            &["terminal icons"],
        ),
        (
            "historyPreview",
            "Command history preview",
            &["command history preview"],
        ),
        ("lazyGit", "Lazy Git (lg)", &["lazy git"]),
        (
            "crossDriveCd",
            "Smart cd (zoxide-style)",
            &["cross-drive cd v3", "cross-drive cd v2", "cross-drive cd"],
        ),
        (
            "treeListing",
            "Tree-style ls",
            &["tree-style ls v2", "tree-style ls"],
        ),
        (
            "powershellAliases",
            "PowerShell aliases",
            &["powershell aliases"],
        ),
    ]
}

fn is_winget_available() -> bool {
    Command::new("winget.exe")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn maybe_open_new_tab(answers: &HashMap<String, SettingValue>) {
    let font_selected = answers
        .get("fontFace")
        .map(|v| v.to_string_lossy())
        .map(|s| s != "keep")
        .unwrap_or(false);
    let ps_feature = [
        "terminalIcons",
        "historyPreview",
        "lazyGit",
        "crossDriveCd",
        "treeListing",
        "powershellAliases",
        "hidePowerShellBanner",
    ]
    .iter()
    .any(|k| answers.get(*k) == Some(&SettingValue::Bool(true)));
    if !(font_selected || ps_feature) {
        return;
    }
    if std::env::var_os("WT_SESSION").is_none() {
        return;
    }
    let _ = Command::new("wt.exe")
        .args(["-w", "0", "new-tab"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
