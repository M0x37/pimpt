//! Installing PowerShell modules from the PowerShell Gallery.
//!
//! Ported from `src/powershell/modules.ts`.

use crate::powershell::shell::run_powershell;

const TERMINAL_ICONS_VERSION: &str = "0.11.0";
const PS_READLINE_VERSION: &str = "2.4.5";

const INSTALL_MODULE_TEMPLATE: &str = r#"$ErrorActionPreference = 'Stop'
$protocols = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
[Net.ServicePointManager]::SecurityProtocol = $protocols
$nugetProvider = Get-PackageProvider -Name NuGet -ListAvailable -ErrorAction SilentlyContinue
if (-not $nugetProvider) {
  Install-PackageProvider -Name NuGet -MinimumVersion '2.8.5.201' -Scope CurrentUser -Force -Confirm:$false -ErrorAction Stop | Out-Null
}

$requiredVersion = [version]'{VERSION}'
$module = Get-Module -ListAvailable -Name '{MODULE}' | Where-Object { $_.Version -eq $requiredVersion }
if (-not $module) {
  Install-Module -Name '{MODULE}' -RequiredVersion '{VERSION}' -Scope CurrentUser -Repository PSGallery {CLOBBER}-Force -Confirm:$false -ErrorAction Stop
}

$module = Get-Module -ListAvailable -Name '{MODULE}' | Where-Object { $_.Version -eq $requiredVersion }
if (-not $module) {
  throw '{MODULE} {VERSION} is not available after installation.'
}
"#;

fn install_powershell_gallery_module(
    module_name: &str,
    version: &str,
    allow_clobber: bool,
    operation: &str,
) -> Result<(), String> {
    let clobber = if allow_clobber {
        "-AllowClobber "
    } else {
        ""
    };
    let script = INSTALL_MODULE_TEMPLATE
        .replace("{VERSION}", version)
        .replace("{MODULE}", module_name)
        .replace("{CLOBBER}", clobber);
    run_powershell(&script, operation)
}

pub fn install_terminal_icons_module() -> Result<(), String> {
    install_powershell_gallery_module(
        "Terminal-Icons",
        TERMINAL_ICONS_VERSION,
        false,
        "Installing the Terminal-Icons PowerShell module",
    )
}

pub fn install_ps_readline_module() -> Result<(), String> {
    install_powershell_gallery_module(
        "PSReadLine",
        PS_READLINE_VERSION,
        true,
        "Installing the PSReadLine PowerShell module",
    )
}
