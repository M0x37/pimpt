//! Windows PowerShell profile manipulation.
//!
//! Ported from `src/powershell/profile.ts`. Blocks are wrapped in pimpt
//! begin/end markers so they can be detected, added, and removed later.

use crate::powershell::shell::{
    run_powershell, run_powershell_captured, run_powershell_captured_with_operation,
};
use base64::Engine;

/// UTF-16LE encode a string, then base64-encode it (mirrors Node's
/// `Buffer.from(str, 'utf16le').toString('base64')`).
fn base64_utf16le(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn begin_marker(feature: &str) -> String {
    format!("{} >>>", feature_marker_prefix(feature))
}

fn end_marker(feature: &str) -> String {
    format!("{} <<<", feature_marker_prefix(feature))
}

fn feature_marker_prefix(feature: &str) -> String {
    format!("# >>> pimpt {}", feature)
}

/// Appends a marked block of commands to the current user's PowerShell profile
/// if the begin marker isn't already present.
pub fn add_powershell_profile_block(
    feature: &str,
    commands: &[&str],
    operation: &str,
) -> Result<(), String> {
    let begin = begin_marker(feature);
    let end = end_marker(feature);
    let mut block = begin.clone();
    for command in commands {
        block.push_str("\r\n");
        block.push_str(command);
    }
    block.push_str("\r\n");
    block.push_str(&end);

    let encoded_marker = base64_utf16le(&begin);
    let encoded_block = base64_utf16le(&block);

    let script = ADD_BLOCK_TEMPLATE
        .replace("ENCODED_MARKER", &encoded_marker)
        .replace("ENCODED_BLOCK", &encoded_block);
    run_powershell(&script, operation)
}

/// Removes a marked block from the current user's PowerShell profile.
pub fn remove_powershell_profile_block(feature: &str) -> Result<bool, String> {
    let begin = begin_marker(feature);
    let end = end_marker(feature);
    let encoded_begin = base64_utf16le(&begin);
    let encoded_end = base64_utf16le(&end);

    let script = REMOVE_BLOCK_TEMPLATE
        .replace("ENCODED_BEGIN", &encoded_begin)
        .replace("ENCODED_END", &encoded_end);
    let operation = format!(
        "Removing pimpt {} from the Windows PowerShell profile",
        feature
    );
    let out = run_powershell_captured_with_operation(&script, &operation)?;
    Ok(out.trim() == "removed")
}

pub fn remove_powershell_profile_blocks(features: &[&str]) -> Result<bool, String> {
    let mut removed = false;
    for feature in features {
        if remove_powershell_profile_block(feature)? {
            removed = true;
        }
    }
    Ok(removed)
}

const ADD_BLOCK_TEMPLATE: &str = r#"$ErrorActionPreference = 'Stop'
$profilePath = $PROFILE.CurrentUserCurrentHost
$profileDirectory = Split-Path -Parent $profilePath
if (-not (Test-Path -LiteralPath $profileDirectory)) {
  New-Item -ItemType Directory -Path $profileDirectory -Force | Out-Null
}

$profileContent = ''
if (Test-Path -LiteralPath $profilePath) {
  $profileContent = Get-Content -LiteralPath $profilePath -Raw
}

$beginMarker = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('ENCODED_MARKER'))
if ($profileContent -notmatch [regex]::Escape($beginMarker)) {
  if (-not (Test-Path -LiteralPath $profilePath)) {
    New-Item -ItemType File -Path $profilePath -Force | Out-Null
  }

  $encoding = 'Default'
  $bytes = [System.IO.File]::ReadAllBytes($profilePath)
  if ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFF -and $bytes[1] -eq 0xFE) {
    $encoding = 'Unicode'
  } elseif ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFE -and $bytes[1] -eq 0xFF) {
    $encoding = 'BigEndianUnicode'
  } elseif ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) {
    $encoding = 'UTF8'
  }

  $profileBlock = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('ENCODED_BLOCK'))
  $newline = [Environment]::NewLine
  $separator = if ($profileContent.Length -gt 0 -and -not $profileContent.EndsWith([string][char]10)) { $newline } else { '' }
  Add-Content -LiteralPath $profilePath -Encoding $encoding -Value "$separator$profileBlock"
}
"#;

const REMOVE_BLOCK_TEMPLATE: &str = r#"$ErrorActionPreference = 'Stop'
$profilePath = $PROFILE.CurrentUserCurrentHost
if (-not (Test-Path -LiteralPath $profilePath)) { exit 0 }
$content = Get-Content -LiteralPath $profilePath -Raw
$begin = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('ENCODED_BEGIN'))
$end = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('ENCODED_END'))
$beginIdx = $content.IndexOf($begin)
$endIdx = $content.IndexOf($end)
if ($beginIdx -ge 0 -and $endIdx -ge 0) {
  $endIdx = $endIdx + $end.Length
  $newContent = ($content.Substring(0, $beginIdx) + $content.Substring($endIdx)).TrimStart([char]10, [char]13)
  Set-Content -LiteralPath $profilePath -Value $newContent -Encoding UTF8
  Write-Output 'removed'
} else {
  Write-Output 'missing'
}
"#;

// ---------------------------------------------------------------------------
// Feature adders
// ---------------------------------------------------------------------------

pub fn add_terminal_icons_to_profile() -> Result<(), String> {
    add_powershell_profile_block(
        "terminal icons",
        &["Import-Module Terminal-Icons -ErrorAction Stop"],
        "Adding Terminal-Icons to the Windows PowerShell profile",
    )
}

pub fn add_history_preview_to_profile() -> Result<(), String> {
    add_powershell_profile_block(
        "command history preview",
        &[
            "Import-Module PSReadLine -RequiredVersion '2.4.5' -Force -ErrorAction Stop",
            "Set-PSReadLineOption -PredictionSource History -PredictionViewStyle ListView",
        ],
        "Adding command history preview to the Windows PowerShell profile",
    )
}

pub fn add_powershell_aliases_to_profile() -> Result<(), String> {
    add_powershell_profile_block(
        "powershell aliases",
        &[
            "# >>> pimpt powershell aliases >>>",
            "Set-Alias ll Get-ChildItem -Force -ErrorAction SilentlyContinue",
            "Set-Alias la Get-ChildItem -Force -ErrorAction SilentlyContinue",
            "function .. { Set-Location .. }",
            "function ... { Set-Location ../.. }",
            "Set-Alias grep Select-String -ErrorAction SilentlyContinue",
            "Set-Alias wget Invoke-WebRequest -ErrorAction SilentlyContinue",
            "Set-Alias curl Invoke-WebRequest -ErrorAction SilentlyContinue",
            "# <<< pimpt powershell aliases <<<",
        ],
        "Adding PowerShell aliases to the Windows PowerShell profile",
    )
}

// ---------------------------------------------------------------------------
// Feature detection
// ---------------------------------------------------------------------------

/// Detected PowerShell profile features, mirroring the TypeScript
/// `PowerShellProfileFeatures` interface.
#[derive(Debug, Clone, Default)]
pub struct PowerShellProfileFeatures {
    pub terminal_icons: bool,
    pub history_preview: bool,
    pub lazy_git: bool,
    pub cross_drive_cd: bool,
    pub tree_listing: bool,
    pub powershell_aliases: bool,
}

/// Reads the current user's PowerShell profile and reports which pimpt
/// feature blocks are present.
pub fn read_powershell_profile_features() -> Result<PowerShellProfileFeatures, String> {
    let mut features = PowerShellProfileFeatures::default();
    if std::env::consts::OS != "windows" {
        return Ok(features);
    }

    let profile = load_profile();
    let has_block = |name: &str| {
        let begin = begin_marker(name);
        let end = end_marker(name);
        profile.contains(&begin) && profile.contains(&end)
    };

    features.terminal_icons = has_block("terminal icons");
    features.history_preview = has_block("command history preview");
    features.lazy_git = has_block("lazy git");
    features.cross_drive_cd = has_block("cross-drive cd v3")
        || has_block("cross-drive cd v2")
        || has_block("cross-drive cd");
    features.tree_listing = has_block("tree-style ls v2") || has_block("tree-style ls");
    features.powershell_aliases = has_block("powershell aliases");
    Ok(features)
}

/// Reads the profile content via PowerShell (base64-encoded UTF-16LE output).
fn load_profile() -> String {
    let script = r#"$profilePath = $PROFILE.CurrentUserCurrentHost
if (Test-Path -LiteralPath $profilePath) {
  $content = [System.IO.File]::ReadAllText($profilePath)
  [Console]::Out.Write([Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($content)))
}"#;
    match run_powershell_captured(script) {
        Ok(encoded) => {
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(encoded.trim())
                .ok();
            decoded
                .and_then(|bytes| utf16le_to_string(&bytes))
                .unwrap_or_default()
        }
        Err(_) => String::new(),
    }
}

fn utf16le_to_string(bytes: &[u8]) -> Option<String> {
    let mut chars = Vec::with_capacity(bytes.len() / 2);
    for &[a, b] in bytes.as_chunks::<2>().0 {
        chars.push(u16::from_le_bytes([a, b]));
    }
    String::from_utf16(&chars).ok()
}
