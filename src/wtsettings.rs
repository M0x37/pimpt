//! Reading, writing, and backing up Windows Terminal `settings.json`.
//!
//! Ported from `src/wtsettings.ts`. Edits are applied through the
//! `jsonc-parser` concrete-syntax tree so comments and formatting are
//! preserved as much as possible.

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use jsonc_parser::cst::{CstArray, CstInputValue, CstLeafNode, CstNode, CstObject, CstRootNode};
use jsonc_parser::ParseOptions;

/// A backup of `settings.json` created before a change is written.
#[derive(Debug, Clone)]
pub struct SettingsBackup {
    pub path: String,
    pub created_at: u64,
}

/// Returned when `settings.json` contains invalid JSONC and no write is safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidSettingsFileError;

const INVALID_SETTINGS_MESSAGE: &str =
    "Windows Terminal settings.json is invalid JSONC. No changes were written. \
     Restore the file from a backup before trying again.";

impl std::fmt::Display for InvalidSettingsFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(INVALID_SETTINGS_MESSAGE)
    }
}

impl std::error::Error for InvalidSettingsFileError {}

/// Sucht die Windows Terminal settings.json.
/// Prüft Stable, Preview und Canary in dieser Reihenfolge.
pub fn find_settings_path() -> Option<String> {
    let local_app_data = std::env::var("LOCALAPPDATA").ok()?;
    let candidates = [
        Path::new(&local_app_data)
            .join("Packages")
            .join("Microsoft.WindowsTerminal_8wekyb3d8bbwe")
            .join("LocalState")
            .join("settings.json"),
        Path::new(&local_app_data)
            .join("Packages")
            .join("Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe")
            .join("LocalState")
            .join("settings.json"),
        Path::new(&local_app_data)
            .join("Packages")
            .join("Microsoft.WindowsTerminal.Canary_8wekyb3d8bbwe")
            .join("LocalState")
            .join("settings.json"),
    ];
    candidates
        .iter()
        .find(|path| path.exists())
        .map(|path| path.to_string_lossy().to_string())
}

/// Liest die settings.json als rohen Text.
pub fn read_settings_file(settings_path: &str) -> Result<String, std::io::Error> {
    fs::read_to_string(settings_path)
}

/// Schreibt die geänderte settings.json zurück.
pub fn write_settings_file(settings_path: &str, content: &str) -> Result<(), std::io::Error> {
    fs::write(settings_path, content)
}

pub fn create_settings_backup(settings_path: &str) -> Result<String, std::io::Error> {
    let path = Path::new(settings_path);
    let dir = path.parent().unwrap_or(Path::new("."));
    let base = path.file_name().unwrap().to_string_lossy();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let prefix = format!("{}.backup-{}-", base, timestamp);
    let mut sequence = 0u64;
    loop {
        let backup_path = dir.join(format!("{}{}", prefix, sequence));
        if !backup_path.exists() {
            fs::copy(settings_path, &backup_path)?;
            return Ok(backup_path.to_string_lossy().to_string());
        }
        sequence += 1;
    }
}

pub fn list_settings_backups(settings_path: &str) -> Vec<SettingsBackup> {
    let path = Path::new(settings_path);
    let dir = path.parent().unwrap_or(Path::new("."));
    let base = path.file_name().unwrap().to_string_lossy();
    let prefix = format!("{}.backup-", base);
    let mut backups: Vec<SettingsBackup> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(rest) = name.strip_prefix(&prefix) else {
                continue;
            };
            let Some((ts_str, _seq_str)) = rest.split_once('-') else {
                continue;
            };
            let Ok(ts) = ts_str.parse::<u64>() else {
                continue;
            };
            let full = dir.join(&name);
            if full.metadata().map(|m| m.is_file()).unwrap_or(false) {
                backups.push(SettingsBackup {
                    path: full.to_string_lossy().to_string(),
                    created_at: ts,
                });
            }
        }
    }
    backups.sort_by_key(|left| std::cmp::Reverse(left.created_at));
    backups
}

pub fn restore_settings_backup(settings_path: &str, backup_path: &str) -> Result<String, String> {
    let backups = list_settings_backups(settings_path);
    if !backups.iter().any(|b| b.path == backup_path) {
        return Err("Backup not found for this settings file.".to_string());
    }

    let content = fs::read_to_string(backup_path).map_err(|e| e.to_string())?;
    // Validate that the backup is valid JSONC before touching the live file.
    let parsed = jsonc_parser::parse_to_serde_value(&content, &Default::default())
        .map_err(|_| INVALID_SETTINGS_MESSAGE.to_string())?
        .ok_or_else(|| INVALID_SETTINGS_MESSAGE.to_string())?;
    if !parsed.is_object() {
        return Err(INVALID_SETTINGS_MESSAGE.to_string());
    }

    let safety_backup_path = create_settings_backup(settings_path).map_err(|e| e.to_string())?;
    write_settings_file(settings_path, &content).map_err(|e| e.to_string())?;
    Ok(safety_backup_path)
}

/// Wendet eine Änderung an der settings.json an. Kommentare und Formatierung
/// werden so weit wie möglich erhalten.
///
/// `json_path` ist der Pfad im JSON, z. B. `["profiles", "defaults", "opacity"]`.
/// Numerische Segmente adressieren Array-Indizes, z. B. `["profiles", "list", "0", "font", "face"]`.
/// Wenn `value` ist `null`, wird die Eigenschaft entfernt.
pub fn set_setting(content: &str, json_path: &[&str], value: &Value) -> Result<String, String> {
    if json_path.is_empty() {
        return Err("empty json path".to_string());
    }

    let root = CstRootNode::parse(content, &ParseOptions::default())
        .map_err(|_| INVALID_SETTINGS_MESSAGE.to_string())?;
    let root_object = root
        .object_value()
        .ok_or_else(|| INVALID_SETTINGS_MESSAGE.to_string())?;

    let last_index = json_path.len() - 1;
    let mut current = CstContainer::Object(root_object);

    for (i, segment) in json_path[..last_index].iter().enumerate() {
        let next_is_index = json_path
            .get(i + 1)
            .map(|s| s.parse::<usize>().is_ok())
            .unwrap_or(false);
        current = descend_or_create(current, segment, next_is_index)?;
    }

    let last = json_path[last_index];
    set_or_remove_at(current, last, value)?;

    Ok(root.to_string())
}

#[derive(Clone)]
enum CstContainer {
    Object(CstObject),
    Array(CstArray),
}

fn descend_or_create(
    current: CstContainer,
    segment: &str,
    next_is_index: bool,
) -> Result<CstContainer, String> {
    match current {
        CstContainer::Object(obj) => {
            if segment.parse::<usize>().is_ok() {
                return Err(format!(
                    "expected object segment, got array index: {}",
                    segment
                ));
            }

            if let Some(prop) = obj.get(segment) {
                match prop.value() {
                    Some(CstNode::Container(jsonc_parser::cst::CstContainerNode::Object(
                        child,
                    ))) => Ok(CstContainer::Object(child)),
                    Some(CstNode::Container(jsonc_parser::cst::CstContainerNode::Array(child))) => {
                        Ok(CstContainer::Array(child))
                    }
                    Some(_) | None => {
                        let input = if next_is_index {
                            CstInputValue::Array(Vec::new())
                        } else {
                            CstInputValue::Object(Vec::new())
                        };
                        prop.set_value(input);
                        prop_to_container(&prop, next_is_index)
                    }
                }
            } else {
                let input = if next_is_index {
                    CstInputValue::Array(Vec::new())
                } else {
                    CstInputValue::Object(Vec::new())
                };
                obj.append(segment, input);
                let prop = obj.get(segment).ok_or_else(|| {
                    format!("failed to create settings path segment: {}", segment)
                })?;
                prop_to_container(&prop, next_is_index)
            }
        }
        CstContainer::Array(arr) => {
            let index = segment
                .parse::<usize>()
                .map_err(|_| format!("expected array index segment: {}", segment))?;
            let elements = arr.elements();
            let Some(node) = elements.get(index).cloned() else {
                return Err(format!("settings path segment not found: {}", segment));
            };
            match node {
                CstNode::Container(jsonc_parser::cst::CstContainerNode::Object(child)) => {
                    Ok(CstContainer::Object(child))
                }
                CstNode::Container(jsonc_parser::cst::CstContainerNode::Array(child)) => {
                    Ok(CstContainer::Array(child))
                }
                _ => {
                    let input = if next_is_index {
                        CstInputValue::Array(Vec::new())
                    } else {
                        CstInputValue::Object(Vec::new())
                    };
                    node.remove();
                    arr.insert(index, input);
                    let elements = arr.elements();
                    let node = elements.get(index).cloned().ok_or_else(|| {
                        format!("failed to create settings path segment: {}", segment)
                    })?;
                    node_to_container(node, next_is_index)
                }
            }
        }
    }
}

fn set_or_remove_at(current: CstContainer, last: &str, value: &Value) -> Result<(), String> {
    match current {
        CstContainer::Object(obj) => {
            if last.parse::<usize>().is_ok() {
                return Err(format!(
                    "expected object segment, got array index: {}",
                    last
                ));
            }
            match value {
                Value::Null => {
                    if let Some(prop) = obj.get(last) {
                        prop.remove();
                    }
                }
                _ => {
                    let cst_value = to_cst_input(value);
                    if let Some(prop) = obj.get(last) {
                        set_prop_value_in_place(&prop, value, cst_value);
                    } else {
                        obj.append(last, cst_value);
                    }
                }
            }
        }
        CstContainer::Array(arr) => {
            let index = last
                .parse::<usize>()
                .map_err(|_| format!("expected array index segment: {}", last))?;
            let elements = arr.elements();
            let Some(node) = elements.get(index).cloned() else {
                return Err(format!("settings path segment not found: {}", last));
            };
            match value {
                Value::Null => {
                    node.remove();
                }
                _ => {
                    if !set_node_value_in_place(&node, value) {
                        let cst_value = to_cst_input(value);
                        node.remove();
                        arr.insert(index, cst_value);
                    }
                }
            }
        }
    }
    Ok(())
}

fn prop_to_container(
    prop: &jsonc_parser::cst::CstObjectProp,
    expect_array: bool,
) -> Result<CstContainer, String> {
    if expect_array {
        prop.array_value()
            .map(CstContainer::Array)
            .ok_or_else(|| "expected array container".to_string())
    } else {
        prop.object_value()
            .map(CstContainer::Object)
            .ok_or_else(|| "expected object container".to_string())
    }
}

fn node_to_container(node: CstNode, expect_array: bool) -> Result<CstContainer, String> {
    match node {
        CstNode::Container(jsonc_parser::cst::CstContainerNode::Object(o)) if !expect_array => {
            Ok(CstContainer::Object(o))
        }
        CstNode::Container(jsonc_parser::cst::CstContainerNode::Array(a)) if expect_array => {
            Ok(CstContainer::Array(a))
        }
        _ => Err(if expect_array {
            "expected array container".to_string()
        } else {
            "expected object container".to_string()
        }),
    }
}

fn set_prop_value_in_place(
    prop: &jsonc_parser::cst::CstObjectProp,
    value: &Value,
    cst_value: CstInputValue,
) {
    let updated_in_place = match prop.value() {
        Some(CstNode::Leaf(CstLeafNode::StringLit(string_lit)))
            if matches!(value, Value::String(_)) =>
        {
            string_lit.set_raw_value(serde_json::to_string(value).expect("string serialization"));
            true
        }
        Some(CstNode::Leaf(CstLeafNode::NumberLit(number_lit)))
            if matches!(value, Value::Number(_)) =>
        {
            number_lit.set_raw_value(value.as_number().unwrap().to_string());
            true
        }
        Some(CstNode::Leaf(CstLeafNode::BooleanLit(boolean_lit)))
            if matches!(value, Value::Bool(_)) =>
        {
            boolean_lit.set_value(value.as_bool().unwrap());
            true
        }
        _ => false,
    };
    if !updated_in_place {
        prop.set_value(cst_value);
    }
}

fn set_node_value_in_place(node: &CstNode, value: &Value) -> bool {
    match node {
        CstNode::Leaf(CstLeafNode::StringLit(string_lit)) if matches!(value, Value::String(_)) => {
            string_lit.set_raw_value(serde_json::to_string(value).expect("string serialization"));
            true
        }
        CstNode::Leaf(CstLeafNode::NumberLit(number_lit)) if matches!(value, Value::Number(_)) => {
            number_lit.set_raw_value(value.as_number().unwrap().to_string());
            true
        }
        CstNode::Leaf(CstLeafNode::BooleanLit(boolean_lit)) if matches!(value, Value::Bool(_)) => {
            boolean_lit.set_value(value.as_bool().unwrap());
            true
        }
        _ => false,
    }
}

/// Konvertiert einen `serde_json::Value` in einen CST-Eingabewert.
fn to_cst_input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(arr) => CstInputValue::Array(arr.iter().map(to_cst_input).collect()),
        Value::Object(map) => CstInputValue::Object(
            map.iter()
                .map(|(key, val)| (key.clone(), to_cst_input(val)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_set_setting_preserves_comments() {
        let content = r##"{
    // comment
    "profiles": {
        "defaults": {
            "background": "#000000"
        }
    }
}"##;
        let result = set_setting(
            content,
            &["profiles", "defaults", "background"],
            &Value::String("#2E3440".to_string()),
        );
        assert!(result.is_ok());
        let out = result.unwrap();
        assert!(out.contains("// comment"));
        assert!(out.contains("\"#2E3440\""));
    }

    #[test]
    fn test_set_setting_invalid_jsonc_errors() {
        let result = set_setting("{ bad jsonc }", &["a"], &Value::from(1));
        assert!(result.is_err());
    }

    #[test]
    fn test_set_setting_removes_null_value() {
        let content = r##"{
    "profiles": {
        "defaults": {
            "background": "#000000"
        }
    }
}"##;
        let result = set_setting(
            content,
            &["profiles", "defaults", "background"],
            &Value::Null,
        );
        assert!(result.is_ok());
        let out = result.unwrap();
        assert!(!out.contains("background"));
    }

    #[test]
    fn test_set_setting_array_index_and_create_missing_font_object() {
        let content = r##"{
    // keep
    "profiles": {
        "list": [
            { "guid": "{a}", "name": "PowerShell" }
        ]
    }
}"##;
        let out = set_setting(
            content,
            &["profiles", "list", "0", "font", "face"],
            &Value::String("Cascadia Code".to_string()),
        )
        .unwrap();
        assert!(out.contains("// keep"));
        assert!(out.contains("\"face\""));
        assert!(out.contains("Cascadia Code"));
    }

    #[test]
    fn test_set_setting_creates_missing_intermediate_defaults() {
        let content = r##"{ "profiles": { "defaults": {} } }"##;
        let out = set_setting(
            content,
            &["profiles", "defaults", "font", "face"],
            &Value::String("Consolas".to_string()),
        )
        .unwrap();
        assert!(out.contains("\"font\""));
        assert!(out.contains("\"face\""));
        assert!(out.contains("Consolas"));
    }
}

/// Returns the index of the default profile in profiles.list, if resolvable.
pub fn get_default_profile_index(content: &str) -> Option<usize> {
    let parsed: serde_json::Value =
        jsonc_parser::parse_to_serde_value(content, &Default::default()).ok()??;
    let guid = parsed.get("defaultProfile")?.as_str()?;
    let list = parsed.get("profiles")?.get("list")?.as_array()?;
    list.iter()
        .position(|p| p.get("guid").and_then(|g| g.as_str()) == Some(guid))
}
