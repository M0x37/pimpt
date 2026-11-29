//! pimpt - Interactive setup assistant for Windows Terminal and PowerShell.
//!
//! This is the logic layer, ported from the original TypeScript codebase. The
//! interactive interface is a ratatui TUI driven from `src/main.rs`.

pub mod fonts;
pub mod installer;
pub mod powershell;
pub mod settings;
pub mod summary;
pub mod ui;
pub mod wtsettings;
