use crate::settings::{SettingValue, SETTINGS};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct SummarySection {
    pub group: String,
    pub rows: Vec<(String, String)>,
}

pub fn normalize_hex(value: &str) -> String {
    let trimmed = value.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    format!("#{}", hex.to_uppercase())
}

pub fn build_summary_sections(answers: &HashMap<String, SettingValue>) -> Vec<SummarySection> {
    let mut sections: Vec<SummarySection> = Vec::new();
    for setting in SETTINGS {
        let Some(value) = answers.get(setting.id) else {
            continue;
        };
        if sections.last().map(|s| s.group.as_str()) != Some(setting.group.as_str()) {
            sections.push(SummarySection {
                group: setting.group.as_str().to_string(),
                rows: Vec::new(),
            });
        }
        if let Some(section) = sections.last_mut() {
            section
                .rows
                .push((setting.label.to_string(), (setting.summarize)(value)));
        }
    }
    sections
}
