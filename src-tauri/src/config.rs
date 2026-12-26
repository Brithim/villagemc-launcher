use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_SERVER_ADDRESS: &str = "play.villagemc.xyz";
pub const WEB_PANEL_URL: &str = "https://maps.villagemc.xyz";
pub const BLUEMAP_SMP_URL: &str = "https://maps.villagemc.xyz/bluemap-smp/";
pub const BLUEMAP_HUB_URL: &str = "https://maps.villagemc.xyz/bluemap/";
pub const STATUS_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/status";
pub const MANIFEST_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/manifest";
pub const MODPACKS_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/modpacks";
pub const OVERVIEW_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/overview";
pub const SWITCH_WORLD_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/switch-world";
pub const MODPACK_START_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/modpack/start";
pub const MODPACK_STOP_ENDPOINT: &str = "https://maps.villagemc.xyz/launcher/modpack/stop";

pub const BASE_PROFILE_ID: &str = "villagemc-cozy-26-3";
pub const DEFAULT_MC_VERSION: &str = "26.4.1";
pub const DEFAULT_MS_CLIENT_ID: &str = "77155180-1609-476b-b461-7567b6a5159c";

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub ram_mb: u32,
    pub use_zgc: bool,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub active_profile_id: String,
    pub ms_client_id: String,
    pub curseforge_api_key: String,
    pub auto_join_server: String,
    #[serde(default = "default_true")]
    pub auto_join_enabled: bool,
    pub close_on_launch: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let bundled_client_id = option_env!("VILLAGEMC_MS_CLIENT_ID")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(DEFAULT_MS_CLIENT_ID)
            .to_string();
        let bundled_cf_key = option_env!("VILLAGEMC_CF_API_KEY")
            .unwrap_or("")
            .to_string();
        Self {
            ram_mb: 6144,
            use_zgc: false,
            width: 1280,
            height: 720,
            fullscreen: false,
            active_profile_id: BASE_PROFILE_ID.to_string(),
            ms_client_id: bundled_client_id,
            curseforge_api_key: bundled_cf_key,
            auto_join_server: DEFAULT_SERVER_ADDRESS.to_string(),
            auto_join_enabled: true,
            close_on_launch: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LauncherPaths {
    pub root: PathBuf,
    pub instances: PathBuf,
    pub assets: PathBuf,
    pub libraries: PathBuf,
    pub versions: PathBuf,
    pub runtimes: PathBuf,
    pub config_file: PathBuf,
}

impl LauncherPaths {
    pub fn resolve() -> Result<Self, String> {
        let root = if let Some(proj) = ProjectDirs::from("xyz", "villagemc", "villagemc-launcher") {
            proj.data_dir().to_path_buf()
        } else {
            std::env::current_dir()
                .map_err(|e| format!("Failed to resolve working directory: {e}"))?
                .join(".villagemc-data")
        };

        let paths = Self {
            instances: root.join("instances"),
            assets: root.join("assets"),
            libraries: root.join("libraries"),
            versions: root.join("versions"),
            runtimes: root.join("runtimes"),
            config_file: root.join("config.json"),
            root,
        };

        paths.ensure_dirs()?;
        Ok(paths)
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        for dir in [
            &self.root,
            &self.instances,
            &self.assets,
            &self.libraries,
            &self.versions,
            &self.runtimes,
        ] {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Failed to create directory {}: {e}", dir.display()))?;
        }
        Ok(())
    }

    pub fn instance_dir(&self, profile_id: &str) -> PathBuf {
        self.instances.join(profile_id)
    }

    pub fn load_settings(&self) -> AppSettings {
        if let Ok(raw) = fs::read_to_string(&self.config_file) {
            if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw) {
                if parsed.ms_client_id.trim().is_empty() {
                    parsed.ms_client_id = option_env!("VILLAGEMC_MS_CLIENT_ID")
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(DEFAULT_MS_CLIENT_ID)
                        .to_string();
                }
                if parsed.curseforge_api_key.trim().is_empty() {
                    if let Some(cf) = option_env!("VILLAGEMC_CF_API_KEY") {
                        if !cf.trim().is_empty() {
                            parsed.curseforge_api_key = cf.to_string();
                        }
                    }
                }
                return parsed;
            }
        }
        let defaults = AppSettings::default();
        let _ = self.save_settings(&defaults);
        defaults
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let json = serde_json::to_string_pretty(settings)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        write_atomic(&self.config_file, json.as_bytes())
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create parent dir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("Failed to commit {}: {e}", path.display()))
}

pub fn recommended_java_major(mc_version: &str) -> u32 {
    let parts: Vec<u32> = mc_version
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    match parts.as_slice() {
        [major, ..] if *major >= 26 => 25,
        [1, minor, patch, ..] if *minor > 20 || (*minor == 20 && *patch >= 5) => 21,
        [1, minor, ..] if *minor >= 21 => 21,
        [1, minor, ..] if *minor >= 18 => 17,
        [1, 17, ..] => 16,
        _ => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_java_versions_accurately() {
        assert_eq!(recommended_java_major("26.3"), 25);
        assert_eq!(recommended_java_major("1.21.4"), 21);
        assert_eq!(recommended_java_major("1.20.6"), 21);
        assert_eq!(recommended_java_major("1.20.4"), 17);
        assert_eq!(recommended_java_major("1.18.2"), 17);
        assert_eq!(recommended_java_major("1.12.2"), 8);
    }
}
