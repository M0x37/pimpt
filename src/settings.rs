//! Setting definitions for the pimpt interactive setup assistant.
//!
//! Ported verbatim from `src/settings.ts`. The catalog defines every setting
//! the user can configure, its prompt, its JSON path in `settings.json`, and
//! how it is summarized in the confirmation view.

/// A setting value is either a string or a boolean, mirroring the
/// TypeScript `SettingValue = string | boolean`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingValue {
    Str(String),
    Bool(bool),
}

impl SettingValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            SettingValue::Str(s) => Some(s),
            SettingValue::Bool(_) => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            SettingValue::Str(_) => None,
            SettingValue::Bool(b) => Some(*b),
        }
    }

    pub fn to_string_lossy(&self) -> String {
        match self {
            SettingValue::Str(s) => s.clone(),
            SettingValue::Bool(b) => b.to_string(),
        }
    }
}

/// Group a setting belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingGroup {
    Appearance,
    Colors,
    WindowTabs,
    Profile,
    Behavior,
    Features,
    Other,
}

impl SettingGroup {
    pub fn as_str(&self) -> &'static str {
        match self {
            SettingGroup::Appearance => "Appearance",
            SettingGroup::Colors => "Colors",
            SettingGroup::WindowTabs => "Window & tabs",
            SettingGroup::Profile => "Profile",
            SettingGroup::Behavior => "Behavior",
            SettingGroup::Features => "Features",
            SettingGroup::Other => "Other",
        }
    }
}

/// A single selectable option in a select prompt.
#[derive(Debug, Clone)]
pub struct Choice {
    pub value: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

/// The kind of prompt used to collect a setting.
#[derive(Debug, Clone)]
pub enum Prompt {
    Select {
        message: &'static str,
        options: &'static [Choice],
        initial_value: &'static str,
    },
    Text {
        message: &'static str,
        placeholder: &'static str,
        initial_value: &'static str,
        validate: Option<fn(&str) -> Option<String>>,
    },
    Confirm {
        message: &'static str,
        initial_value: bool,
    },
}

/// A single user-configurable setting.
pub struct SettingDefinition {
    pub id: &'static str,
    pub group: SettingGroup,
    pub label: &'static str,
    pub hint: &'static str,
    pub prompt: Prompt,
    pub summarize: fn(&SettingValue) -> String,
    pub json_path: Option<&'static [&'static str]>,
    pub skip_if_keep: bool,
}

/// Value used to request a custom background color.
pub const BACKGROUND_CUSTOM: &str = "custom";

fn label_of(options: &[Choice], value: &str) -> String {
    options
        .iter()
        .find(|option| option.value == value)
        .map(|option| option.label.to_string())
        .unwrap_or_else(|| value.to_string())
}

pub fn on_off(value: &SettingValue) -> String {
    match value {
        SettingValue::Bool(true) => "Enabled".to_string(),
        _ => "Disabled".to_string(),
    }
}

pub fn normalize_hex(value: &str) -> String {
    let trimmed = value.trim();
    let with_hash = if trimmed.starts_with('#') {
        trimmed.to_string()
    } else {
        format!("#{}", trimmed)
    };
    with_hash.to_uppercase()
}

// ---------------------------------------------------------------------------
// Option lists
// ---------------------------------------------------------------------------

const TRANSPARENCY_OPTIONS: &[Choice] = &[
    Choice {
        value: "off",
        label: "Off",
        hint: "Solid background",
    },
    Choice {
        value: "90",
        label: "Subtle",
        hint: "90% opacity",
    },
    Choice {
        value: "80",
        label: "Balanced",
        hint: "80% opacity",
    },
    Choice {
        value: "70",
        label: "Frosted",
        hint: "70% opacity",
    },
    Choice {
        value: "50",
        label: "Heavy",
        hint: "50% opacity",
    },
    Choice {
        value: "0",
        label: "Fully transparent",
        hint: "Content 0%; tab row 50% acrylic",
    },
];

const BACKGROUND_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Leave the background unchanged",
    },
    Choice {
        value: "#0B1021",
        label: "Midnight",
        hint: "#0B1021",
    },
    Choice {
        value: "#2E3440",
        label: "Nord",
        hint: "#2E3440",
    },
    Choice {
        value: "#282A36",
        label: "Dracula",
        hint: "#282A36",
    },
    Choice {
        value: "#002B36",
        label: "Solarized Dark",
        hint: "#002B36",
    },
    Choice {
        value: BACKGROUND_CUSTOM,
        label: "Custom hex",
        hint: "Enter your own color",
    },
];

const FONT_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured font",
    },
    Choice {
        value: "Cascadia Mono",
        label: "Cascadia Mono",
        hint: "Windows Terminal default",
    },
    Choice {
        value: "Cascadia Code",
        label: "Cascadia Code",
        hint: "Ligatures included",
    },
    Choice {
        value: "Consolas",
        label: "Consolas",
        hint: "Classic Windows font",
    },
    Choice {
        value: "JetBrains Mono",
        label: "JetBrains Mono",
        hint: "Popular developer font",
    },
    Choice {
        value: "Fira Code",
        label: "Fira Code",
        hint: "Monospace with ligatures",
    },
    Choice {
        value: "Hack",
        label: "Hack",
        hint: "Designed for source code",
    },
    Choice {
        value: "Source Code Pro",
        label: "Source Code Pro",
        hint: "Adobe's monospace font",
    },
    Choice {
        value: "IBM Plex Mono",
        label: "IBM Plex Mono",
        hint: "Technical, readable monospace",
    },
];

const FONT_SIZE_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured size",
    },
    Choice {
        value: "10",
        label: "10 pt",
        hint: "Points",
    },
    Choice {
        value: "11",
        label: "11 pt",
        hint: "Points",
    },
    Choice {
        value: "12",
        label: "12 pt",
        hint: "Points",
    },
    Choice {
        value: "14",
        label: "14 pt",
        hint: "Points",
    },
    Choice {
        value: "16",
        label: "16 pt",
        hint: "Points",
    },
    Choice {
        value: "18",
        label: "18 pt",
        hint: "Points",
    },
];

const CURSOR_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured cursor",
    },
    Choice {
        value: "bar",
        label: "Bar",
        hint: "Thin vertical line",
    },
    Choice {
        value: "filledBox",
        label: "Block",
        hint: "Filled rectangle",
    },
    Choice {
        value: "underscore",
        label: "Underline",
        hint: "Line below the text",
    },
    Choice {
        value: "vintage",
        label: "Vintage",
        hint: "Retro terminal blink",
    },
];

const SCHEME_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured scheme",
    },
    Choice {
        value: "Campbell",
        label: "Campbell",
        hint: "Windows Terminal default",
    },
    Choice {
        value: "One Half Dark",
        label: "One Half Dark",
        hint: "Cool, muted palette",
    },
    Choice {
        value: "Solarized Dark",
        label: "Solarized Dark",
        hint: "Low-contrast classic",
    },
    Choice {
        value: "Tango Dark",
        label: "Tango Dark",
        hint: "Colorful and warm",
    },
    Choice {
        value: "Vintage",
        label: "Vintage",
        hint: "Retro phosphor look",
    },
];

const LAUNCH_MODE_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured mode",
    },
    Choice {
        value: "default",
        label: "Windowed",
        hint: "Normal window",
    },
    Choice {
        value: "maximized",
        label: "Maximized",
        hint: "Fill the screen",
    },
    Choice {
        value: "fullscreen",
        label: "Fullscreen",
        hint: "Hide the window frame",
    },
    Choice {
        value: "focus",
        label: "Focus mode",
        hint: "Minimal distractions",
    },
    Choice {
        value: "maximizedFocus",
        label: "Maximized focus",
        hint: "Maximized and distraction-free",
    },
];

const APP_THEME_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured theme",
    },
    Choice {
        value: "system",
        label: "System",
        hint: "Follow Windows",
    },
    Choice {
        value: "dark",
        label: "Dark",
        hint: "Always dark",
    },
    Choice {
        value: "light",
        label: "Light",
        hint: "Always light",
    },
];

const TAB_LAYOUT_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured layout",
    },
    Choice {
        value: "titlebar",
        label: "Tabs in titlebar",
        hint: "Compact, modern layout",
    },
    Choice {
        value: "separate",
        label: "Separate tab row",
        hint: "Tabs below the titlebar",
    },
];

const TAB_WIDTH_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured width",
    },
    Choice {
        value: "equal",
        label: "Equal",
        hint: "All tabs share the width",
    },
    Choice {
        value: "titleLength",
        label: "Title length",
        hint: "Width fits the title",
    },
    Choice {
        value: "compact",
        label: "Compact",
        hint: "Shrink to fit",
    },
];

const ICON_OPTIONS: &[Choice] = &[
    Choice {
        value: "keep",
        label: "Keep current",
        hint: "Use the configured icon",
    },
    Choice {
        value: "classic",
        label: "Classic terminal",
        hint: "Monochrome prompt glyph",
    },
    Choice {
        value: "rocket",
        label: "Rocket",
        hint: "Launch-ready",
    },
    Choice {
        value: "bolt",
        label: "Bolt",
        hint: "Fast and loud",
    },
    Choice {
        value: "code",
        label: "Code",
        hint: "Developer vibes",
    },
];

// ---------------------------------------------------------------------------
// Summarize helpers
// ---------------------------------------------------------------------------

fn summarize_transparency(value: &SettingValue) -> String {
    match value.as_str() {
        Some("off") => "Off".to_string(),
        Some("0") => "Fully transparent content".to_string(),
        _ => format!("Acrylic · {}% opacity", value.to_string_lossy()),
    }
}

fn summarize_background(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    if value == "keep" {
        return "Keep current".to_string();
    }
    let preset = BACKGROUND_OPTIONS.iter().find(|option| {
        option.value == value && option.value != "keep" && option.value != BACKGROUND_CUSTOM
    });
    match preset {
        Some(option) => format!("{} ({})", option.label, option.value),
        None => format!("Custom ({})", value),
    }
}

fn summarize_font(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(FONT_OPTIONS, value)
}

fn summarize_font_size(value: &SettingValue) -> String {
    format!("{} pt", value.to_string_lossy())
}

fn summarize_cursor(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(CURSOR_OPTIONS, value)
}

fn summarize_scheme(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(SCHEME_OPTIONS, value)
}

fn summarize_launch_mode(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(LAUNCH_MODE_OPTIONS, value)
}

fn summarize_app_theme(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(APP_THEME_OPTIONS, value)
}

fn summarize_tab_layout(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(TAB_LAYOUT_OPTIONS, value)
}

fn summarize_tab_width(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(TAB_WIDTH_OPTIONS, value)
}

fn summarize_icon(value: &SettingValue) -> String {
    let value = match value.as_str() {
        Some(v) => v,
        None => return value.to_string_lossy(),
    };
    label_of(ICON_OPTIONS, value)
}

fn summarize_text(value: &SettingValue) -> String {
    let s = value.to_string_lossy();
    if s.trim().is_empty() {
        match s.as_str() {
            "" => "Automatic".to_string(),
            _ => "Not set".to_string(),
        }
    } else {
        s
    }
}

// ---------------------------------------------------------------------------
// Catalog
// ---------------------------------------------------------------------------

pub static SETTINGS: &[SettingDefinition] = &[
    SettingDefinition {
        id: "transparency",
        group: SettingGroup::Appearance,
        label: "Transparency",
        hint: "Window opacity",
        prompt: Prompt::Select {
            message: "How transparent should the window be?",
            options: TRANSPARENCY_OPTIONS,
            initial_value: "80",
        },
        summarize: summarize_transparency,
        json_path: Some(&["profiles", "defaults", "opacity"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "background",
        group: SettingGroup::Appearance,
        label: "Background color",
        hint: "Preset or custom color",
        prompt: Prompt::Select {
            message: "Pick a background color",
            options: BACKGROUND_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_background,
        json_path: Some(&["profiles", "defaults", "background"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "backgroundImage",
        group: SettingGroup::Appearance,
        label: "Background image",
        hint: "Path to a local image",
        prompt: Prompt::Text {
            message: "Path to a background image (leave empty to skip)",
            placeholder: r"C:\Users\you\wallpaper.png",
            initial_value: "",
            validate: None,
        },
        summarize: |v| {
            let s = v.to_string_lossy();
            if s.trim().is_empty() { "Not set".to_string() } else { s }
        },
        json_path: Some(&["profiles", "defaults", "backgroundImage"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "fontFace",
        group: SettingGroup::Appearance,
        label: "Font",
        hint: "Terminal font",
        prompt: Prompt::Select {
            message: "Choose a font",
            options: FONT_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_font,
        json_path: Some(&["profiles", "defaults", "font", "face"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "fontSize",
        group: SettingGroup::Appearance,
        label: "Font size",
        hint: "Text size in points",
        prompt: Prompt::Select {
            message: "Choose a font size",
            options: FONT_SIZE_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_font_size,
        json_path: Some(&["profiles", "defaults", "fontSize"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "cursorShape",
        group: SettingGroup::Appearance,
        label: "Cursor",
        hint: "Shape of the text cursor",
        prompt: Prompt::Select {
            message: "Choose a cursor shape",
            options: CURSOR_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_cursor,
        json_path: Some(&["profiles", "defaults", "cursorShape"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "colorScheme",
        group: SettingGroup::Colors,
        label: "Color scheme",
        hint: "ANSI palette for text and accents",
        prompt: Prompt::Select {
            message: "Choose a color scheme",
            options: SCHEME_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_scheme,
        json_path: Some(&["profiles", "defaults", "colorScheme"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "launchMode",
        group: SettingGroup::WindowTabs,
        label: "Launch mode",
        hint: "How the window opens",
        prompt: Prompt::Select {
            message: "How should Windows Terminal open?",
            options: LAUNCH_MODE_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_launch_mode,
        json_path: Some(&["profiles", "defaults", "launchMode"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "appTheme",
        group: SettingGroup::WindowTabs,
        label: "Application theme",
        hint: "Light, dark, or follow Windows",
        prompt: Prompt::Select {
            message: "Choose the application theme",
            options: APP_THEME_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_app_theme,
        json_path: Some(&["profiles", "defaults", "theme"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "tabLayout",
        group: SettingGroup::WindowTabs,
        label: "Tab bar",
        hint: "Where the tab row is displayed",
        prompt: Prompt::Select {
            message: "Where should the tab bar live?",
            options: TAB_LAYOUT_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_tab_layout,
        json_path: Some(&["profiles", "defaults", "tabLayout"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "tabWidthMode",
        group: SettingGroup::WindowTabs,
        label: "Tab width",
        hint: "How tab widths are calculated",
        prompt: Prompt::Select {
            message: "How should tabs be sized?",
            options: TAB_WIDTH_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_tab_width,
        json_path: Some(&["profiles", "defaults", "tabWidthMode"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "icon",
        group: SettingGroup::Profile,
        label: "Profile icon",
        hint: "Icon style for your profile",
        prompt: Prompt::Select {
            message: "Pick a profile icon style",
            options: ICON_OPTIONS,
            initial_value: "keep",
        },
        summarize: summarize_icon,
        json_path: Some(&["profiles", "defaults", "icon"]),
        skip_if_keep: true,
    },
    SettingDefinition {
        id: "tabTitle",
        group: SettingGroup::Profile,
        label: "Tab title",
        hint: "Custom title shown on the tab",
        prompt: Prompt::Text {
            message: "Custom tab title (leave empty for automatic)",
            placeholder: "pimpt",
            initial_value: "",
            validate: None,
        },
        summarize: summarize_text,
        json_path: Some(&["profiles", "defaults", "tabTitle"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "startingDirectory",
        group: SettingGroup::Features,
        label: "Starting directory",
        hint: "Default shell folder",
        prompt: Prompt::Text {
            message: "Enter or paste a path; relative paths start in your user folder",
            placeholder: r"C:\Users\you\Projects",
            initial_value: "",
            validate: None,
        },
        summarize: summarize_text,
        json_path: Some(&["profiles", "defaults", "startingDirectory"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "copyOnSelect",
        group: SettingGroup::Behavior,
        label: "Copy on select",
        hint: "Copy text as soon as it is selected",
        prompt: Prompt::Confirm {
            message: "Copy text automatically when selected?",
            initial_value: false,
        },
        summarize: on_off,
        json_path: Some(&["profiles", "defaults", "copyOnSelect"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "confirmClose",
        group: SettingGroup::Behavior,
        label: "Confirm close",
        hint: "Ask before closing multiple tabs",
        prompt: Prompt::Confirm {
            message: "Confirm before closing a window with many tabs?",
            initial_value: true,
        },
        summarize: on_off,
        json_path: Some(&["confirmClose"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "terminalIcons",
        group: SettingGroup::Appearance,
        label: "PowerShell file icons",
        hint: "File icons in PowerShell",
        prompt: Prompt::Confirm {
            message: "Enable PowerShell file icons? This installs Terminal-Icons and Hack Nerd Font Mono if needed, adds it to your PowerShell profile, and switches Windows Terminal to that font.",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "historyPreview",
        group: SettingGroup::Features,
        label: "Command history preview",
        hint: "Browse recent commands",
        prompt: Prompt::Confirm {
            message: "Enable a scrollable PowerShell history list? This installs PSReadLine if needed and lets the Up and Down arrows browse the visible history suggestions.",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "lazyGit",
        group: SettingGroup::Features,
        label: "Lazy Git (lg)",
        hint: "Interactive Git UI like lazygit",
        prompt: Prompt::Confirm {
            message: "Enable Lazy Git? Adds an interactive lg command (status, stage, commit, push/pull, branches, log, stash) and Tab completion for Git commands, branches, and files.",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "crossDriveCd",
        group: SettingGroup::Features,
        label: "Smart cd (zoxide-style)",
        hint: "Remember folders and jump by keyword",
        prompt: Prompt::Confirm {
            message: "Enable smart cd? Remembers folders you visit (zoxide-style frecency), replaces cd so you can jump with keywords like cd pimpt, supports cd D / cd D: for drives, and adds cdi for interactive picks. Set-Location remains available.",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "treeListing",
        group: SettingGroup::Features,
        label: "Tree-style ls",
        hint: "Show files in a colored directory tree",
        prompt: Prompt::Confirm {
            message: "Show directory contents as a colored tree when you run ls? Output is capped at 50 entries by default. Use -Limit or -All for more. Get-ChildItem remains available as gci.",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "powershellAliases",
        group: SettingGroup::Features,
        label: "PowerShell aliases",
        hint: "Useful shortcuts like ll, la, .., grep",
        prompt: Prompt::Confirm {
            message: "Add useful PowerShell aliases? Adds ll (detailed listing), la (all files), .. (up one level), ... (up two levels), grep (search text), wget / curl (download files).",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "hidePowerShellBanner",
        group: SettingGroup::Appearance,
        label: "Hide PowerShell startup banner",
        hint: "Hide the welcome text",
        prompt: Prompt::Confirm {
            message: "Hide the Windows PowerShell startup banner?",
            initial_value: true,
        },
        summarize: on_off,
        json_path: None,
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "focusFollowMouse",
        group: SettingGroup::Behavior,
        label: "Focus follows mouse",
        hint: "Focus panes on hover",
        prompt: Prompt::Confirm {
            message: "Focus panes when hovering with the mouse?",
            initial_value: false,
        },
        summarize: on_off,
        json_path: Some(&["profiles", "defaults", "focusFollowMouse"]),
        skip_if_keep: false,
    },
    SettingDefinition {
        id: "trimPaste",
        group: SettingGroup::Behavior,
        label: "Trim paste",
        hint: "Remove trailing whitespace when pasting",
        prompt: Prompt::Confirm {
            message: "Trim trailing whitespace when pasting?",
            initial_value: true,
        },
        summarize: on_off,
        json_path: Some(&["profiles", "defaults", "trimPaste"]),
        skip_if_keep: false,
    },
];
