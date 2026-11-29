//! Font detection and installation.
//!
//! Ported from `src/fonts.ts`. Fonts are downloaded from their upstream
//! sources, written to the user font folder, and registered with
//! `reg.exe` so Windows Terminal can use them immediately.

use std::env;
use std::fs;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

pub const NERD_FONT_FAMILY: &str = "Hack Nerd Font Mono";

const USER_FONTS_REGISTRY_KEY: &str =
    "HKCU\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";
const FONT_REGISTRY_KEYS: &[&str] = &[
    "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts",
    "HKCU\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts",
];

struct NerdFontArchive {
    file_name: &'static str,
    url: &'static str,
    sha256: &'static str,
    font_entry: &'static str,
    license_entry: &'static str,
}

const NERD_FONT_ARCHIVE: NerdFontArchive = NerdFontArchive {
    file_name: "Hack.tar.xz",
    url: "https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/Hack.tar.xz",
    sha256: "cdd389472e10e2261520140ff1b382b4f8a226af5fd0b2735b975d31151d9c3c",
    font_entry: "HackNerdFontMono-Regular.ttf",
    license_entry: "LICENSE.md",
};

struct FontAsset {
    file_name: &'static str,
    font_url: &'static str,
    license_file_name: &'static str,
    license_url: &'static str,
}

const FONT_ASSETS: &[(&str, FontAsset)] = &[
    (
        "Cascadia Mono",
        FontAsset {
            file_name: "pimpt-cascadia-mono-29b4ec6d.ttf",
            font_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/cascadiamono/CascadiaMono%5Bwght%5D.ttf",
            license_file_name: "pimpt-cascadia-mono-OFL.txt",
            license_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/cascadiamono/OFL.txt",
        },
    ),
    (
        "Cascadia Code",
        FontAsset {
            file_name: "pimpt-cascadia-code-29b4ec6d.ttf",
            font_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/cascadiacode/CascadiaCode%5Bwght%5D.ttf",
            license_file_name: "pimpt-cascadia-code-OFL.txt",
            license_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/cascadiacode/OFL.txt",
        },
    ),
    (
        "JetBrains Mono",
        FontAsset {
            file_name: "pimpt-jetbrains-mono-29b4ec6d.ttf",
            font_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf",
            license_file_name: "pimpt-jetbrains-mono-OFL.txt",
            license_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/jetbrainsmono/OFL.txt",
        },
    ),
    (
        "Fira Code",
        FontAsset {
            file_name: "pimpt-fira-code-29b4ec6d.ttf",
            font_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/firacode/FiraCode%5Bwght%5D.ttf",
            license_file_name: "pimpt-fira-code-OFL.txt",
            license_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/firacode/OFL.txt",
        },
    ),
    (
        "Hack",
        FontAsset {
            file_name: "pimpt-hack-a737c121.ttf",
            font_url: "https://raw.githubusercontent.com/source-foundry/Hack/a737c121cabb337fdfe655d8c7304729f351e30f/build/ttf/Hack-Regular.ttf",
            license_file_name: "pimpt-hack-LICENSE.md",
            license_url: "https://raw.githubusercontent.com/source-foundry/Hack/a737c121cabb337fdfe655d8c7304729f351e30f/LICENSE.md",
        },
    ),
    (
        "Source Code Pro",
        FontAsset {
            file_name: "pimpt-source-code-pro-29b4ec6d.ttf",
            font_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/sourcecodepro/SourceCodePro%5Bwght%5D.ttf",
            license_file_name: "pimpt-source-code-pro-OFL.txt",
            license_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/sourcecodepro/OFL.txt",
        },
    ),
    (
        "IBM Plex Mono",
        FontAsset {
            file_name: "pimpt-ibm-plex-mono-29b4ec6d.ttf",
            font_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/ibmplexmono/IBMPlexMono-Regular.ttf",
            license_file_name: "pimpt-ibm-plex-mono-OFL.txt",
            license_url: "https://raw.githubusercontent.com/google/fonts/29b4ec6df2522a8aee279414b78a07910b065874/ofl/ibmplexmono/OFL.txt",
        },
    ),
];

/// Automatic font installation is only available on Windows.
fn assert_windows() -> bool {
    if std::env::consts::OS != "windows" {
        eprintln!("[pimpt] Automatic font installation is only available on Windows. Skipping.");
        return false;
    }
    true
}

pub fn is_font_installed(font_family: &str) -> bool {
    if !assert_windows() {
        return false;
    }
    let family = font_family.to_lowercase();
    FONT_REGISTRY_KEYS
        .iter()
        .map(|key| query_font_registry(key))
        .collect::<Result<Vec<_>, _>>()
        .map(|outputs| {
            outputs
                .join("\n")
                .split('\n')
                .any(|line| line.trim_start().to_lowercase().starts_with(&family))
        })
        .unwrap_or(false)
}

pub fn can_install_font(font_family: &str) -> bool {
    FONT_ASSETS.iter().any(|(id, _)| *id == font_family)
}

fn query_font_registry(key: &str) -> Result<String, String> {
    let output = std::process::Command::new("reg.exe")
        .args(["query", key])
        .output()
        .map_err(|e| format!("Could not query the Windows font registry: {}", e))?;
    if !output.status.success() {
        // status 1 means the key does not exist -> empty output
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn download(url: &str, description: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|e| format!("Could not download {}: {}", description, e))?;
    let mut data = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut data)
        .map_err(|e| format!("Could not read {}: {}", description, e))?;
    if data.is_empty() || data.len() > 30_000_000 {
        return Err(format!(
            "Downloaded {} has an invalid file size.",
            description
        ));
    }
    Ok(data)
}

fn is_font_file(data: &[u8]) -> bool {
    (data.len() >= 4 && data[0] == 0 && data[1] == 1 && data[2] == 0 && data[3] == 0)
        || (data.len() >= 4 && &data[0..4] == b"OTTO")
}

fn save_and_register_font(
    local_app_data: &str,
    font_family: &str,
    file_name: &str,
    license_file_name: &str,
    font_data: &[u8],
    license_data: &[u8],
) -> Result<(), String> {
    if !is_font_file(font_data) {
        return Err(format!(
            "The downloaded {} file is not a valid TrueType/OpenType font.",
            font_family
        ));
    }

    let license_text = String::from_utf8_lossy(license_data).to_lowercase();
    if !license_text.contains("license") {
        return Err(format!(
            "The downloaded {} license file is invalid.",
            font_family
        ));
    }

    let font_directory = Path::new(local_app_data)
        .join("Microsoft")
        .join("Windows")
        .join("Fonts");
    fs::create_dir_all(&font_directory)
        .map_err(|e| format!("Could not create font directory: {}", e))?;

    let font_path = font_directory.join(file_name);
    let license_path = font_directory.join(license_file_name);
    fs::write(&font_path, font_data).map_err(|e| format!("Could not write font file: {}", e))?;
    fs::write(&license_path, license_data)
        .map_err(|e| format!("Could not write license file: {}", e))?;

    let font_path_str = font_path.to_string_lossy().replace('\\', "\\\\");
    std::process::Command::new("reg.exe")
        .args([
            "add",
            USER_FONTS_REGISTRY_KEY,
            "/v",
            &format!("{} (TrueType)", font_family),
            "/t",
            "REG_SZ",
            "/d",
            &font_path_str,
            "/f",
        ])
        .output()
        .map_err(|e| format!("Could not register font: {}", e))
        .and_then(|output| {
            if output.status.success() {
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                Err(format!("Could not register font: {}", stderr.trim()))
            }
        })
}

pub fn install_font(font_family: &str) -> Result<(), String> {
    if !assert_windows() {
        return Ok(());
    }
    let asset = FONT_ASSETS
        .iter()
        .find(|(id, _)| *id == font_family)
        .map(|(_, asset)| asset)
        .ok_or_else(|| {
            format!(
                "Automatic installation is not supported for {}.",
                font_family
            )
        })?;

    let local_app_data = env::var("LOCALAPPDATA")
        .map_err(|_| "LOCALAPPDATA is not set; the font cannot be installed.".to_string())?;

    let font_data = download(&asset.font_url, &format!("{} font", font_family))?;
    let license_data = download(&asset.license_url, &format!("{} license", font_family))?;

    save_and_register_font(
        &local_app_data,
        font_family,
        asset.file_name,
        asset.license_file_name,
        &font_data,
        &license_data,
    )
}

pub fn install_nerd_font() -> Result<(), String> {
    if !assert_windows() {
        return Ok(());
    }
    if is_font_installed(NERD_FONT_FAMILY) {
        return Ok(());
    }

    let local_app_data = env::var("LOCALAPPDATA")
        .map_err(|_| "LOCALAPPDATA is not set; the font cannot be installed.".to_string())?;

    let archive_data = download(&NERD_FONT_ARCHIVE.url, "Hack Nerd Font archive")?;
    let mut hasher = Sha256::new();
    hasher.update(&archive_data);
    let actual_hash = format!("{:x}", hasher.finalize());
    if actual_hash != NERD_FONT_ARCHIVE.sha256 {
        return Err("The downloaded Hack Nerd Font archive failed its SHA-256 check.".to_string());
    }

    let temporary_directory = tempfile::Builder::new()
        .prefix("pimpt-nerd-font-")
        .tempdir()
        .map_err(|e| format!("Could not create temporary directory: {}", e))?;
    let archive_path = temporary_directory.path().join(NERD_FONT_ARCHIVE.file_name);
    fs::write(&archive_path, &archive_data)
        .map_err(|e| format!("Could not write archive: {}", e))?;

    let font_data = extract_tar_entry(&archive_path, NERD_FONT_ARCHIVE.font_entry)
        .map_err(|_| "Could not extract Hack Nerd Font from its archive.".to_string())?;
    let license_data = extract_tar_entry(&archive_path, NERD_FONT_ARCHIVE.license_entry)
        .map_err(|_| "Could not extract Hack Nerd Font license from its archive.".to_string())?;

    save_and_register_font(
        &local_app_data,
        NERD_FONT_FAMILY,
        "pimpt-hack-nerd-font-v3.5.1.ttf",
        "pimpt-hack-nerd-font-LICENSE.md",
        &font_data,
        &license_data,
    )
}

fn extract_tar_entry(archive_path: &Path, entry: &str) -> Result<Vec<u8>, String> {
    let output = std::process::Command::new("tar.exe")
        .args(["-xOf", &archive_path.to_string_lossy(), entry])
        .output()
        .map_err(|e| format!("Could not run tar.exe: {}", e))?;
    if !output.status.success() {
        return Err(format!(
            "tar.exe failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_can_install_font_known_and_unknown() {
        assert!(can_install_font("Cascadia Mono"));
        assert!(can_install_font("Hack"));
        assert!(!can_install_font("Comic Sans MS"));
    }

    #[test]
    fn test_is_font_file_magic_bytes() {
        assert!(is_font_file(&[0, 1, 0, 0]));
        assert!(is_font_file(&[b'O', b'T', b'T', b'O']));
        assert!(!is_font_file(&[1, 2, 3]));
        assert!(!is_font_file(&[]));
    }
}
