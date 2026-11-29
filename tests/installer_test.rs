use pimpt::installer::{apply_settings, ApplyOptions};
use std::collections::HashMap;

#[test]
fn test_apply_settings_missing_path_warns_and_skips() {
    let result = apply_settings(&HashMap::new(), None, &ApplyOptions::default());
    assert!(result.is_ok());
}
