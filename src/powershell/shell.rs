//! Running PowerShell commands from pimpt.
//!
//! Ported from the `runPowerShell` parts of `src/powershell/profile.ts` and
//! `src/powershell/modules.ts`. Windows-only.

use std::process::Command;

/// Runs a PowerShell command non-interactively. On non-Windows platforms the
/// operation is skipped with a warning (mirrors the TypeScript behaviour).
pub fn run_powershell(script: &str, operation: &str) -> Result<(), String> {
    if std::env::consts::OS != "windows" {
        eprintln!(
            "[pimpt] {} is only supported on Windows. Skipping.",
            operation
        );
        return Ok(());
    }

    let output = Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| format!("{} failed: {}", operation, e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{} failed: {}", operation, stderr.trim()));
    }
    Ok(())
}

/// Runs a PowerShell command and returns its stdout. Used to read the profile.
pub fn run_powershell_captured(script: &str) -> Result<String, String> {
    run_powershell_captured_with_operation(script, "powershell command")
}

pub fn run_powershell_captured_with_operation(
    script: &str,
    operation: &str,
) -> Result<String, String> {
    if std::env::consts::OS != "windows" {
        return Ok(String::new());
    }

    let output = Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| format!("{} failed: {}", operation, e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{} failed: {}", operation, stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
