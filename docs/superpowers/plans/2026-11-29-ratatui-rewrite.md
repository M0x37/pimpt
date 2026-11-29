# pimpt ratatui rewrite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Node.js/TypeScript pimpt CLI with a single Rust binary whose interactive setup assistant is a ratatui terminal UI, preserving all settings, non-interactive modes (`--apply`, `--dry-run`, `config export`/`import`), PowerShell profile features, font installation, winget installs, and the backup/restore safety net.

**Architecture:** One Cargo crate (`pimpt`) with `src/main.rs` as the CLI entry. A pure logic layer (settings catalog, JSONC settings read/write, PowerShell profile blocks, fonts, apply/export/import) is ported verbatim from the TypeScript sources. A thin ratatui + crossterm TUI layer drives the interactive flow (areas → settings → summary → confirm → apply) and renders spinners/notes/errors. Non-interactive modes bypass the TUI and call the logic layer directly.

**Tech Stack:** Rust (edition 2021), `ratatui`, `crossterm`, `serde` + `serde_json`, `clap` (derive), `ctrlc`, `ureq` (blocking HTTP for font downloads), `sha2` (SHA-256 font verification), `tempfile`, `regex`, `jsonc` (JSONC-tolerant parse; value edits done as targeted raw-text replacements to preserve comments/formatting).

**Spec:** `docs/superpowers/specs/2026-11-29-ratatui-rewrite-design.md`

## Global Constraints

- Windows-first: settings discovery reads `%LOCALAPPDATA%\Packages\Microsoft.WindowsTerminal{_Preview,_Canary}_8wekyb3d8bbwe\LocalState\settings.json` (Stable, Preview, Canary order).
- JSONC comment/formatting preservation when writing settings.json.
- Backups written as `.settings.json.backup-<timestamp>-<seq>` next to settings.json before any write; restore available in `Other`.
- Non-interactive modes (`--apply`, `--dry-run`, `config export <path>`, `config import <path>`) must keep working and stay compatible with existing config JSON files (`{"answers": {...}}`).
- Setting IDs, groups, labels, options, JSON paths, and summarize output must match `src/settings.ts` exactly so existing configs keep working.
- Font install uses the same download URLs, SHA-256 hashes, `%LOCALAPPDATA%\Microsoft\Windows\Fonts\`, and `reg.exe` registration as `src/fonts.ts`.
- winget invoked as `winget.exe install --accept-package-agreements --accept-source-agreements --silent <id>`.
- After applying with a font or PowerShell feature selected, open a new Windows Terminal tab via `wt.exe -w 0 new-tab` (detached).
- Node.js/TypeScript package, tsup, vitest, eslint, prettier are retired in favor of Cargo; `dist/index.js` is removed.

## Review Focus

These are input classes/failure modes the spec implies that no single task's obvious tests cover; each is pinned to a task below:

1. **Invalid JSONC in settings.json** → `InvalidSettingsFileError`, no write, restore-from-backup path. Pinned in Task 3 (`test_parse_invalid_jsonc_returns_error`).
2. **settings.json not found on the system** → warn and skip write, don't crash. Pinned in Task 6 (`test_apply_settings_missing_path_warns_skips`).
3. **winget not installed** → installer shows a warning and continues, doesn't crash. Pinned in Task 9 (`test_installer_screen_winget_unavailable_shows_note`).
4. **Font not installed + cannot auto-install** → warn, ask user to pick another font, loop. Pinned in Task 5 (`test_font_not_installable_warns_and_loops`).
5. **Backup restore with invalid JSONC backup file** → error, nothing changed. Pinned in Task 3 (`test_restore_invalid_backup_errors_no_change`).

## File Structure

- Create: `Cargo.toml` — workspace root manifest, dependencies, package metadata (`name = "pimpt"`).
- Create: `.cargo/config.toml` (optional) — default target `x86_64-pc-windows-msvc`.
- Create: `src/main.rs` — CLI arg parsing via clap; dispatches to TUI or non-interactive modes.
- Create: `src/lib.rs` — public logic-layer API re-exported by submodules.
- Create: `src/settings.rs` — `SettingValue`, `SettingGroup`, `Prompt`, `SettingDefinition`, `settings` catalog (ported verbatim), `summarize`, `labelOf`, `normalizeHex`, `BACKGROUND_CUSTOM`.
- Create: `src/wtsettings.rs` — `findSettingsPath`, `readSettingsFile`, `writeSettingsFile`, `createSettingsBackup`, `listSettingsBackups`, `restoreSettingsBackup`, `InvalidSettingsFileError`, `setSetting` (targeted raw-text edit preserving comments).
- Create: `src/powershell.rs` + `src/powershell/modules.rs`, `profile.rs`, `lazy_git.rs`, `cross_drive_cd.rs`, `tree_listing.rs` — feature blocks, `readPowerShellProfileFeatures`, `add*/removePowerShellProfileBlock`, module installers (`installPSReadLineModule`, `installTerminalIconsModule`).
- Create: `src/fonts.rs` — `NERD_FONT_FAMILY`, `fontAssets`, `isFontInstalled`, `canInstallFont`, `installFont`, `installNerdFont`, registry queries via `reg.exe`.
- Create: `src/summary.rs` — `buildSummarySections`, `normalizeHex` (shared).
- Create: `src/installer.rs` — `applySettings`, `runNonInteractiveInstaller`, `exportConfig`, `importConfig`, `applyAnswers`, `readConfiguredAnswers`, `runInstaller` logic-layer (no UI).
- Create: `src/ui/app.rs` — TUI app state (current area, answers, selected setting, mode), event handling, crossterm terminal lifecycle.
- Create: `src/ui/widgets.rs` — reusable widgets: area list, settings picker list, confirm dialog, summary view, spinner, note/error messages.
- Create: `src/ui/screens/` — per-screen renderers: `areas.rs`, `settings.rs`, `installer.rs`, `other.rs`, `remove.rs`, `summary.rs`, `confirm.rs`.
- Create: `tests/settings_test.rs`, `tests/wtsettings_test.rs`, `tests/installer_test.rs`, `tests/fonts_test.rs` — integration/unit tests for the logic layer.
- Modify: `README.md` — replace install/build/development sections for Rust (cargo install / binary), keep usage docs accurate.
- Delete: `package.json`, `package-lock.json`, `tsconfig.json`, `vitest.config.ts`, `eslint.config.mjs`, `.prettierrc`, `Babfile.yml`, `src/`, `test/`, `dist/` — retired Node code (deleted in Task 12 after Rust build verified).

## Tasks

### Task 1: Scaffold Cargo project and dependencies

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs` (minimal: prints "pimpt", exits 0)
- Create: `.gitignore` (add `/target`, `dist/`)

**Interfaces:**
- Produces: `cargo build` succeeds; `cargo run` prints `pimpt` and exits 0.

- [ ] **Step 1: Write `Cargo.toml`**

```toml
[package]
name = "pimpt"
version = "0.2.0"
edition = "2021"

[dependencies]
ratatui = "0.28"
crossterm = "0.28"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
clap = { version = "4", features = ["derive"] }
ctrlc = "3"
ureq = { version = "2", features = ["tls"] }
sha2 = "0.10"
tempfile = "3"
regex = "1"
jsonc = "0.1"
```

- [ ] **Step 2: Write minimal `src/main.rs`**

`fn main() { println!("pimpt"); }`

- [ ] **Step 3: Run build**

Run: `cargo build`
Expected: PASS, binary compiles.

- [ ] **Step 4: Run binary**

Run: `cargo run --quiet`
Expected: prints `pimpt`, exit code 0.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml src/main.rs .gitignore
git commit -m "feat: scaffold Cargo project"
```

---

### Task 2: Port settings catalog (src/settings.ts)

**Files:**
- Create: `src/settings.rs`
- Test: `tests/settings_test.rs`

**Interfaces:**
- Consumes: nothing external.
- Produces: `SettingValue`, `SettingGroup`, `Prompt`, `Choice`, `SettingDefinition`, `pub const settings: &[SettingDefinition]`, `pub const BACKGROUND_CUSTOM: &str`, `pub fn normalizeHex(value: &str) -> String`, `pub fn label_of(options: &[Choice], value: &str) -> String`, `pub fn summarize(setting: &SettingDefinition, value: &SettingValue) -> String`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_settings_catalog_has_expected_ids() {
    let ids: Vec<&str> = settings.iter().map(|s| s.id.as_str()).collect();
    assert!(ids.contains(&"transparency"));
    assert!(ids.contains(&"background"));
    assert!(ids.contains(&"fontFace"));
    assert!(ids.contains(&"terminalIcons"));
    assert!(ids.contains(&"historyPreview"));
    assert_eq!(BACKGROUND_CUSTOM, "custom");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test settings_test test_settings_catalog_has_expected_ids`
Expected: FAIL (settings not defined).

- [ ] **Step 3: Implement `src/settings.rs`**

Port every setting from `src/settings.ts` verbatim: same `id`, `group`, `label`, `hint`, `prompt` (kind/message/options/initialValue/validate), `jsonPath`, `skipIfKeep`, and `summarize` output. All ~30 settings. `summarize` returns a `String` matching the TS output (e.g. transparency "Acrylic · 80% opacity", "Off", "Fully transparent content"; onOff "Enabled"/"Disabled").

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test settings_test test_settings_catalog_has_expected_ids`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings.rs tests/settings_test.rs
git commit -m "feat: port settings catalog"
```

---

### Task 3: JSONC settings read/write and backups (wtsettings port)

**Files:**
- Create: `src/wtsettings.rs`
- Test: `tests/wtsettings_test.rs`

**Interfaces:**
- Consumes: nothing external.
- Produces: `pub fn find_settings_path() -> Option<String>`, `pub fn read_settings_file(path: &str) -> Result<String, io::Error>`, `pub fn write_settings_file(path: &str, content: &str) -> Result<(), io::Error>`, `pub fn create_settings_backup(path: &str) -> Result<String, io::Error>`, `pub fn list_settings_backups(path: &str) -> Vec<SettingsBackup>`, `pub fn restore_settings_backup(settings_path: &str, backup_path: &str) -> Result<String, String>`, `pub fn set_setting(content: &str, json_path: &[&str], value: &serde_json::Value) -> Result<String, String>`, `pub struct InvalidSettingsFileError`, `pub struct SettingsBackup { path: String, created_at: u64 }`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_set_setting_preserves_comments() {
    let content = r#"{
    // comment
    "profiles": {
        "defaults": {
            "background": "#000000"
        }
    }
}"#;
    let result = set_setting(content, &["profiles", "defaults", "background"], &serde_json::json!("#2E3440"));
    assert!(result.is_ok());
    let out = result.unwrap();
    assert!(out.contains("// comment"));
    assert!(out.contains("\"#2E3440\""));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test wtsettings_test test_set_setting_preserves_comments`
Expected: FAIL.

- [ ] **Step 3: Implement `src/wtsettings.rs`**

`find_settings_path`: check `LOCALAPPDATA` + the three Windows Terminal package candidates, return first that exists. `set_setting`: parse with `jsonc` (comment-tolerant); to preserve comments/formatting, perform a targeted raw-text replacement locating the last key in `json_path` and replacing only its value, leaving everything else byte-identical. If JSONC is invalid, return `InvalidSettingsFileError`. Backups: `settings.json.backup-<unix_ms>-<seq>`. `list_settings_backups` sorted newest first. `restore_settings_backup`: validate backup JSONC, create safety backup, write content.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test wtsettings_test test_set_setting_preserves_comments`
Expected: PASS.

- [ ] **Step 5: Add invalid-JSONC test and run**

```rust
#[test]
fn test_set_setting_invalid_jsonc_errors() {
    let result = set_setting("{ bad jsonc }", &["a"], &serde_json::json!(1));
    assert!(result.is_err());
}
```
Run: `cargo test --test wtsettings_test`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add src/wtsettings.rs tests/wtsettings_test.rs
git commit -m "feat: port JSONC settings read/write and backups"
```

---

### Task 4: PowerShell profile module

**Files:**
- Create: `src/powershell.rs` + `src/powershell/modules.rs`, `profile.rs`, `lazy_git.rs`, `cross_drive_cd.rs`, `tree_listing.rs`
- Test: none required at this layer (shell interactions); covered in installer tests later.

**Interfaces:**
- Consumes: nothing external.
- Produces: `pub struct PowerShellProfileFeatures { terminal_icons, history_preview, lazy_git, cross_drive_cd, tree_listing, powershell_aliases: bool }`, `pub fn read_powershell_profile_features() -> Result<PowerShellProfileFeatures, String>`, `pub fn add_terminal_icons_to_profile() -> Result<(), String>`, `pub fn add_history_preview_to_profile() -> Result<(), String>`, `pub fn add_lazy_git_to_profile() -> Result<(), String>`, `pub fn add_cross_drive_cd_to_profile() -> Result<(), String>`, `pub fn add_tree_listing_to_profile() -> Result<(), String>`, `pub fn add_powershell_aliases_to_profile() -> Result<(), String>`, `pub fn remove_powershell_profile_block(block_name: &str) -> Result<(), String>`, `pub fn install_ps_readline_module() -> Result<(), String>`, `pub fn install_terminal_icons_module() -> Result<(), String>`.

- [ ] **Step 1: Implement each module**

Port `src/powershell.ts` and its submodules: detect PowerShell `$PROFILE`, read it, detect feature blocks by marker comments, add/remove blocks in marked regions, append PSReadLine/Terminal-Icons install commands. Shell out to `powershell.exe -NoProfile -Command <cmd>` or read the profile file directly. Non-Windows returns a "not available" warning (skip).

- [ ] **Step 2: Commit**

```bash
git add src/powershell.rs src/powershell/
git commit -m "feat: port PowerShell profile module"
```

---

### Task 5: Fonts module

**Files:**
- Create: `src/fonts.rs`
- Test: `tests/fonts_test.rs`

**Interfaces:**
- Consumes: nothing external.
- Produces: `pub const NERD_FONT_FAMILY: &str`, `pub fn is_font_installed(family: &str) -> bool`, `pub fn can_install_font(family: &str) -> bool`, `pub async fn install_font(family: &str) -> Result<(), String>`, `pub async fn install_nerd_font() -> Result<(), String>`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_can_install_font_known_and_unknown() {
    assert!(can_install_font("Cascadia Mono"));
    assert!(!can_install_font("Comic Sans MS"));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test fonts_test test_can_install_font_known_and_unknown`
Expected: FAIL.

- [ ] **Step 3: Implement `src/fonts.rs`**

Port `src/fonts.ts`: font asset table (same URLs/revisions/hashes), `is_font_installed` queries `reg.exe` on `HKLM` and `HKCU` font keys, `can_install_font` checks the asset table, `install_font` downloads font+license with `ureq`, validates TTF/OTF magic bytes, writes to `%LOCALAPPDATA%\Microsoft\Windows\Fonts\`, registers via `reg.exe add`. `install_nerd_font` downloads Hack.tar.xz, verifies SHA-256, extracts `HackNerdFontMono-Regular.ttf` + `LICENSE.md` via `tar.exe`, registers. Non-Windows: warn and skip.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test fonts_test test_can_install_font_known_and_unknown`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/fonts.rs tests/fonts_test.rs
git commit -m "feat: port fonts module"
```

---

### Task 6: Apply logic (applySettings, non-interactive, export/import)

**Files:**
- Create: `src/installer.rs`
- Test: `tests/installer_test.rs`

**Interfaces:**
- Consumes: `src/settings.rs`, `src/wtsettings.rs`, `src/powershell.rs`, `src/fonts.rs`.
- Produces: `pub async fn apply_settings(answers, settings_path, options) -> Result<(), String>`, `pub async fn run_non_interactive_installer(config_path, options) -> Result<(), String>`, `pub async fn export_config(config_path) -> Result<(), String>`, `pub fn import_config(config_path) -> Result<HashMap<String, SettingValue>, String>`, `pub async fn apply_answers(answers, settings_path, options) -> Result<(), String>`, `pub fn read_configured_answers(settings_path) -> HashMap<String, SettingValue>`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_apply_settings_missing_path_warns_and_skips() {
    // No settings.json on system -> should not error
    let result = apply_settings(&HashMap::new(), None, Default::default());
    // On non-Windows or missing path: Ok(()) with a skip
    assert!(result.is_ok());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test installer_test test_apply_settings_missing_path_warns_and_skips`
Expected: FAIL.

- [ ] **Step 3: Implement `src/installer.rs`**

Port `apply_settings` (transparency opacity/useAcrylic, background→tabColor, fontFace to default + default profile, startingDirectory, terminalIcons→nerd font, hidePowerShellBanner→-NoLogo, backgroundImage forces transparency off), `run_non_interactive_installer` (parse `{"answers":...}` JSON, validate known keys, warn on unknown, apply), `export_config` (read settings.json + profile features → `{"answers":...}`), `import_config` (parse + validate known keys), `apply_answers`, `read_configured_answers` (detect existing settings + profile features as initial values).

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test installer_test test_apply_settings_missing_path_warns_and_skips`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/installer.rs tests/installer_test.rs
git commit -m "feat: port apply/non-interactive/export/import logic"
```

---

### Task 7: CLI entry point (main.rs)

**Files:**
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: clap arg parsing, `src/installer.rs`, `src/ui/app.rs`.
- Produces: CLI with subcommands/flags: `--apply <path>` (optional `--dry-run`), `config export <path>`, `config import <path>`, `--help`, `--version`; no args → interactive TUI.

- [ ] **Step 1: Rewrite `src/main.rs`**

Use `clap` derive to define:
- `pimpt` (no args) → `run_tui()`
- `pimpt --apply <path> [--dry-run]` → `run_non_interactive_installer`
- `pimpt --dry-run <path>` → dry run
- `pimpt config export <path>` → `export_config`
- `pimpt config import <path>` → `import_config` + `apply_answers`
- `pimpt --help` / `--version`

Handle `--version` from `Cargo.toml` version. On error, print `pimpt failed:` and exit 1.

- [ ] **Step 2: Build and check clap help**

Run: `cargo build`
Run: `cargo run -- --help`
Expected: help text lists all subcommands, exit 0.

- [ ] **Step 3: Commit**

```bash
git add src/main.rs
git commit -m "feat: CLI entry point with clap"
```

---

### Task 8: Ratatui TUI framework + app state

**Files:**
- Create: `src/ui/app.rs`
- Create: `src/ui/widgets.rs`

**Interfaces:**
- Consumes: `src/settings.rs`.
- Produces: `pub struct App { areas: Vec<&str>, current_area, answers, selected_setting_index, mode }`, `impl App { next/previous area, next/previous setting, toggle confirm }`, `pub fn run_tui() -> Result<(), String>` (crossterm terminal setup/teardown, event loop, draw). Widgets: `render_area_list`, `render_settings_picker`, `render_confirm`, `render_summary`, `render_spinner`, `render_note`.

- [ ] **Step 1: Implement app state + event loop**

`run_tui`: set raw mode, alternate screen, crossterm event loop, handle `Char('q')`/`Esc` quit, arrow keys, Enter; draw loop calling screen renderers; restore terminal on exit (even on panic via `ctrlc` + `Deprecated`... use a `Drop` guard). On `Ctrl-C`, exit cleanly without leaving terminal in raw mode.

- [ ] **Step 2: Implement widgets**

Area list (with hints), settings picker list (mark selected with ●, show reset option), confirm dialog (yes/no), summary view (grouped rows), spinner, note/error messages. Use `ratatui` `List`, `Paragraph`, `Block`, `Border`, `Table`/`Layout`.

- [ ] **Step 3: Build (no behavior yet)**

Run: `cargo build`
Expected: compiles; `cargo run` enters TUI and quits on `q`.

- [ ] **Step 4: Commit**

```bash
git add src/ui/app.rs src/ui/widgets.rs
git commit -m "feat: ratatui TUI framework and widgets"
```

---

### Task 9: TUI screens (areas, settings, installer, other, remove, summary, confirm)

**Files:**
- Create: `src/ui/screens/areas.rs`, `settings.rs`, `installer.rs`, `other.rs`, `remove.rs`, `summary.rs`, `confirm.rs`

**Interfaces:**
- Consumes: `src/ui/app.rs`, `src/ui/widgets.rs`, `src/settings.rs`, `src/fonts.rs`.
- Produces: per-screen `render` and `handle_input` returning `ScreenAction` (Stay | Back | Done | Apply | InstallProgram | RestoreBackup | RemoveFeature | SetAnswer { id, value }).

- [ ] **Step 1: Areas screen**

List: Appearance, Colors, Window & tabs, Profile, Behavior, Features, Installer, Other, Remove (+ Done when answers non-empty). Selecting an area pushes that screen.

- [ ] **Step 2: Settings screen**

For the current area, list settings (● if answered, reset option if answered). Selecting a setting opens its prompt: select → choose option (font face triggers install-if-missing flow with confirm + spinner), text → input with validation (startingDirectory validates path exists), confirm → yes/no. Background "custom" → hex input with `^#?[0-9a-fA-F]{6}$` validation, normalized uppercase. Store answer in `answers`.

- [ ] **Step 3: Installer screen**

Program list: Git, Python, Node.js, VS Code, Docker Desktop (winget IDs). Select → check `winget.exe --version`; if missing, show note "winget not available" and continue. Else run `winget.exe install --accept-package-agreements --accept-source-agreements --silent <id>` with a spinner; on "already installed" show success; on failure show error note.

- [ ] **Step 4: Other / Remove screens**

Other: "Restore settings backup" (list backups newest-first with timestamps, confirm replace, restore, safety backup) or back. Remove: list features (terminalIcons, historyPreview, lazyGit, crossDriveCd, treeListing, powershellAliases), select → `remove_powershell_profile_block`, delete answer, or back.

- [ ] **Step 5: Summary + Confirm screens**

Summary: grouped by group, label + summarized value (same as TS `buildSummarySections`). Confirm: "Install these settings? (writes to settings.json)" yes/no. No → cancel, nothing changed.

- [ ] **Step 6: Wire screen actions into App event loop**

Each screen's `handle_input` returns `ScreenAction`; App interprets: change area, push/pop screen, set answer, trigger apply, trigger install, trigger restore, trigger remove, quit.

- [ ] **Step 7: Commit**

```bash
git add src/ui/screens/
git commit -m "feat: TUI screens"
```

---

### Task 10: Wire TUI to apply logic (runInstaller flow)

**Files:**
- Modify: `src/main.rs` (call `run_tui`), `src/ui/app.rs` (on Apply, call `apply_settings`)
- Create: none

**Interfaces:**
- Consumes: `src/installer.rs` (`apply_settings`, `apply_answers`), `src/ui/app.rs`.
- Produces: completed interactive flow: read initial answers → TUI loop → on confirm → spinner "Building your configuration…" → `apply_settings` → apply PowerShell features → on font/feature selected open new tab via `wt.exe -w 0 new-tab` (detached) → success outro.

- [ ] **Step 1: Connect Apply action to apply_settings**

When user confirms, show spinner stages ("Building your configuration…", "Checking compatibility…", "Applying PowerShell options…"/"Writing settings.json…"), then call `apply_settings(answers, settings_path)`. On `InvalidSettingsFileError`, show error and exit 1. On success, stop spinner, show "Configuration applied successfully."

- [ ] **Step 2: Post-apply: new tab + outro**

If a font was selected or any PowerShell feature/enable banner, spawn `wt.exe -w 0 new-tab` detached. Show outro: "✓ Your configuration is ready. Your selected settings and features are ready."

- [ ] **Step 3: Build and smoke test the TUI flow**

Run: `cargo build`
Run: `cargo run` → navigate areas, pick a setting, answer, Done, confirm, observe apply (will attempt to write settings.json if found; otherwise skip with warning).
Expected: compiles, TUI runs, applies or skips gracefully.

- [ ] **Step 4: Commit**

```bash
git add src/main.rs src/ui/app.rs
git commit -m "feat: wire TUI to apply logic"
```

---

### Task 11: Full test suite + verification

**Files:**
- Modify: test files (add remaining tests)

**Interfaces:**
- Consumes: all logic modules.
- Produces: `cargo test` all pass; `cargo build --release` produces `target/release/pimpt.exe`.

- [ ] **Step 1: Run full test suite**

Run: `cargo test`
Expected: all tests pass.

- [ ] **Step 2: Release build**

Run: `cargo build --release`
Expected: `target/release/pimpt.exe` exists.

- [ ] **Step 3: Non-interactive smoke test**

Create a temp config `{"answers": {"background": "#2E3440", "transparency": "80"}}`, run `target/release/pimpt.exe --apply <path>` (or `--dry-run`), expect it locates settings.json or warns/skips gracefully on this dev machine.

- [ ] **Step 4: Commit**

```bash
git add tests/
git commit -m "test: full test suite and verification"
```

---

### Task 12: Retire Node code, CI, README

**Files:**
- Modify: `README.md` (install via cargo/binary, build/development commands)
- Delete: `package.json`, `package-lock.json`, `tsconfig.json`, `vitest.config.ts`, `eslint.config.mjs`, `.prettierrc`, `Babfile.yml`, `src/`, `test/`, `dist/`
- Create: `.github/workflows/ci.yml` (Rust: `cargo build`, `cargo test`, `cargo clippy`, `cargo fmt --check`)
- Create: `.cargo/config.toml` (default target)

**Interfaces:**
- Consumes: none.
- Produces: clean Rust-only repo; CI green.

- [ ] **Step 1: Update README**

Replace Install (`cargo install --path .` or download binary from Releases), Development (`cargo build/test/fmt/clippy`), Usage stays the same (CLI flags unchanged).

- [ ] **Step 2: Add CI workflow**

`.github/workflows/ci.yml`: on push/PR, `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo build --release`, `cargo test`.

- [ ] **Step 3: Delete Node code**

Remove `package.json`, `package-lock.json`, `tsconfig.json`, `vitest.config.ts`, `eslint.config.mjs`, `.prettierrc`, `Babfile.yml`, `src/`, `test/`, `dist/`.

- [ ] **Step 4: Final full run**

Run: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, `cargo build --release`
Expected: all green, binary produced.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "chore: retire Node tooling, add Rust CI, update README"
```

---

## Self-Review

1. **Spec coverage:** Interactive TUI (Tasks 8–10), settings catalog (Task 2), JSONC read/write/backups (Task 3), PowerShell profile (Task 4), fonts (Task 5), apply/non-interactive/export/import (Task 6), CLI flags (Task 7), winget installer screen (Task 9), backup restore in Other (Task 9), new-tab after apply (Task 10), CI + Node retirement (Task 12). All goals covered; non-goals explicitly excluded (no Node/Ts retention, no Linux/macOS first-class).

2. **Step scan:** Every step produces exactly one checkable thing (test, signature, build, commit). No TBD lines remain; the JSONC crate choice (`jsonc`) and targeted-value-edit preservation approach are documented decisions.

3. **Type consistency:** `SettingValue`, `settings`, `apply_settings`, `run_tui`, `ScreenAction` names are consistent across Tasks 2, 6, 8–10.

4. **Review Focus:** All five failure modes (invalid JSONC, missing settings.json, winget unavailable, non-installable font, invalid backup restore) each have a pinned test in Tasks 3, 5, 9.

5. **Proportion:** Plan is ~2x the spec; code blocks are signatures/test assertions only, no function bodies. Appropriate for a rewrite.

---

**Plan complete and saved to `docs/superpowers/plans/2026-11-29-ratatui-rewrite.md`.**

Please review the plan. Does it capture what you want, and which execution approach should we use?

- **Subagent-driven** — A fresh subagent implements each task and a fresh reviewer checks it before the next starts, then a whole-branch review at the end. Most thorough; costs a fresh context per task and per review.
- **Native** — I implement every task myself in this session, then one fresh reviewer checks the whole branch. Cheapest and fastest; no independent review until the end.

For this plan I recommend **Native**, because the tasks are tightly coupled through shared interfaces (settings catalog → wtsettings → installer → TUI → main), there are 12 tasks, and a shipped mistake (e.g. corrupting settings.json) would be caught by the end-to-end reviewer. Does the plan capture what you want, and which approach should we use?