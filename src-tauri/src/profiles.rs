use crate::config::{
    recommended_java_major, write_atomic, LauncherPaths, BASE_PROFILE_ID, DEFAULT_MC_VERSION,
    DEFAULT_SERVER_ADDRESS,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ModLoader {
    Fabric,
    NeoForge,
    Forge,
    Vanilla,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub is_base: bool,
    pub minecraft_version: String,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
    pub java_major: u32,
    pub ram_mb: Option<u32>,
    pub quick_play_server: Option<String>,
    pub description: String,
    pub source: String, // "villagemc-base" | "custom" | "modrinth" | "curseforge"
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledContent {
    pub file_name: String,
    pub enabled: bool,
    pub size_bytes: u64,
    pub category: String, // "mods" | "shaderpacks" | "resourcepacks"
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProfileRequest {
    pub name: String,
    pub minecraft_version: String,
    pub loader: ModLoader,
    pub clone_from_base: bool,
    pub quick_play_server: Option<String>,
    pub description: Option<String>,
}

pub fn default_base_profile() -> Profile {
    Profile {
        id: BASE_PROFILE_ID.to_string(),
        name: format!("VillageMC Cozy ({DEFAULT_MC_VERSION})"),
        is_base: true,
        minecraft_version: DEFAULT_MC_VERSION.to_string(),
        loader: ModLoader::Fabric,
        loader_version: None,
        java_major: recommended_java_major(DEFAULT_MC_VERSION),
        ram_mb: Some(6144),
        quick_play_server: Some(DEFAULT_SERVER_ADDRESS.to_string()),
        description: format!(
            "Curated Fabric {DEFAULT_MC_VERSION} profile with Sodium, Lithium, FerriteCore, Entity Culling & Iris Shaders. Auto-joins {DEFAULT_SERVER_ADDRESS}."
        ),
        source: "villagemc-base".to_string(),
        created_at: Utc::now(),
    }
}

pub fn ensure_base_profile(paths: &LauncherPaths) -> Result<Profile, String> {
    let dir = paths.instance_dir(BASE_PROFILE_ID);
    ensure_instance_subdirs(&dir)?;
    let meta_path = dir.join("profile.json");
    if meta_path.exists() {
        if let Ok(raw) = fs::read_to_string(&meta_path) {
            if let Ok(mut profile) = serde_json::from_str::<Profile>(&raw) {
                if profile.minecraft_version == "26.3" {
                    profile.minecraft_version = DEFAULT_MC_VERSION.to_string();
                    profile.name = format!("VillageMC Cozy ({DEFAULT_MC_VERSION})");
                    profile.java_major = recommended_java_major(DEFAULT_MC_VERSION);
                    profile.description = format!(
                        "Curated Fabric {DEFAULT_MC_VERSION} profile with Sodium, Lithium, FerriteCore, Entity Culling & Iris Shaders. Auto-joins {DEFAULT_SERVER_ADDRESS}."
                    );
                    let _ = save_profile(paths, &profile);
                }
                return Ok(profile);
            }
        }
    }
    let base = default_base_profile();
    save_profile(paths, &base)?;
    Ok(base)
}

pub fn ensure_instance_subdirs(instance_dir: &Path) -> Result<(), String> {
    for sub in ["mods", "shaderpacks", "resourcepacks", "config", "logs", "screenshots"] {
        fs::create_dir_all(instance_dir.join(sub))
            .map_err(|e| format!("Failed to create {}: {e}", instance_dir.join(sub).display()))?;
    }
    Ok(())
}

pub fn save_profile(paths: &LauncherPaths, profile: &Profile) -> Result<(), String> {
    let dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&dir)?;
    let json = serde_json::to_string_pretty(profile)
        .map_err(|e| format!("Failed to serialize profile: {e}"))?;
    write_atomic(&dir.join("profile.json"), json.as_bytes())
}

pub fn load_profile(paths: &LauncherPaths, profile_id: &str) -> Result<Profile, String> {
    let meta_path = paths.instance_dir(profile_id).join("profile.json");
    let raw = fs::read_to_string(&meta_path)
        .map_err(|e| format!("Profile '{profile_id}' not found: {e}"))?;
    serde_json::from_str::<Profile>(&raw)
        .map_err(|e| format!("Failed to parse profile '{profile_id}': {e}"))
}

pub fn list_profiles(paths: &LauncherPaths) -> Result<Vec<Profile>, String> {
    let _ = ensure_base_profile(paths)?;
    let mut profiles = Vec::new();
    let entries = fs::read_dir(&paths.instances)
        .map_err(|e| format!("Failed to list instances: {e}"))?;

    for entry in entries.flatten() {
        let meta = entry.path().join("profile.json");
        if meta.exists() {
            if let Ok(raw) = fs::read_to_string(&meta) {
                if let Ok(p) = serde_json::from_str::<Profile>(&raw) {
                    profiles.push(p);
                }
            }
        }
    }

    profiles.sort_by(|a, b| {
        b.is_base
            .cmp(&a.is_base)
            .then_with(|| a.created_at.cmp(&b.created_at))
    });
    Ok(profiles)
}

pub fn slugify_id(name: &str) -> String {
    let cleaned: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    let suffix = &Uuid::new_v4().to_string()[..6];
    if trimmed.is_empty() {
        format!("profile-{suffix}")
    } else {
        format!("{trimmed}-{suffix}")
    }
}

pub fn create_custom_profile(
    paths: &LauncherPaths,
    req: CreateProfileRequest,
) -> Result<Profile, String> {
    let id = slugify_id(&req.name);
    let base = ensure_base_profile(paths)?;

    let (mc_ver, loader) = if req.clone_from_base {
        (base.minecraft_version.clone(), base.loader.clone())
    } else {
        (req.minecraft_version.clone(), req.loader.clone())
    };

    let profile = Profile {
        id: id.clone(),
        name: req.name.trim().to_string(),
        is_base: false,
        java_major: recommended_java_major(&mc_ver),
        minecraft_version: mc_ver,
        loader,
        loader_version: None,
        ram_mb: None,
        quick_play_server: req.quick_play_server,
        description: req
            .description
            .unwrap_or_else(|| "Custom isolated Minecraft profile.".to_string()),
        source: "custom".to_string(),
        created_at: Utc::now(),
    };

    save_profile(paths, &profile)?;

    if req.clone_from_base {
        let base_dir = paths.instance_dir(&base.id);
        let new_dir = paths.instance_dir(&profile.id);
        for folder in ["mods", "shaderpacks", "resourcepacks", "config"] {
            let _ = copy_dir_recursive(&base_dir.join(folder), &new_dir.join(folder));
        }
    }

    Ok(profile)
}

pub fn delete_profile(paths: &LauncherPaths, profile_id: &str) -> Result<(), String> {
    if profile_id == BASE_PROFILE_ID {
        return Err("The VillageMC Base profile cannot be deleted.".to_string());
    }
    let dir = paths.instance_dir(profile_id);
    if dir.exists() {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed to delete profile '{profile_id}': {e}"))?;
    }
    Ok(())
}

pub fn category_dir(paths: &LauncherPaths, profile_id: &str, category: &str) -> Result<PathBuf, String> {
    match category {
        "mods" | "shaderpacks" | "resourcepacks" => {
            let dir = paths.instance_dir(profile_id).join(category);
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Failed to access {category} folder: {e}"))?;
            Ok(dir)
        }
        _ => Err(format!("Unsupported content category: {category}")),
    }
}

pub fn list_installed_content(
    paths: &LauncherPaths,
    profile_id: &str,
    category: &str,
) -> Result<Vec<InstalledContent>, String> {
    let dir = category_dir(paths, profile_id, category)?;
    let mut items = Vec::new();
    let entries = fs::read_dir(&dir)
        .map_err(|e| format!("Failed to read {}: {e}", dir.display()))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('.') {
            continue;
        }
        let enabled = !file_name.ends_with(".disabled");
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        items.push(InstalledContent {
            file_name,
            enabled,
            size_bytes,
            category: category.to_string(),
        });
    }

    items.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(items)
}

pub fn toggle_content(
    paths: &LauncherPaths,
    profile_id: &str,
    category: &str,
    file_name: &str,
) -> Result<String, String> {
    let profile = load_profile(paths, profile_id)?;
    if profile.is_base && category == "mods" {
        return Err(
            "The VillageMC Base profile mods are locked to stay synced with the server. Create a Custom Profile to customize mods!"
                .to_string(),
        );
    }

    let dir = category_dir(paths, profile_id, category)?;
    let current = dir.join(file_name);
    if !current.exists() {
        return Err(format!("File '{file_name}' not found."));
    }

    let new_name = if let Some(stripped) = file_name.strip_suffix(".disabled") {
        stripped.to_string()
    } else {
        format!("{file_name}.disabled")
    };

    fs::rename(&current, dir.join(&new_name))
        .map_err(|e| format!("Failed to toggle '{file_name}': {e}"))?;
    Ok(new_name)
}

pub fn delete_content(
    paths: &LauncherPaths,
    profile_id: &str,
    category: &str,
    file_name: &str,
) -> Result<(), String> {
    let profile = load_profile(paths, profile_id)?;
    if profile.is_base && category == "mods" {
        return Err(
            "The VillageMC Base profile mods are locked. Create a Custom Profile to add or remove mods!"
                .to_string(),
        );
    }

    let dir = category_dir(paths, profile_id, category)?;
    let target = dir.join(file_name);
    if target.exists() {
        fs::remove_file(&target)
            .map_err(|e| format!("Failed to delete '{file_name}': {e}"))?;
    }
    Ok(())
}

pub fn import_local_files(
    paths: &LauncherPaths,
    profile_id: &str,
    category: &str,
    source_paths: Vec<String>,
) -> Result<usize, String> {
    let profile = load_profile(paths, profile_id)?;
    if profile.is_base && category == "mods" {
        return Err(
            "Cannot import custom mods into the locked VillageMC Base profile. Create a new Custom Profile first!"
                .to_string(),
        );
    }

    let dest_dir = category_dir(paths, profile_id, category)?;
    let mut imported = 0usize;

    for raw in source_paths {
        let src = PathBuf::from(&raw);
        if src.is_dir() {
            if let Ok(entries) = fs::read_dir(&src) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if is_allowed_content_file(&p, category) {
                        if let Some(name) = p.file_name() {
                            fs::copy(&p, dest_dir.join(name))
                                .map_err(|e| format!("Failed to copy {}: {e}", p.display()))?;
                            imported += 1;
                        }
                    }
                }
            }
        } else if is_allowed_content_file(&src, category) {
            if let Some(name) = src.file_name() {
                fs::copy(&src, dest_dir.join(name))
                    .map_err(|e| format!("Failed to copy {}: {e}", src.display()))?;
                imported += 1;
            }
        }
    }

    Ok(imported)
}

fn is_allowed_content_file(path: &Path, category: &str) -> bool {
    if !path.is_file() {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match category {
        "mods" => ext == "jar",
        "shaderpacks" | "resourcepacks" => ext == "zip",
        _ => false,
    }
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| format!("Failed to create {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Failed to read {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("Dir entry error: {e}"))?;
        let ty = entry.file_type().map_err(|e| format!("File type error: {e}"))?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), &dst_path)
                .map_err(|e| format!("Failed to copy {}: {e}", entry.path().display()))?;
        }
    }
    Ok(())
}
