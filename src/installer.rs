use std::collections::{HashMap, HashSet};
use std::fs;

use serde_json::Value;

use crate::fonts::{install_nerd_font, NERD_FONT_FAMILY};
use crate::powershell::{
    add_cross_drive_cd_to_profile, add_history_preview_to_profile, add_lazy_git_to_profile,
    add_powershell_aliases_to_profile, add_tree_listing_to_profile, install_ps_readline_module,
    install_terminal_icons_module, read_powershell_profile_features,
};
use crate::settings::{SettingValue, SETTINGS};
use crate::summary::build_summary_sections;
use crate::wtsettings::{
    create_settings_backup, find_settings_path, get_default_profile_index, read_settings_file,
    set_setting, write_settings_file,
};

#[derive(Debug, Clone, Default)]
pub struct ApplyOptions {
    pub dry_run: bool,
    pub profile_index: Option<usize>,
}

pub fn read_configured_answers(settings_path: Option<&str>) -> HashMap<String, SettingValue> {
    let mut answers = HashMap::new();

    if let Ok(features) = read_powershell_profile_features() {
        if features.terminal_icons {
            answers.insert("terminalIcons".to_string(), SettingValue::Bool(true));
        }
        if features.history_preview {
            answers.insert("historyPreview".to_string(), SettingValue::Bool(true));
        }
        if features.lazy_git {
            answers.insert("lazyGit".to_string(), SettingValue::Bool(true));
        }
        if features.cross_drive_cd {
            answers.insert("crossDriveCd".to_string(), SettingValue::Bool(true));
        }
        if features.tree_listing {
            answers.insert("treeListing".to_string(), SettingValue::Bool(true));
        }
        if features.powershell_aliases {
            answers.insert("powershellAliases".to_string(), SettingValue::Bool(true));
        }
    }

    let Some(settings_path) = settings_path else {
        return answers;
    };
    let Ok(content) = read_settings_file(settings_path) else {
        return answers;
    };
    let Ok(parsed) = jsonc_parser::parse_to_serde_value(&content, &Default::default()) else {
        eprintln!("[pimpt] Could not read existing settings.json values because the file contains invalid JSONC.");
        return answers;
    };
    let Some(parsed) = parsed else {
        return answers;
    };

    let profiles = parsed.get("profiles");
    let defaults = profiles.and_then(|p| p.get("defaults"));
    let profile_list = profiles
        .and_then(|p| p.get("list"))
        .and_then(|l| l.as_array())
        .cloned()
        .unwrap_or_default();
    let default_profile_guid = parsed.get("defaultProfile").and_then(|v| v.as_str());
    let default_profile = default_profile_guid.and_then(|guid| {
        profile_list
            .iter()
            .find(|p| p.get("guid").and_then(|g| g.as_str()) == Some(guid))
    });

    if let Some(defaults) = defaults.and_then(|d| d.as_object()) {
        if let Some(opacity) = defaults.get("opacity").and_then(|v| v.as_i64()) {
            let use_acrylic = defaults.get("useAcrylic").and_then(|v| v.as_bool());
            if opacity == 100 && use_acrylic == Some(false) {
                answers.insert(
                    "transparency".to_string(),
                    SettingValue::Str("off".to_string()),
                );
            } else {
                answers.insert(
                    "transparency".to_string(),
                    SettingValue::Str(opacity.to_string()),
                );
            }
        }
        if let Some(bg) = defaults.get("background").and_then(|v| v.as_str()) {
            answers.insert("background".to_string(), SettingValue::Str(bg.to_string()));
        }
        if let Some(bg_img) = defaults.get("backgroundImage").and_then(|v| v.as_str()) {
            answers.insert(
                "backgroundImage".to_string(),
                SettingValue::Str(bg_img.to_string()),
            );
        }
        if let Some(face) = defaults
            .get("font")
            .and_then(|f| f.get("face"))
            .and_then(|v| v.as_str())
        {
            answers.insert("fontFace".to_string(), SettingValue::Str(face.to_string()));
        }
        if let Some(fs) = defaults.get("fontSize") {
            if let Some(s) = fs.as_str() {
                answers.insert("fontSize".to_string(), SettingValue::Str(s.to_string()));
            } else if let Some(n) = fs.as_i64() {
                answers.insert("fontSize".to_string(), SettingValue::Str(n.to_string()));
            }
        }
        for (id, key) in [
            ("cursorShape", "cursorShape"),
            ("colorScheme", "colorScheme"),
            ("launchMode", "launchMode"),
            ("appTheme", "theme"),
            ("tabLayout", "tabLayout"),
            ("tabWidthMode", "tabWidthMode"),
            ("icon", "icon"),
            ("tabTitle", "tabTitle"),
        ] {
            if let Some(v) = defaults.get(key).and_then(|v| v.as_str()) {
                answers.insert(id.to_string(), SettingValue::Str(v.to_string()));
            }
        }
        for (id, key) in [
            ("copyOnSelect", "copyOnSelect"),
            ("focusFollowMouse", "focusFollowMouse"),
            ("trimPaste", "trimPaste"),
        ] {
            if let Some(v) = defaults.get(key).and_then(|v| v.as_bool()) {
                answers.insert(id.to_string(), SettingValue::Bool(v));
            }
        }
        let profile_sd = default_profile
            .and_then(|p| p.get("startingDirectory"))
            .and_then(|v| v.as_str());
        let default_sd = defaults.get("startingDirectory").and_then(|v| v.as_str());
        if let Some(sd) = profile_sd.or(default_sd) {
            let trimmed = sd.trim();
            if !trimmed.is_empty() {
                answers.insert(
                    "startingDirectory".to_string(),
                    SettingValue::Str(trimmed.to_string()),
                );
            }
        }
    }

    if let Some(confirm_close) = parsed.get("confirmClose").and_then(|v| v.as_bool()) {
        answers.insert(
            "confirmClose".to_string(),
            SettingValue::Bool(confirm_close),
        );
    }

    // hidePowerShellBanner detection
    let ps_profiles = get_windows_powershell_profiles(&content);
    if !ps_profiles.is_empty()
        && ps_profiles
            .iter()
            .all(|(_, cmd)| cmd.to_ascii_lowercase().contains("-nologo"))
    {
        answers.insert("hidePowerShellBanner".to_string(), SettingValue::Bool(true));
    }

    answers
}

fn get_windows_powershell_profiles(content: &str) -> Vec<(usize, String)> {
    let Ok(Some(parsed)) = jsonc_parser::parse_to_serde_value(content, &Default::default()) else {
        return Vec::new();
    };
    let Some(list) = parsed
        .get("profiles")
        .and_then(|p| p.get("list"))
        .and_then(|l| l.as_array())
    else {
        return Vec::new();
    };
    list.iter()
        .enumerate()
        .filter_map(|(i, profile)| {
            let name = profile.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let cmd = profile
                .get("commandline")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let is_ps = name.eq_ignore_ascii_case("Windows PowerShell")
                || cmd.to_lowercase().contains("powershell.exe");
            if is_ps {
                Some((i, cmd.to_string()))
            } else {
                None
            }
        })
        .collect()
}

fn profile_defaults_path(profile_index: Option<usize>, sub: &[&str]) -> Vec<String> {
    let mut path: Vec<String> = if let Some(i) = profile_index {
        vec!["profiles".into(), "list".into(), i.to_string()]
    } else {
        vec!["profiles".into(), "defaults".into()]
    };
    path.extend(sub.iter().map(|s| (*s).to_string()));
    path
}

fn to_json_path(path: &[String]) -> Vec<&str> {
    path.iter().map(|s| s.as_str()).collect()
}

pub fn apply_settings(
    answers: &HashMap<String, SettingValue>,
    settings_path: Option<&str>,
    options: &ApplyOptions,
) -> Result<(), String> {
    let mut answers = answers.clone();
    let terminal_icons_enabled = answers.get("terminalIcons") == Some(&SettingValue::Bool(true));
    let hide_ps_banner = answers.get("hidePowerShellBanner") == Some(&SettingValue::Bool(true));

    // Background image forces transparency off
    if let Some(SettingValue::Str(bg_img)) = answers.get("backgroundImage") {
        if !bg_img.trim().is_empty() {
            answers.insert(
                "transparency".to_string(),
                SettingValue::Str("off".to_string()),
            );
        }
    }

    let Some(settings_path) = settings_path else {
        if terminal_icons_enabled {
            return Err("Cannot enable PowerShell file icons because Windows Terminal settings.json could not be found.".to_string());
        }
        if hide_ps_banner {
            return Err("Cannot hide the PowerShell startup banner because Windows Terminal settings.json could not be found.".to_string());
        }
        eprintln!("[pimpt] Could not find Windows Terminal settings.json. Skipping write.");
        return Ok(());
    };

    let original_content = read_settings_file(settings_path).map_err(|e| e.to_string())?;
    let mut content = original_content.clone();
    let profile_index = options.profile_index;

    for setting in SETTINGS {
        let Some(value) = answers.get(setting.id) else {
            continue;
        };
        let Some(json_path) = setting.json_path else {
            continue;
        };
        if setting.skip_if_keep && matches!(value, SettingValue::Str(s) if s == "keep") {
            continue;
        }
        if terminal_icons_enabled && setting.id == "fontFace" {
            continue;
        }

        let mut jp: Vec<String> = json_path.iter().map(|s| (*s).to_string()).collect();
        if let Some(profile_index) = profile_index {
            if jp.len() >= 3 && jp[0] == "profiles" && jp[1] == "defaults" {
                let mut new_jp = vec![
                    "profiles".to_string(),
                    "list".to_string(),
                    profile_index.to_string(),
                ];
                new_jp.extend(jp[2..].iter().cloned());
                jp = new_jp;
            }
        }
        let jp_refs = to_json_path(&jp);

        match setting.id {
            "transparency" => {
                let opacity = match value {
                    SettingValue::Str(s) if s == "off" => 100i64,
                    SettingValue::Str(s) => s
                        .parse::<i64>()
                        .map_err(|_| format!("Invalid transparency value: {}", s))?,
                    _ => return Err("Invalid transparency value".to_string()),
                };
                if !(0..=100).contains(&opacity) {
                    return Err(format!(
                        "Invalid transparency value '{}': expected integer between 0 and 100",
                        value.to_string_lossy()
                    ));
                }
                content = set_setting(&content, &jp_refs, &Value::Number(opacity.into()))?;
                let use_acrylic = !matches!(value, SettingValue::Str(s) if s == "off");
                let use_acrylic_path = profile_defaults_path(profile_index, &["useAcrylic"]);
                content = set_setting(
                    &content,
                    &to_json_path(&use_acrylic_path),
                    &Value::Bool(use_acrylic),
                )?;
                content =
                    set_setting(&content, &["useAcrylicInTabRow"], &Value::Bool(use_acrylic))?;
            }
            "background" => {
                let v = setting_value_to_json(value);
                content = set_setting(&content, &jp_refs, &v)?;
                let tab_color_path = profile_defaults_path(profile_index, &["tabColor"]);
                content = set_setting(&content, &to_json_path(&tab_color_path), &v)?;
            }
            "fontFace" => {
                let v = setting_value_to_json(value);
                let default_profile_index = get_default_profile_index(&content);
                content = set_setting(&content, &jp_refs, &v)?;
                if let Some(dpi) = default_profile_index {
                    let dp_path: Vec<String> = vec![
                        "profiles".into(),
                        "list".into(),
                        dpi.to_string(),
                        "font".into(),
                        "face".into(),
                    ];
                    content = set_setting(&content, &to_json_path(&dp_path), &v)?;
                }
            }
            "startingDirectory" => {
                let default_profile_index = get_default_profile_index(&content);
                let sd = match value {
                    SettingValue::Str(s) if s.trim().is_empty() => Value::Null,
                    SettingValue::Str(s) => Value::String(s.clone()),
                    _ => Value::Null,
                };
                let sd_opt = if sd.is_null() { None } else { Some(sd.clone()) };
                content = set_setting_or_remove(&content, &jp_refs, sd_opt.as_ref())?;
                if let Some(dpi) = default_profile_index {
                    let dp_path: Vec<String> = vec![
                        "profiles".into(),
                        "list".into(),
                        dpi.to_string(),
                        "startingDirectory".into(),
                    ];
                    content =
                        set_setting_or_remove(&content, &to_json_path(&dp_path), sd_opt.as_ref())?;
                }
            }
            "backgroundImage" => {
                let v = match value {
                    SettingValue::Str(s) => Value::String(s.clone()),
                    _ => Value::String(String::new()),
                };
                content = set_setting(&content, &jp_refs, &v)?;
            }
            _ => {
                if let SettingValue::Str(s) = value {
                    if s.trim().is_empty() {
                        continue;
                    }
                }
                let v = setting_value_to_json(value);
                content = set_setting(&content, &jp_refs, &v)?;
            }
        }
    }

    if hide_ps_banner {
        let ps_profiles = get_windows_powershell_profiles(&content);
        if ps_profiles.is_empty() {
            return Err("Cannot hide the PowerShell startup banner because no Windows PowerShell profile was found.".to_string());
        }
        for (idx, cmdline) in ps_profiles {
            let cmd = if cmdline.trim().is_empty() {
                "powershell.exe".to_string()
            } else {
                cmdline
            };
            if cmd.to_ascii_lowercase().contains("-nologo") {
                continue;
            }
            let path = vec![
                "profiles".to_string(),
                "list".to_string(),
                idx.to_string(),
                "commandline".to_string(),
            ];
            content = set_setting(
                &content,
                &to_json_path(&path),
                &Value::String(format!("{} -NoLogo", cmd)),
            )?;
        }
    }

    if terminal_icons_enabled {
        let default_profile_index = get_default_profile_index(&content);
        let face_path = profile_defaults_path(profile_index, &["font", "face"]);
        content = set_setting(
            &content,
            &to_json_path(&face_path),
            &Value::String(NERD_FONT_FAMILY.to_string()),
        )?;
        if let Some(dpi) = default_profile_index {
            let dp_path = vec![
                "profiles".to_string(),
                "list".to_string(),
                dpi.to_string(),
                "font".to_string(),
                "face".to_string(),
            ];
            content = set_setting(
                &content,
                &to_json_path(&dp_path),
                &Value::String(NERD_FONT_FAMILY.to_string()),
            )?;
        }
    }

    if terminal_icons_enabled && !options.dry_run {
        // Nerd font install is async in TS; in Rust port it's sync (ureq blocking) - call directly.
        install_nerd_font()?;
        install_terminal_icons_module()?;
        crate::powershell::add_terminal_icons_to_profile()?;
    }

    let dirty = content != original_content;
    if dirty {
        if options.dry_run {
            println!("{}", content);
        } else {
            let backup_path = create_settings_backup(settings_path).map_err(|e| e.to_string())?;
            eprintln!("[pimpt] Backup created at {}", backup_path);
            write_settings_file(settings_path, &content).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

fn set_setting_or_remove(
    content: &str,
    path: &[&str],
    value: Option<&Value>,
) -> Result<String, String> {
    match value {
        Some(v) if !v.is_null() => set_setting(content, path, v),
        _ => {
            // Remove by setting to null-like: use jsonc-parser remove if present; fallback to set null
            set_setting(content, path, &Value::Null)
        }
    }
}

fn setting_value_to_json(value: &SettingValue) -> Value {
    match value {
        SettingValue::Bool(b) => Value::Bool(*b),
        SettingValue::Str(s) => Value::String(s.clone()),
    }
}

pub fn export_config(config_path: &str) -> Result<(), String> {
    let settings_path = find_settings_path();
    let answers = read_configured_answers(settings_path.as_deref());
    let mut map = serde_json::Map::new();
    for (k, v) in &answers {
        map.insert(k.clone(), setting_value_to_json_for_export(v));
    }
    let out = serde_json::json!({ "answers": Value::Object(map) });
    fs::write(
        config_path,
        serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn setting_value_to_json_for_export(value: &SettingValue) -> Value {
    match value {
        SettingValue::Bool(b) => Value::Bool(*b),
        SettingValue::Str(s) => Value::String(s.clone()),
    }
}

pub fn import_config(config_path: &str) -> Result<HashMap<String, SettingValue>, String> {
    let raw = fs::read_to_string(config_path)
        .map_err(|e| format!("Cannot read config file \"{}\": {}", config_path, e))?;
    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid JSON in config file \"{}\": {}", config_path, e))?;
    let obj = parsed.as_object().ok_or_else(|| {
        format!(
            "Config file \"{}\" must contain a JSON object.",
            config_path
        )
    })?;
    let answers_val = obj.get("answers").ok_or_else(|| {
        format!(
            "Config file \"{}\" must contain an \"answers\" object.",
            config_path
        )
    })?;
    let answers_obj = answers_val.as_object().ok_or_else(|| {
        format!(
            "Config file \"{}\" must contain an \"answers\" object.",
            config_path
        )
    })?;

    let known_ids: HashSet<&str> = SETTINGS.iter().map(|s| s.id).collect();
    let mut answers = HashMap::new();
    for (k, v) in answers_obj {
        if !known_ids.contains(k.as_str()) {
            eprintln!("[pimpt] Unknown setting key ignored: {}", k);
            continue;
        }
        let sv = match v {
            Value::Bool(b) => SettingValue::Bool(*b),
            Value::String(s) => SettingValue::Str(s.clone()),
            Value::Number(n) => SettingValue::Str(n.to_string()),
            _ => continue,
        };
        answers.insert(k.clone(), sv);
    }
    Ok(answers)
}

pub fn apply_answers(
    answers: &HashMap<String, SettingValue>,
    settings_path: Option<&str>,
    options: &ApplyOptions,
) -> Result<(), String> {
    if std::env::consts::OS != "windows" {
        eprintln!("[pimpt] pimpt is designed for Windows Terminal on Windows. Skipping apply on this platform.");
        return Ok(());
    }
    apply_settings(answers, settings_path, options)?;
    if !options.dry_run {
        apply_ps_features(answers)?;
    }
    print_summary(answers);
    Ok(())
}

fn apply_ps_features(answers: &HashMap<String, SettingValue>) -> Result<(), String> {
    if answers.get("historyPreview") == Some(&SettingValue::Bool(true)) {
        install_ps_readline_module()?;
        add_history_preview_to_profile()?;
    }
    if answers.get("lazyGit") == Some(&SettingValue::Bool(true)) {
        add_lazy_git_to_profile()?;
    }
    if answers.get("crossDriveCd") == Some(&SettingValue::Bool(true)) {
        add_cross_drive_cd_to_profile()?;
    }
    if answers.get("treeListing") == Some(&SettingValue::Bool(true)) {
        add_tree_listing_to_profile()?;
    }
    if answers.get("powershellAliases") == Some(&SettingValue::Bool(true)) {
        add_powershell_aliases_to_profile()?;
    }
    Ok(())
}

fn print_summary(answers: &HashMap<String, SettingValue>) {
    let sections = build_summary_sections(answers);
    if sections.is_empty() {
        println!("No settings selected.");
        return;
    }
    for section in sections {
        println!("{}", section.group);
        for (label, value) in section.rows {
            println!("  {}  {}", label, value);
        }
        println!();
    }
}

pub fn run_non_interactive_installer(
    config_path: &str,
    options: &ApplyOptions,
) -> Result<(), String> {
    if std::env::consts::OS != "windows" {
        eprintln!("[pimpt] pimpt is designed for Windows Terminal on Windows. Skipping --apply on this platform.");
        return Ok(());
    }

    let raw = fs::read_to_string(config_path)
        .map_err(|e| format!("Cannot read config file \"{}\": {}", config_path, e))?;
    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid JSON in config file \"{}\": {}", config_path, e))?;
    let obj = parsed.as_object().ok_or_else(|| {
        format!(
            "Config file \"{}\" must contain a JSON object.",
            config_path
        )
    })?;
    let answers_val = obj.get("answers").ok_or_else(|| {
        format!(
            "Config file \"{}\" must contain an \"answers\" object.",
            config_path
        )
    })?;
    let answers_obj = answers_val.as_object().ok_or_else(|| {
        format!(
            "Config file \"{}\" must contain an \"answers\" object.",
            config_path
        )
    })?;

    let known_ids: HashSet<&str> = SETTINGS.iter().map(|s| s.id).collect();
    let mut answers = HashMap::new();
    for (k, v) in answers_obj {
        if !known_ids.contains(k.as_str()) {
            eprintln!("[pimpt] Unknown setting key ignored: {}", k);
        }
        let sv = match v {
            Value::Bool(b) => SettingValue::Bool(*b),
            Value::String(s) => SettingValue::Str(s.clone()),
            Value::Number(n) => SettingValue::Str(n.to_string()),
            _ => continue,
        };
        answers.insert(k.clone(), sv);
    }

    let settings_path = find_settings_path();
    apply_settings(&answers, settings_path.as_deref(), options)?;
    if !options.dry_run {
        apply_ps_features(&answers)?;
    }
    print_summary(&answers);
    Ok(())
}
