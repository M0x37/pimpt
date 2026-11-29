//! Re-exports of the PowerShell module.
//!
//! Mirrors `src/powershell.ts` from the TypeScript codebase.

pub use cross_drive_cd::add_cross_drive_cd_to_profile;
pub use lazy_git::add_lazy_git_to_profile;
pub use modules::{install_ps_readline_module, install_terminal_icons_module};
pub use profile::{
    add_history_preview_to_profile, add_powershell_aliases_to_profile,
    add_powershell_profile_block, add_terminal_icons_to_profile, read_powershell_profile_features,
    remove_powershell_profile_block, remove_powershell_profile_blocks, PowerShellProfileFeatures,
};
pub use tree_listing::add_tree_listing_to_profile;

mod cross_drive_cd;
mod lazy_git;
mod modules;
mod profile;
mod shell;
mod tree_listing;
