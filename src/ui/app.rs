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
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap,
};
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

fn theme() -> Theme {
    Theme::default()
}

#[derive(Clone, Copy)]
struct Theme {
    accent: Color,
    accent_soft: Color,
    accent_dim: Color,
    text: Color,
    muted: Color,
    dim: Color,
    ok: Color,
    warn: Color,
    err: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: Color::Rgb(122, 162, 247),
            accent_soft: Color::Rgb(125, 207, 255),
            accent_dim: Color::Rgb(61, 89, 161),
            text: Color::Rgb(192, 202, 245),
            muted: Color::Rgb(122, 132, 170),
            dim: Color::Rgb(86, 95, 137),
            ok: Color::Rgb(158, 206, 106),
            warn: Color::Rgb(224, 175, 104),
            err: Color::Rgb(247, 118, 142),
        }
    }
}

fn panel_block<'a>(title: &'a str, t: Theme) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.accent_dim))
        .title(Line::from(vec![
            Span::styled(" ", Style::default().fg(t.accent)),
            Span::styled(
                title,
                Style::default()
                    .fg(t.accent_soft)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" ", Style::default().fg(t.accent)),
        ]))
        .padding(Padding::horizontal(1))
}

fn draw(f: &mut ratatui::Frame, app: &mut App) {
    let t = theme();
    let area = f.area();
    f.render_widget(
        Block::default().style(Style::default().bg(Color::Rgb(22, 22, 30))),
        area,
    );

    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Min(10),
            Constraint::Length(3),
        ])
        .split(area);

    render_header(f, outer[0], app, t);

    match &app.screen.clone() {
        Screen::Areas => render_areas(f, outer[1], app, t),
        Screen::Settings { group } => render_settings(f, outer[1], app, *group, t),
        Screen::Prompt { setting_id } => {
            let setting = SETTINGS.iter().find(|s| s.id == *setting_id).unwrap();
            render_prompt(f, outer[1], app, setting, t);
        }
        Screen::Summary => render_summary(f, outer[1], app, t),
        Screen::ConfirmApply => render_confirm(
            f,
            outer[1],
            app,
            "Apply these settings to Windows Terminal?",
            "A backup is created before writing settings.json.",
            t,
        ),
        Screen::Other => render_simple_list(
            f,
            outer[1],
            app,
            "Other",
            vec!["Restore settings backup", "Back"],
            t,
        ),
        Screen::RestoreBackup => render_restore(f, outer[1], app, t),
        Screen::ConfirmRestore { backup_label, .. } => render_confirm(
            f,
            outer[1],
            app,
            "Restore this settings backup?",
            backup_label,
            t,
        ),
        Screen::Installer => render_simple_list(
            f,
            outer[1],
            app,
            "Installer",
            vec![
                "Git",
                "Python",
                "Node.js",
                "Visual Studio Code",
                "Docker Desktop",
                "Back",
            ],
            t,
        ),
        Screen::Remove => render_simple_list(
            f,
            outer[1],
            app,
            "Remove",
            vec![
                "PowerShell file icons",
                "Command history preview",
                "Lazy Git (lg)",
                "Smart cd (zoxide-style)",
                "Tree-style ls",
                "PowerShell aliases",
                "Back",
            ],
            t,
        ),
        Screen::FontInstallConfirm { font_family, .. } => render_confirm(
            f,
            outer[1],
            app,
            "Install font?",
            &format!("{} is not installed. Install it now?", font_family),
            t,
        ),
        Screen::Message {
            title,
            body,
            is_error,
        } => render_message_screen(f, outer[1], title, body, *is_error, t),
    }

    render_footer(f, outer[2], app, t);

    if !app.status.is_empty() {
        let popup = centered_rect(62, 18, area);
        f.render_widget(Clear, popup);
        let p = Paragraph::new(app.status.clone())
            .style(Style::default().fg(t.warn))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
            .block(panel_block("Status", t).border_style(Style::default().fg(t.warn)));
        f.render_widget(p, popup);
    }
}

fn render_header(f: &mut ratatui::Frame, area: Rect, app: &App, t: Theme) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(40), Constraint::Length(34)])
        .split(area);

    let logo = vec![
        Line::from(vec![
            Span::styled(
                "  █▀█ █ █▀▄▀█ █▀█ ▀█▀ ",
                Style::default()
                    .fg(t.accent_soft)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("  Windows Terminal setup", Style::default().fg(t.muted)),
        ]),
        Line::from(vec![
            Span::styled(
                "  █▀▀ █ █ ▀ █ █▀▀  █  ",
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  beautiful, safe, fast", Style::default().fg(t.dim)),
        ]),
        Line::from(vec![
            Span::styled(
                "  ▀   ▀ ▀   ▀ ▀    ▀  ",
                Style::default()
                    .fg(t.accent_dim)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("  ", Style::default()),
            Span::styled(
                screen_breadcrumb(&app.screen),
                Style::default().fg(t.accent_soft),
            ),
        ]),
    ];
    f.render_widget(
        Paragraph::new(logo).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(t.accent_dim))
                .padding(Padding::vertical(0)),
        ),
        cols[0],
    );

    let modified = app.answers.len();
    let settings_path = app
        .settings_path
        .as_deref()
        .and_then(|p| std::path::Path::new(p).file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "not found".to_string());
    let info = vec![
        Line::from(vec![
            Span::styled(" customized ", Style::default().fg(t.muted)),
            Span::styled(
                format!("{}", modified),
                Style::default()
                    .fg(t.accent_soft)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(" settings   ", Style::default().fg(t.muted)),
            Span::styled(settings_path, Style::default().fg(t.text)),
        ]),
        Line::from(vec![
            Span::styled(" mode       ", Style::default().fg(t.muted)),
            Span::styled(
                if matches!(app.screen, Screen::Areas) {
                    "main menu"
                } else {
                    "editing"
                },
                Style::default().fg(t.ok),
            ),
        ]),
    ];
    f.render_widget(
        Paragraph::new(info)
            .alignment(Alignment::Left)
            .block(panel_block("Session", t)),
        cols[1],
    );
}

fn screen_breadcrumb(screen: &Screen) -> String {
    match screen {
        Screen::Areas => "home".to_string(),
        Screen::Settings { group } => format!("home / {}", group.as_str().to_lowercase()),
        Screen::Prompt { setting_id } => format!("home / edit / {}", setting_id),
        Screen::FontInstallConfirm { .. } => "home / font install".to_string(),
        Screen::Summary => "home / summary".to_string(),
        Screen::ConfirmApply => "home / confirm apply".to_string(),
        Screen::Other => "home / other".to_string(),
        Screen::RestoreBackup => "home / restore backup".to_string(),
        Screen::ConfirmRestore { .. } => "home / confirm restore".to_string(),
        Screen::Installer => "home / installer".to_string(),
        Screen::Remove => "home / remove".to_string(),
        Screen::Message { title, .. } => format!("home / {}", title.to_lowercase()),
    }
}

fn render_areas(f: &mut ratatui::Frame, area: Rect, app: &mut App, t: Theme) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let items: Vec<ListItem> = app
        .areas
        .iter()
        .enumerate()
        .map(|(i, (label, kind))| {
            let (icon, hint, configured) = area_meta(app, *kind);
            let selected = i == app.list_idx;
            let label_style = if selected {
                Style::default()
                    .fg(Color::Rgb(22, 22, 30))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(t.text).add_modifier(Modifier::BOLD)
            };
            let hint_style = if selected {
                Style::default().fg(Color::Rgb(40, 50, 70))
            } else {
                Style::default().fg(t.dim)
            };
            let badge_style = if selected {
                Style::default().fg(Color::Rgb(30, 40, 60))
            } else {
                Style::default().fg(t.accent_soft)
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {} ", icon), badge_style),
                Span::styled(format!("{:<16}", label), label_style),
                Span::styled(format!(" {:<28}", hint), hint_style),
                Span::styled(configured, badge_style),
            ]))
        })
        .collect();
    let (list, mut state) = styled_list("Navigate", items, app.list_idx, t);
    f.render_stateful_widget(list, cols[0], &mut state);
    app.list_idx = state.selected().unwrap_or(app.list_idx);
    app.area_idx = app.list_idx;

    let (title, body) = area_detail(app, app.areas[app.area_idx].1, t);
    let detail = Paragraph::new(body)
        .wrap(Wrap { trim: false })
        .block(panel_block(&title, t));
    f.render_widget(detail, cols[1]);
}

fn area_meta(app: &App, kind: SettingGroupOrSpecial) -> (&'static str, &'static str, String) {
    match kind {
        SettingGroupOrSpecial::Group(g) => {
            let defs = app.settings_for_group(g);
            let count = defs
                .iter()
                .filter(|s| app.answers.contains_key(s.id))
                .count();
            let icon = match g {
                SettingGroup::Appearance => "??",
                SettingGroup::Colors => "??",
                SettingGroup::WindowTabs => "??",
                SettingGroup::Profile => "??",
                SettingGroup::Behavior => "?",
                SettingGroup::Features => "?",
                SettingGroup::Other => "??",
            };
            (
                icon,
                "Configure terminal settings",
                format!("{}/{}", count, defs.len()),
            )
        }
        SettingGroupOrSpecial::Installer => ("📦", "Install programs via winget", String::new()),
        SettingGroupOrSpecial::Other => ("🛟", "Backups and recovery", String::new()),
        SettingGroupOrSpecial::Remove => ("🧹", "Remove PowerShell features", String::new()),
        SettingGroupOrSpecial::Done => ("🚀", "Review and apply changes", String::new()),
    }
}

fn area_detail(app: &App, kind: SettingGroupOrSpecial, t: Theme) -> (String, Vec<Line<'static>>) {
    match kind {
        SettingGroupOrSpecial::Group(g) => {
            let defs = app.settings_for_group(g);
            let mut lines = vec![
                Line::from(Span::styled(
                    group_tagline(g),
                    Style::default()
                        .fg(t.accent_soft)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
            ];
            for s in defs.iter().take(8) {
                let val = app
                    .answers
                    .get(s.id)
                    .map(|v| (s.summarize)(v))
                    .unwrap_or_else(|| "default".to_string());
                let is_set = app.answers.contains_key(s.id);
                lines.push(Line::from(vec![
                    Span::styled(
                        if is_set { " ◆ " } else { " ◇ " },
                        Style::default().fg(if is_set { t.accent_soft } else { t.dim }),
                    ),
                    Span::styled(format!("{:<24}", s.label), Style::default().fg(t.text)),
                    Span::styled(
                        val,
                        Style::default().fg(if is_set { t.ok } else { t.muted }),
                    ),
                ]));
            }
            if defs.len() > 8 {
                lines.push(Line::from(Span::styled(
                    format!("   … +{} more", defs.len() - 8),
                    Style::default().fg(t.dim),
                )));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Press Enter to customize this area",
                Style::default().fg(t.muted),
            )));
            (group_title(g).to_string(), lines)
        }
        SettingGroupOrSpecial::Installer => (
            "Installer".to_string(),
            vec![
                Line::from(Span::styled(
                    "Install developer tools with winget.",
                    Style::default()
                        .fg(t.accent_soft)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(" • Git", Style::default().fg(t.text))),
                Line::from(Span::styled(" • Python", Style::default().fg(t.text))),
                Line::from(Span::styled(" • Node.js", Style::default().fg(t.text))),
                Line::from(Span::styled(
                    " • Visual Studio Code",
                    Style::default().fg(t.text),
                )),
                Line::from(Span::styled(
                    " • Docker Desktop",
                    Style::default().fg(t.text),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Uses winget with silent install flags.",
                    Style::default().fg(t.muted),
                )),
            ],
        ),
        SettingGroupOrSpecial::Other => (
            "Other".to_string(),
            vec![
                Line::from(Span::styled(
                    "Recovery and maintenance.",
                    Style::default()
                        .fg(t.accent_soft)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Restore a settings.json backup created by pimpt.",
                    Style::default().fg(t.text),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Backups are created automatically before writes.",
                    Style::default().fg(t.muted),
                )),
            ],
        ),
        SettingGroupOrSpecial::Remove => (
            "Remove".to_string(),
            vec![
                Line::from(Span::styled(
                    "Clean up PowerShell profile features.",
                    Style::default()
                        .fg(t.accent_soft)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Removes pimpt-managed profile blocks for selected features.",
                    Style::default().fg(t.text),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Safe: only marked pimpt blocks are removed.",
                    Style::default().fg(t.muted),
                )),
            ],
        ),
        SettingGroupOrSpecial::Done => (
            "Ready to apply".to_string(),
            vec![
                Line::from(Span::styled(
                    "Review your changes and apply them.",
                    Style::default().fg(t.ok).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    format!(" {} setting(s) customized", app.answers.len()),
                    Style::default().fg(t.text),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "pimpt creates a backup before writing settings.json.",
                    Style::default().fg(t.muted),
                )),
                Line::from(Span::styled(
                    "PowerShell features are applied after settings write.",
                    Style::default().fg(t.muted),
                )),
            ],
        ),
    }
}

fn group_title(g: SettingGroup) -> &'static str {
    match g {
        SettingGroup::Appearance => "Appearance",
        SettingGroup::Colors => "Colors",
        SettingGroup::WindowTabs => "Window & tabs",
        SettingGroup::Profile => "Profile",
        SettingGroup::Behavior => "Behavior",
        SettingGroup::Features => "Features",
        SettingGroup::Other => "Other",
    }
}

fn group_tagline(g: SettingGroup) -> &'static str {
    match g {
        SettingGroup::Appearance => "Make it yours at first glance.",
        SettingGroup::Colors => "Set the mood with color.",
        SettingGroup::WindowTabs => "Shape how windows and tabs behave.",
        SettingGroup::Profile => "Tune your shell profile.",
        SettingGroup::Behavior => "Small tweaks, big quality of life.",
        SettingGroup::Features => "Power up your PowerShell workflow.",
        SettingGroup::Other => "Everything else, nicely organized.",
    }
}

fn render_settings(
    f: &mut ratatui::Frame,
    area: Rect,
    app: &mut App,
    group: SettingGroup,
    t: Theme,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(area);

    let settings = app.settings_for_group(group);
    let mut items: Vec<ListItem> = Vec::new();
    for s in &settings {
        let selected = app.answers.get(s.id);
        let value = selected
            .map(|v| (s.summarize)(v))
            .unwrap_or_else(|| "default".to_string());
        let (marker, marker_style, value_style) = if selected.is_some() {
            (
                "◆",
                Style::default().fg(t.accent_soft),
                Style::default().fg(t.ok).add_modifier(Modifier::BOLD),
            )
        } else {
            (
                "◇",
                Style::default().fg(t.dim),
                Style::default().fg(t.muted),
            )
        };
        items.push(ListItem::new(Line::from(vec![
            Span::styled(format!(" {}  ", marker), marker_style),
            Span::styled(format!("{:<28}", s.label), Style::default().fg(t.text)),
            Span::styled(value, value_style),
        ])));
    }
    items.push(ListItem::new(Line::from(vec![
        Span::styled(" ↩  ", Style::default().fg(t.dim)),
        Span::styled("Back to areas", Style::default().fg(t.muted)),
    ])));

    let title = format!("{}  ·  {} settings", group.as_str(), settings.len());
    let (list, mut state) = styled_list(&title, items, app.list_idx, t);
    f.render_stateful_widget(list, cols[0], &mut state);
    app.list_idx = state.selected().unwrap_or(0);

    let detail_lines = if app.list_idx < settings.len() {
        let s = settings[app.list_idx];
        let cur = app
            .answers
            .get(s.id)
            .map(|v| (s.summarize)(v))
            .unwrap_or_else(|| "default".to_string());
        let mut lines = vec![
            Line::from(Span::styled(
                s.label,
                Style::default()
                    .fg(t.accent_soft)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("Current  ", Style::default().fg(t.muted)),
                Span::styled(
                    cur,
                    Style::default().fg(if app.answers.contains_key(s.id) {
                        t.ok
                    } else {
                        t.dim
                    }),
                ),
            ]),
            Line::from(""),
        ];
        match &s.prompt {
            Prompt::Select {
                message, options, ..
            } => {
                lines.push(Line::from(Span::styled(
                    *message,
                    Style::default().fg(t.text),
                )));
                lines.push(Line::from(""));
                for o in *options {
                    let active = app.answers.get(s.id).and_then(|v| v.as_str()) == Some(o.value);
                    lines.push(Line::from(vec![
                        Span::styled(
                            if active { " ● " } else { " ○ " },
                            Style::default().fg(if active { t.ok } else { t.dim }),
                        ),
                        Span::styled(
                            o.label,
                            Style::default().fg(if active { t.text } else { t.muted }),
                        ),
                        Span::styled(format!("  {}", o.hint), Style::default().fg(t.dim)),
                    ]));
                }
            }
            Prompt::Text {
                message,
                placeholder,
                ..
            } => {
                lines.push(Line::from(Span::styled(
                    *message,
                    Style::default().fg(t.text),
                )));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    format!("Example: {}", placeholder),
                    Style::default().fg(t.dim),
                )));
            }
            Prompt::Confirm { message, .. } => {
                lines.push(Line::from(Span::styled(
                    *message,
                    Style::default().fg(t.text),
                )));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Toggle with Enter, or reset with r.",
                    Style::default().fg(t.dim),
                )));
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Enter edit  •  r reset  •  Esc back",
            Style::default().fg(t.muted),
        )));
        lines
    } else {
        vec![
            Line::from(Span::styled(
                "Back to areas",
                Style::default()
                    .fg(t.accent_soft)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(
                "Return to the main menu.",
                Style::default().fg(t.muted),
            )),
        ]
    };
    f.render_widget(
        Paragraph::new(detail_lines)
            .wrap(Wrap { trim: false })
            .block(panel_block("Details", t)),
        cols[1],
    );
}

fn render_prompt(
    f: &mut ratatui::Frame,
    area: Rect,
    app: &mut App,
    setting: &crate::settings::SettingDefinition,
    t: Theme,
) {
    let box_area = centered_rect(78, 70, area);
    f.render_widget(Clear, box_area);
    match &setting.prompt {
        Prompt::Select {
            message, options, ..
        } => {
            if app.bg_custom_input && setting.id == "background" {
                let p = Paragraph::new(Line::from(vec![
                    Span::styled("Hex color: ", Style::default().fg(t.muted)),
                    Span::styled(
                        app.input.clone(),
                        Style::default()
                            .fg(t.accent_soft)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("▋", Style::default().fg(t.accent)),
                ]))
                .block(panel_block(message, t));
                f.render_widget(p, box_area);
                return;
            }
            let items: Vec<ListItem> = options
                .iter()
                .map(|o| {
                    let active =
                        app.answers.get(setting.id).and_then(|v| v.as_str()) == Some(o.value);
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            if active { " ● " } else { " ○ " },
                            Style::default().fg(if active { t.ok } else { t.dim }),
                        ),
                        Span::styled(format!("{:<22}", o.label), Style::default().fg(t.text)),
                        Span::styled(o.hint, Style::default().fg(t.muted)),
                    ]))
                })
                .collect();
            let (list, mut state) = styled_list(message, items, app.prompt_idx, t);
            f.render_stateful_widget(list, box_area, &mut state);
            app.prompt_idx = state.selected().unwrap_or(0);
            app.list_idx = app.prompt_idx;
        }
        Prompt::Text {
            message,
            placeholder,
            ..
        } => {
            let display = if app.input.is_empty() {
                Line::from(vec![
                    Span::styled(*placeholder, Style::default().fg(t.dim)),
                    Span::styled("▋", Style::default().fg(t.accent)),
                ])
            } else {
                Line::from(vec![
                    Span::styled(app.input.clone(), Style::default().fg(t.text)),
                    Span::styled("▋", Style::default().fg(t.accent)),
                ])
            };
            let p = Paragraph::new(vec![
                Line::from(Span::styled(*message, Style::default().fg(t.muted))),
                Line::from(""),
                display,
            ])
            .block(panel_block(setting.label, t))
            .wrap(Wrap { trim: false });
            f.render_widget(p, box_area);
        }
        Prompt::Confirm { message, .. } => {
            let lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    *message,
                    Style::default().fg(t.text).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        if app.confirm_yes {
                            "  [ Yes ]  "
                        } else {
                            "    Yes    "
                        },
                        if app.confirm_yes {
                            Style::default()
                                .fg(Color::Rgb(22, 22, 30))
                                .bg(t.ok)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                    Span::raw("   "),
                    Span::styled(
                        if !app.confirm_yes {
                            "  [ No ]  "
                        } else {
                            "    No    "
                        },
                        if !app.confirm_yes {
                            Style::default()
                                .fg(Color::Rgb(22, 22, 30))
                                .bg(t.err)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                ]),
            ];
            f.render_widget(
                Paragraph::new(lines)
                    .alignment(Alignment::Center)
                    .block(panel_block(setting.label, t)),
                box_area,
            );
        }
    }
}

fn render_summary(f: &mut ratatui::Frame, area: Rect, app: &App, t: Theme) {
    let sections = build_summary_sections(&app.answers);
    let mut lines = Vec::new();
    for sec in sections {
        lines.push(Line::from(Span::styled(
            format!(" {} ", sec.group),
            Style::default()
                .fg(Color::Rgb(22, 22, 30))
                .bg(t.accent_soft)
                .add_modifier(Modifier::BOLD),
        )));
        for (k, v) in sec.rows {
            lines.push(Line::from(vec![
                Span::styled(format!("  {:<28}", k), Style::default().fg(t.muted)),
                Span::styled(v, Style::default().fg(t.text)),
            ]));
        }
        lines.push(Line::from(""));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "No settings selected. Go back and pick some options.",
            Style::default().fg(t.muted),
        )));
    }
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel_block("Summary", t)),
        area,
    );
}

fn render_confirm(
    f: &mut ratatui::Frame,
    area: Rect,
    app: &App,
    question: &str,
    detail: &str,
    t: Theme,
) {
    let box_area = centered_rect(70, 40, area);
    f.render_widget(Clear, box_area);
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            question,
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(detail, Style::default().fg(t.muted))),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                if app.confirm_yes {
                    "  [ Yes ]  "
                } else {
                    "    Yes    "
                },
                if app.confirm_yes {
                    Style::default()
                        .fg(Color::Rgb(22, 22, 30))
                        .bg(t.ok)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.muted)
                },
            ),
            Span::raw("    "),
            Span::styled(
                if !app.confirm_yes {
                    "  [ No ]  "
                } else {
                    "    No    "
                },
                if !app.confirm_yes {
                    Style::default()
                        .fg(Color::Rgb(22, 22, 30))
                        .bg(t.err)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.muted)
                },
            ),
        ]),
    ];
    f.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .block(panel_block("Confirm", t).border_style(Style::default().fg(t.warn))),
        box_area,
    );
}

fn render_simple_list(
    f: &mut ratatui::Frame,
    area: Rect,
    app: &mut App,
    title: &str,
    labels: Vec<&str>,
    t: Theme,
) {
    let items: Vec<ListItem> = labels
        .into_iter()
        .map(|l| {
            ListItem::new(Line::from(vec![
                Span::styled("  ", Style::default()),
                Span::styled(l, Style::default().fg(t.text)),
            ]))
        })
        .collect();
    let (list, mut state) = styled_list(title, items, app.list_idx, t);
    f.render_stateful_widget(list, area, &mut state);
    app.list_idx = state.selected().unwrap_or(0);
}

fn render_restore(f: &mut ratatui::Frame, area: Rect, app: &mut App, t: Theme) {
    let backups = app
        .settings_path
        .as_deref()
        .map(list_settings_backups)
        .unwrap_or_default();
    let mut items: Vec<ListItem> = backups
        .iter()
        .map(|b| {
            ListItem::new(Line::from(vec![
                Span::styled("  ", Style::default().fg(t.accent_soft)),
                Span::styled(format!("{}  ", b.created_at), Style::default().fg(t.text)),
                Span::styled(b.path.clone(), Style::default().fg(t.dim)),
            ]))
        })
        .collect();
    if backups.is_empty() {
        items.push(ListItem::new(Line::from(Span::styled(
            "  No backups found",
            Style::default().fg(t.muted),
        ))));
    }
    items.push(ListItem::new(Line::from(Span::styled(
        "  Back",
        Style::default().fg(t.muted),
    ))));
    let (list, mut state) = styled_list("Restore backup", items, app.list_idx, t);
    f.render_stateful_widget(list, area, &mut state);
    app.list_idx = state.selected().unwrap_or(0);
}

fn render_message_screen(
    f: &mut ratatui::Frame,
    area: Rect,
    title: &str,
    body: &str,
    is_error: bool,
    t: Theme,
) {
    let color = if is_error { t.err } else { t.ok };
    let box_area = centered_rect(72, 36, area);
    f.render_widget(Clear, box_area);
    let p = Paragraph::new(body.to_string())
        .style(Style::default().fg(color))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: false })
        .block(panel_block(title, t).border_style(Style::default().fg(color)));
    f.render_widget(p, box_area);
}

fn render_footer(f: &mut ratatui::Frame, area: Rect, app: &App, t: Theme) {
    let text = footer_text(app);
    let p = Paragraph::new(Line::from(vec![
        Span::styled("  ", Style::default()),
        Span::styled(
            " keys ",
            Style::default()
                .fg(Color::Rgb(22, 22, 30))
                .bg(t.accent_soft)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(text, Style::default().fg(t.muted)),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(t.accent_dim)),
    );
    f.render_widget(p, area);
}

fn footer_text(app: &App) -> String {
    match &app.screen {
        Screen::Areas => "↑/↓ navigate  •  Enter open  •  q quit".to_string(),
        Screen::Settings { .. } => {
            "↑/↓ navigate  •  Enter edit  •  r reset  •  Esc back  •  q quit".to_string()
        }
        Screen::Prompt { setting_id } => {
            if app.bg_custom_input && *setting_id == "background" {
                "type hex color  •  Enter confirm  •  Esc cancel".to_string()
            } else {
                "↑/↓ select  •  Enter confirm  •  Esc cancel  •  type for text".to_string()
            }
        }
        Screen::FontInstallConfirm { .. }
        | Screen::ConfirmApply
        | Screen::ConfirmRestore { .. } => {
            "←/→ or y/n  •  Enter confirm  •  Esc cancel".to_string()
        }
        Screen::Summary => "Enter continue  •  Esc back".to_string(),
        Screen::RestoreBackup | Screen::Installer | Screen::Remove | Screen::Other => {
            "↑/↓ navigate  •  Enter select  •  Esc back".to_string()
        }
        Screen::Message { .. } => "Enter/Esc continue".to_string(),
    }
}

fn styled_list<'a>(
    title: &'a str,
    items: Vec<ListItem<'a>>,
    selected: usize,
    t: Theme,
) -> (List<'a>, ListState) {
    let mut state = ListState::default();
    if !items.is_empty() {
        state.select(Some(selected.min(items.len() - 1)));
    }
    let list = List::new(items)
        .block(panel_block(title, t))
        .highlight_style(
            Style::default()
                .fg(Color::Rgb(22, 22, 30))
                .bg(t.accent_soft)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(" ▸ ");
    (list, state)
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
