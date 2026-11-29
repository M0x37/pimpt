//! Adding the tree-style `ls` command to the PowerShell profile.
//!
//! Ported from `src/powershell/tree-listing.ts`.

use crate::powershell::profile::add_powershell_profile_block;

const TREE_LISTING_ALIAS_LINES: &[&str] = &[
    r#"Remove-Item Alias:ls -Force -ErrorAction SilentlyContinue"#,
];

const TREE_LISTING_LINES: &[&str] = &[
    r#"function ls {"#,
    r#"  [CmdletBinding()]"#,
    r#"  param("#,
    r#"    [Parameter(Position = 0)] [string]$Path = '.',"#,
    r#"    [ValidateRange(1, 32)] [int]$Depth = 4,"#,
    r#"    [ValidateRange(1, 10000)] [int]$Limit = 50,"#,
    r#"    [switch]$All,"#,
    r#"    [switch]$Force"#,
    r#"  )"#,
    r#"  try {"#,
    r#"    $root = Get-Item -LiteralPath $Path -ErrorAction Stop"#,
    r#"  } catch {"#,
    r#"    Write-Host ("ls: cannot access '{0}': {1}" -f $Path, $_.Exception.Message) -ForegroundColor Red"#,
    r#"    return"#,
    r#"  }"#,
    r#"  if (-not $root.PSIsContainer) {"#,
    r#"    Write-Host $root.Name -ForegroundColor Gray"#,
    r#"    return"#,
    r#"  }"#,
    r#"  Write-Host $root.FullName -ForegroundColor Cyan"#,
    r#"  $state = [pscustomobject]@{ Shown = 0; Limit = $Limit; All = [bool]$All; Truncated = $false }"#,
    r#"  $walk = {"#,
    r#"    param($Directory, [string]$Prefix, [int]$CurrentDepth, $State)"#,
    r#"    if ($CurrentDepth -ge $Depth) { return }"#,
    r#"    try {"#,
    r#"      $children = @(Get-ChildItem -LiteralPath $Directory.FullName -Force:$Force -ErrorAction Stop | Sort-Object @{ Expression = { if ($_.PSIsContainer) { 0 } else { 1 } } }, Name)"#,
    r#"    } catch {"#,
    r#"      Write-Host ("{0}|-- [cannot read: {1}]" -f $Prefix, $_.Exception.Message) -ForegroundColor Red"#,
    r#"      return"#,
    r#"    }"#,
    r#"    for ($index = 0; $index -lt $children.Count; $index++) {"#,
    r#"      if (-not $State.All -and $State.Shown -ge $State.Limit) {"#,
    r#"        $State.Truncated = $true"#,
    r#"        break"#,
    r#"      }"#,
    r#"      $entry = $children[$index]"#,
    r#"      $isLast = $index -eq ($children.Count - 1)"#,
    r#"      $connector = '|-- '"#,
    r#"      $color = if ($entry.PSIsContainer) { 'Cyan' } else { 'Gray' }"#,
    r#"      Write-Host ($Prefix + $connector + $entry.Name) -ForegroundColor $color"#,
    r#"      $State.Shown++"#,
    r#"      if ($entry.PSIsContainer -and ($CurrentDepth + 1 -lt $Depth)) {"#,
    r#"        $childPrefix = $Prefix + $(if ($isLast) { '    ' } else { '|   ' })"#,
    r#"        & $walk $entry $childPrefix ($CurrentDepth + 1) $State"#,
    r#"        if ($State.Truncated) { break }"#,
    r#"      }"#,
    r#"    }"#,
    r#"  }"#,
    r#"  & $walk $root '' 0 $state"#,
    r#"  if ($state.Truncated) {"#,
    r#"    Write-Host ("... output capped at {0} entries (use -Limit <number> or -All)" -f $state.Limit) -ForegroundColor DarkGray"#,
    r#"  }"#,
    r#"}"#,
];

pub fn add_tree_listing_to_profile() -> Result<(), String> {
    add_powershell_profile_block(
        "tree-style ls alias",
        TREE_LISTING_ALIAS_LINES,
        "Enabling the tree-style ls command in the Windows PowerShell profile",
    )?;
    add_powershell_profile_block(
        "tree-style ls v2",
        TREE_LISTING_LINES,
        "Adding the tree-style ls command to the Windows PowerShell profile",
    )
}
