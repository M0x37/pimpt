use pimpt::settings::{self, SettingGroup};

#[test]
fn test_settings_catalog_has_expected_ids() {
    let ids: Vec<&str> = settings::SETTINGS.iter().map(|s| s.id).collect();
    assert!(ids.contains(&"transparency"));
    assert!(ids.contains(&"background"));
    assert!(ids.contains(&"fontFace"));
    assert!(ids.contains(&"terminalIcons"));
    assert!(ids.contains(&"historyPreview"));
    assert_eq!(settings::BACKGROUND_CUSTOM, "custom");
}

#[test]
fn test_settings_groups_are_correct() {
    let transparency = settings::SETTINGS
        .iter()
        .find(|s| s.id == "transparency")
        .expect("transparency setting exists");
    assert_eq!(transparency.group, SettingGroup::Appearance);
    assert_eq!(
        transparency.json_path,
        Some(&["profiles", "defaults", "opacity"] as &[&str])
    );

    let color_scheme = settings::SETTINGS
        .iter()
        .find(|s| s.id == "colorScheme")
        .expect("colorScheme setting exists");
    assert_eq!(color_scheme.group, SettingGroup::Colors);
}

#[test]
fn test_normalize_hex() {
    assert_eq!(settings::normalize_hex("#2e3440"), "#2E3440");
    assert_eq!(settings::normalize_hex("2E3440"), "#2E3440");
    assert_eq!(settings::normalize_hex("  #2e3440  "), "#2E3440");
}

#[test]
fn test_on_off_summarize() {
    use pimpt::settings::SettingValue;
    assert_eq!(
        settings::on_off(&SettingValue::Bool(true)),
        "Enabled".to_string()
    );
    assert_eq!(
        settings::on_off(&SettingValue::Bool(false)),
        "Disabled".to_string()
    );
    assert_eq!(
        settings::on_off(&SettingValue::Str("true".to_string())),
        "Disabled".to_string()
    );
}

#[test]
fn test_summarize_transparency() {
    use pimpt::settings::SettingValue;
    let cases: Vec<(SettingValue, &str)> = vec![
        (SettingValue::Str("off".to_string()), "Off"),
        (
            SettingValue::Str("0".to_string()),
            "Fully transparent content",
        ),
        (SettingValue::Str("80".to_string()), "Acrylic · 80% opacity"),
    ];
    for (value, expected) in cases {
        assert_eq!(
            (settings::SETTINGS[0].summarize)(&value),
            expected.to_string(),
            "transparency summarize mismatch for {:?}",
            value
        );
    }
}

#[test]
fn test_summarize_background_custom() {
    use pimpt::settings::SettingValue;
    let background = settings::SETTINGS
        .iter()
        .find(|s| s.id == "background")
        .expect("background setting exists");
    assert_eq!(
        (background.summarize)(&SettingValue::Str("#2E3440".to_string())),
        "Nord (#2E3440)".to_string()
    );
    assert_eq!(
        (background.summarize)(&SettingValue::Str("keep".to_string())),
        "Keep current".to_string()
    );
    assert_eq!(
        (background.summarize)(&SettingValue::Str("#123456".to_string())),
        "Custom (#123456)".to_string()
    );
}
