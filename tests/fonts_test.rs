use pimpt::fonts::can_install_font;

#[test]
fn test_can_install_font_known_and_unknown() {
    assert!(can_install_font("Cascadia Mono"));
    assert!(can_install_font("Hack"));
    assert!(!can_install_font("Comic Sans MS"));
}
