use pimpt::wtsettings::{create_settings_backup, restore_settings_backup, set_setting};
use serde_json::json;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_set_setting_preserves_comments() {
    let content = "{\n    // comment\n    \"profiles\": {\n        \"defaults\": {\n            \"background\": \"#000000\"\n        }\n    }\n}";
    let result = set_setting(
        content,
        &["profiles", "defaults", "background"],
        &json!("#2E3440"),
    );
    assert!(result.is_ok());
    let out = result.unwrap();
    assert!(out.contains("// comment"));
    assert!(out.contains("\"#2E3440\""));
}

#[test]
fn test_set_setting_invalid_jsonc_errors() {
    let result = set_setting("{ bad jsonc }", &["a"], &json!(1));
    assert!(result.is_err());
}

#[test]
fn test_restore_invalid_backup_errors_no_change() {
    let dir = tempdir().unwrap();
    let settings_path = dir.path().join("settings.json");
    fs::write(&settings_path, "{\n  \"profiles\": {}\n}").unwrap();
    let backup_path = create_settings_backup(settings_path.to_str().unwrap()).unwrap();
    fs::write(&backup_path, "{ not valid jsonc").unwrap();

    let err = restore_settings_backup(settings_path.to_str().unwrap(), &backup_path);
    assert!(err.is_err());
    let current = fs::read_to_string(&settings_path).unwrap();
    assert!(current.contains("\"profiles\""));
}

#[test]
fn test_restore_rejects_unlisted_backup_path() {
    let dir = tempdir().unwrap();
    let settings_path = dir.path().join("settings.json");
    let backup_path = dir.path().join("other.json");
    fs::write(&settings_path, "{\n  \"profiles\": {}\n}").unwrap();
    fs::write(&backup_path, "{\n  \"profiles\": {\"defaults\":{}} }\n").unwrap();

    let err = restore_settings_backup(
        settings_path.to_str().unwrap(),
        backup_path.to_str().unwrap(),
    );
    assert!(err.is_err());
}
