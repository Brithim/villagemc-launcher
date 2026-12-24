use crate::config::{
    recommended_java_major, write_atomic, LauncherPaths, BASE_PROFILE_ID, DEFAULT_SERVER_ADDRESS,
    MODPACKS_ENDPOINT,
};
use crate::java::emit_progress;
use crate::minecraft::verify_sha1;
use crate::profiles::{
    category_dir, ensure_instance_subdirs, load_profile, save_profile, slugify_id, ModLoader,
    Profile,
};
use crate::server::{fetch_curated_manifest, fetch_server_modpacks, CuratedManifest};
use chrono::Utc;
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use tauri::AppHandle;

const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const USER_AGENT: &str = "VillageMC-Launcher/0.1.0 (https://villagemc.xyz)";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub project_type: String,
    pub author: String,
}

#[derive(Debug, Deserialize)]
struct ModrinthSearchResponse {
    hits: Vec<ModrinthHit>,
}

#[derive(Debug, Clone, Deserialize)]
struct ModrinthVersion {
    id: String,
    files: Vec<ModrinthFile>,
    #[serde(default)]
    dependencies: Vec<ModrinthDependency>,
}

#[derive(Debug, Clone, Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct ModrinthDependency {
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub manifest_source: String,
    pub installed: Vec<String>,
    pub skipped: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModpackImportReport {
    pub profile: Profile,
    pub files_downloaded: usize,
    pub manual_downloads: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MrpackIndex {
    name: String,
    summary: Option<String>,
    dependencies: HashMap<String, String>,
    files: Vec<MrpackFile>,
}

#[derive(Debug, Deserialize)]
struct MrpackFile {
    path: String,
    downloads: Vec<String>,
    env: Option<MrpackEnv>,
}

#[derive(Debug, Deserialize)]
struct MrpackEnv {
    client: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CurseForgeManifest {
    name: String,
    version: Option<String>,
    minecraft: CurseForgeMc,
    #[serde(default)]
    files: Vec<CurseForgeFileRef>,
    overrides: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CurseForgeMc {
    version: String,
    #[serde(rename = "modLoaders", default)]
    mod_loaders: Vec<CurseForgeLoader>,
}

#[derive(Debug, Deserialize)]
struct CurseForgeLoader {
    id: String,
    primary: bool,
}

#[derive(Debug, Deserialize)]
struct CurseForgeFileRef {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
}

pub fn modrinth_loader_str(loader: &ModLoader) -> &'static str {
    match loader {
        ModLoader::Fabric => "fabric",
        ModLoader::NeoForge => "neoforge",
        ModLoader::Forge => "forge",
        ModLoader::Vanilla => "minecraft",
    }
}

pub async fn search_modrinth(
    client: &Client,
    query: &str,
    project_type: &str, // "mod" | "modpack" | "shader" | "resourcepack"
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ModrinthHit>, String> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
    if let Some(ver) = mc_version {
        if !ver.trim().is_empty() {
            facets.push(vec![format!("versions:{ver}")]);
        }
    }
    if project_type == "mod" || project_type == "modpack" {
        if let Some(l) = loader {
            if !l.trim().is_empty() && l != "vanilla" && l != "minecraft" {
                facets.push(vec![format!("categories:{l}")]);
            }
        }
    }

    let facets_json = serde_json::to_string(&facets).unwrap_or_else(|_| "[]".to_string());
    let url = format!(
        "{MODRINTH_API}/search?query={}&facets={}&limit=24",
        urlencoding::encode(query),
        urlencoding::encode(&facets_json)
    );

    let resp = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("Modrinth search failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Modrinth API error (HTTP {})", resp.status()));
    }

    let parsed: ModrinthSearchResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Modrinth search response: {e}"))?;
    Ok(parsed.hits)
}

pub async fn install_modrinth_project(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    profile_id: &str,
    project_id: &str,
    project_type: &str,
) -> Result<Vec<String>, String> {
    let profile = load_profile(paths, profile_id)?;
    if profile.is_base && project_type == "mod" {
        return Err(
            "VillageMC Base profile mods are locked so everyone stays synced. Create a Custom Profile to install extra Modrinth mods!"
                .to_string(),
        );
    }

    let mut installed = Vec::new();
    let mut visited = HashSet::new();
    install_modrinth_recursive(
        app,
        client,
        paths,
        &profile,
        project_id,
        project_type,
        &mut visited,
        &mut installed,
    )
    .await?;
    Ok(installed)
}

async fn install_modrinth_recursive(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    profile: &Profile,
    project_id: &str,
    project_type: &str,
    visited: &mut HashSet<String>,
    installed: &mut Vec<String>,
) -> Result<(), String> {
    if !visited.insert(project_id.to_string()) {
        return Ok(());
    }

    let loader_param = if project_type == "mod" {
        Some(modrinth_loader_str(&profile.loader))
    } else if project_type == "shader" {
        Some("iris")
    } else {
        None
    };

    let version = resolve_modrinth_version(
        client,
        project_id,
        &profile.minecraft_version,
        loader_param,
    )
    .await?;

    let primary_file = version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| version.files.first())
        .ok_or_else(|| format!("No downloadable file found for Modrinth project {project_id}"))?;

    let category = match project_type {
        "shader" => "shaderpacks",
        "resourcepack" => "resourcepacks",
        _ => "mods",
    };

    let dest_dir = category_dir(paths, &profile.id, category)?;
    let dest_path = dest_dir.join(&primary_file.filename);

    emit_progress(
        app,
        "mods",
        format!("Downloading {}...", primary_file.filename),
        50,
    );

    download_file(client, &primary_file.url, &dest_path).await?;
    installed.push(primary_file.filename.clone());

    // Resolve required dependencies (1 level deep cleanly without macro crate)
    if project_type == "mod" {
        for dep in &version.dependencies {
            if dep.dependency_type == "required" {
                if let Some(dep_pid) = &dep.project_id {
                    if !visited.contains(dep_pid) {
                        if let Ok(dep_ver) = resolve_modrinth_version(
                            client,
                            dep_pid,
                            &profile.minecraft_version,
                            loader_param,
                        )
                        .await
                        {
                            if let Some(dep_file) = dep_ver
                                .files
                                .iter()
                                .find(|f| f.primary)
                                .or_else(|| dep_ver.files.first())
                            {
                                let dep_dest = dest_dir.join(&dep_file.filename);
                                if !dep_dest.exists() {
                                    let _ = download_file(client, &dep_file.url, &dep_dest).await;
                                    installed.push(dep_file.filename.clone());
                                    visited.insert(dep_pid.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

async fn resolve_modrinth_version(
    client: &Client,
    project_id: &str,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<ModrinthVersion, String> {
    let mut query = format!(
        "game_versions={}",
        urlencoding::encode(&format!("[\"{mc_version}\"]"))
    );
    if let Some(l) = loader {
        query.push_str(&format!(
            "&loaders={}",
            urlencoding::encode(&format!("[\"{l}\"]"))
        ));
    }

    let url = format!("{MODRINTH_API}/project/{project_id}/version?{query}");
    let resp = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Modrinth versions for {project_id}: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Modrinth version lookup failed for {project_id} (HTTP {})",
            resp.status()
        ));
    }

    let versions: Vec<ModrinthVersion> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Modrinth versions: {e}"))?;

    if let Some(v) = versions.into_iter().next() {
        return Ok(v);
    }

    // Fallback for shaders/resourcepacks if exact version tag isn't listed yet
    if loader == Some("iris") || loader.is_none() {
        let fallback_url = format!("{MODRINTH_API}/project/{project_id}/version");
        if let Ok(fb_resp) = client
            .get(&fallback_url)
            .header("User-Agent", USER_AGENT)
            .send()
            .await
        {
            if let Ok(fb_versions) = fb_resp.json::<Vec<ModrinthVersion>>().await {
                if let Some(v) = fb_versions.into_iter().next() {
                    return Ok(v);
                }
            }
        }
    }

    Err(format!(
        "No compatible Modrinth release found for '{project_id}' on Minecraft {mc_version}."
    ))
}

pub async fn sync_base_profile(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    include_optional_shaders: bool,
) -> Result<SyncReport, String> {
    let manifest: CuratedManifest = fetch_curated_manifest(client).await;
    let mut base_profile = load_profile(paths, BASE_PROFILE_ID)?;

    // Keep Base profile MC version, loader, name, and Java major in sync with live manifest
    if !manifest.minecraft_version.trim().is_empty()
        && base_profile.minecraft_version != manifest.minecraft_version
    {
        base_profile.minecraft_version = manifest.minecraft_version.clone();
        base_profile.name = format!("VillageMC Cozy ({})", manifest.minecraft_version);
        base_profile.java_major = recommended_java_major(&manifest.minecraft_version);
        base_profile.description = format!(
            "Curated {} {} profile with Sodium, Lithium, FerriteCore, Entity Culling & Iris Shaders. Auto-joins {}.",
            manifest.loader, manifest.minecraft_version, manifest.server_address
        );
        base_profile.loader = match manifest.loader.to_ascii_lowercase().as_str() {
            "neoforge" => ModLoader::NeoForge,
            "forge" => ModLoader::Forge,
            "vanilla" => ModLoader::Vanilla,
            _ => ModLoader::Fabric,
        };
        if !manifest.server_address.trim().is_empty() {
            base_profile.quick_play_server = Some(manifest.server_address.clone());
        }
        save_profile(paths, &base_profile)?;
    }

    let mut installed = Vec::new();
    let mut skipped = Vec::new();
    let mut warnings = Vec::new();
    let mut mod_warnings = 0usize;
    let mut expected_mod_files: HashSet<String> = HashSet::new();

    let total = manifest.entries.len().max(1);
    for (idx, entry) in manifest.entries.iter().enumerate() {
        if !entry.required && !include_optional_shaders {
            skipped.push(entry.name.clone());
            continue;
        }

        let pct = ((idx + 1) * 100 / total) as u8;
        emit_progress(
            app,
            "sync",
            format!("Syncing {}...", entry.name),
            pct.min(98),
        );

        let loader_param = if entry.kind == "mod" {
            Some(manifest.loader.as_str())
        } else if entry.kind == "shader" {
            Some("iris")
        } else {
            None
        };

        match resolve_modrinth_version(
            client,
            &entry.project_id,
            &base_profile.minecraft_version,
            loader_param,
        )
        .await
        {
            Ok(ver) => {
                if let Some(file) = ver.files.iter().find(|f| f.primary).or_else(|| ver.files.first()) {
                    let category = match entry.kind.as_str() {
                        "shader" => "shaderpacks",
                        "resourcepack" => "resourcepacks",
                        _ => "mods",
                    };
                    if category == "mods" {
                        expected_mod_files.insert(file.filename.clone());
                    }
                    let dest_dir = category_dir(paths, BASE_PROFILE_ID, category)?;
                    let dest_path = dest_dir.join(&file.filename);
                    if dest_path.exists() {
                        skipped.push(file.filename.clone());
                    } else {
                        match download_file(client, &file.url, &dest_path).await {
                            Ok(_) => installed.push(file.filename.clone()),
                            Err(e) => {
                                if category == "mods" {
                                    mod_warnings += 1;
                                }
                                warnings.push(format!("{}: {e}", entry.name));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                if entry.kind == "mod" {
                    mod_warnings += 1;
                }
                warnings.push(format!("{}: {e}", entry.name));
            }
        }
    }

    // Prune stale jars from older MC versions (e.g. 26.3 jars after upgrading to 26.4.1)
    if !expected_mod_files.is_empty() && mod_warnings == 0 {
        if let Ok(mods_dir) = category_dir(paths, BASE_PROFILE_ID, "mods") {
            if let Ok(entries) = fs::read_dir(&mods_dir) {
                for item in entries.flatten() {
                    let p = item.path();
                    if !p.is_file() {
                        continue;
                    }
                    let fname = item.file_name().to_string_lossy().to_string();
                    if fname.ends_with(".jar") && !expected_mod_files.contains(&fname) {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
    }

    let lock_path = paths.instance_dir(BASE_PROFILE_ID).join("manifest-lock.json");
    if let Ok(bytes) = serde_json::to_vec_pretty(&manifest) {
        let _ = write_atomic(&lock_path, &bytes);
    }

    emit_progress(app, "sync", "VillageMC Cozy Base profile is up to date!", 100);
    Ok(SyncReport {
        manifest_source: manifest.source,
        installed,
        skipped,
        warnings,
    })
}

pub async fn install_modrinth_modpack_by_id(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    project_id: &str,
) -> Result<ModpackImportReport, String> {
    emit_progress(app, "modpack", "Fetching Modrinth modpack metadata...", 10);
    let url = format!("{MODRINTH_API}/project/{project_id}/version");
    let resp = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch modpack versions: {e}"))?;

    let versions: Vec<ModrinthVersion> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse modpack versions: {e}"))?;
    let latest = versions
        .into_iter()
        .next()
        .ok_or_else(|| "No releases found for this modpack.".to_string())?;
    let mrpack_file = latest
        .files
        .iter()
        .find(|f| f.filename.ends_with(".mrpack"))
        .or_else(|| latest.files.first())
        .ok_or_else(|| "Modpack version has no .mrpack file.".to_string())?;

    let tmp_path = paths.root.join(format!("tmp-{}.mrpack", latest.id));
    emit_progress(
        app,
        "modpack",
        format!("Downloading {}...", mrpack_file.filename),
        25,
    );
    download_file(client, &mrpack_file.url, &tmp_path).await?;
    let report = import_mrpack_file(app, client, paths, &tmp_path).await;
    let _ = fs::remove_file(&tmp_path);
    report
}

pub async fn import_mrpack_file(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    mrpack_path: &Path,
) -> Result<ModpackImportReport, String> {
    let file = File::open(mrpack_path)
        .map_err(|e| format!("Could not open .mrpack file: {e}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Invalid .mrpack archive: {e}"))?;

    let index_json = {
        let mut entry = archive
            .by_name("modrinth.index.json")
            .map_err(|_| "Archive is missing modrinth.index.json".to_string())?;
        let mut s = String::new();
        entry
            .read_to_string(&mut s)
            .map_err(|e| format!("Failed to read modrinth.index.json: {e}"))?;
        s
    };

    let index: MrpackIndex = serde_json::from_str(&index_json)
        .map_err(|e| format!("Failed to parse modrinth.index.json: {e}"))?;

    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .unwrap_or_else(|| "1.21.1".to_string());

    let (loader, loader_version) = if let Some(v) = index.dependencies.get("fabric-loader") {
        (ModLoader::Fabric, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("neoforge") {
        (ModLoader::NeoForge, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("forge") {
        (ModLoader::Forge, Some(v.clone()))
    } else {
        (ModLoader::Vanilla, None)
    };

    let profile = Profile {
        id: slugify_id(&index.name),
        name: index.name.clone(),
        is_base: false,
        java_major: recommended_java_major(&mc_version),
        minecraft_version: mc_version,
        loader,
        loader_version,
        ram_mb: Some(6144),
        quick_play_server: None,
        description: index
            .summary
            .unwrap_or_else(|| "Imported Modrinth modpack.".to_string()),
        source: "modrinth".to_string(),
        created_at: Utc::now(),
    };

    save_profile(paths, &profile)?;
    let instance_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&instance_dir)?;

    // Extract overrides/ and client-overrides/
    emit_progress(app, "modpack", "Extracting modpack overrides...", 35);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Zip error: {e}"))?;
        let name = entry.name().to_string();
        let rel = if let Some(r) = name.strip_prefix("overrides/") {
            Some(r)
        } else if let Some(r) = name.strip_prefix("client-overrides/") {
            Some(r)
        } else {
            None
        };
        if let Some(rel_path) = rel {
            if rel_path.is_empty() || rel_path.contains("..") {
                continue;
            }
            let out_path = instance_dir.join(rel_path);
            if entry.is_dir() {
                let _ = fs::create_dir_all(&out_path);
            } else {
                if let Some(parent) = out_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Ok(mut out) = File::create(&out_path) {
                    let _ = std::io::copy(&mut entry, &mut out);
                }
            }
        }
    }

    // Download listed client files
    let client_files: Vec<&MrpackFile> = index
        .files
        .iter()
        .filter(|f| {
            f.env
                .as_ref()
                .and_then(|e| e.client.as_deref())
                .map(|c| c != "unsupported")
                .unwrap_or(true)
        })
        .collect();

    let total = client_files.len().max(1);
    let mut downloaded = 0usize;
    let mut manual_downloads = Vec::new();

    for (idx, f) in client_files.iter().enumerate() {
        if f.path.contains("..") {
            continue;
        }
        let dest = instance_dir.join(&f.path);
        let pct = (40 + ((idx + 1) * 58 / total)) as u8;
        emit_progress(
            app,
            "modpack",
            format!("Downloading modpack file ({}/{})...", idx + 1, total),
            pct.min(98),
        );

        let mut ok = false;
        for url in &f.downloads {
            if download_file(client, url, &dest).await.is_ok() {
                downloaded += 1;
                ok = true;
                break;
            }
        }
        if !ok {
            manual_downloads.push(f.path.clone());
        }
    }

    emit_progress(app, "modpack", format!("Imported '{}'!", profile.name), 100);
    Ok(ModpackImportReport {
        profile,
        files_downloaded: downloaded,
        manual_downloads,
    })
}

pub async fn import_curseforge_zip(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    zip_path: &Path,
    cf_api_key: &str,
) -> Result<ModpackImportReport, String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("Could not open CurseForge zip: {e}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Invalid CurseForge zip archive: {e}"))?;

    let manifest_raw = {
        let mut entry = archive
            .by_name("manifest.json")
            .map_err(|_| "CurseForge zip is missing manifest.json".to_string())?;
        let mut s = String::new();
        entry
            .read_to_string(&mut s)
            .map_err(|e| format!("Failed to read manifest.json: {e}"))?;
        s
    };

    let manifest: CurseForgeManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| format!("Invalid CurseForge manifest.json: {e}"))?;

    let primary_loader = manifest
        .minecraft
        .mod_loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| manifest.minecraft.mod_loaders.first());

    let (loader, loader_version) = match primary_loader {
        Some(l) if l.id.starts_with("fabric-") => (
            ModLoader::Fabric,
            Some(l.id.trim_start_matches("fabric-").to_string()),
        ),
        Some(l) if l.id.starts_with("neoforge-") => (
            ModLoader::NeoForge,
            Some(l.id.trim_start_matches("neoforge-").to_string()),
        ),
        Some(l) if l.id.starts_with("forge-") => (
            ModLoader::Forge,
            Some(l.id.trim_start_matches("forge-").to_string()),
        ),
        _ => (ModLoader::Vanilla, None),
    };

    let display_name = match &manifest.version {
        Some(v) if !v.is_empty() => format!("{} ({v})", manifest.name),
        _ => manifest.name.clone(),
    };

    let profile = Profile {
        id: slugify_id(&manifest.name),
        name: display_name,
        is_base: false,
        java_major: recommended_java_major(&manifest.minecraft.version),
        minecraft_version: manifest.minecraft.version.clone(),
        loader,
        loader_version,
        ram_mb: Some(8192),
        quick_play_server: None,
        description: "Imported CurseForge modpack.".to_string(),
        source: "curseforge".to_string(),
        created_at: Utc::now(),
    };

    save_profile(paths, &profile)?;
    let instance_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&instance_dir)?;

    let overrides_prefix = format!(
        "{}/",
        manifest
            .overrides
            .as_deref()
            .unwrap_or("overrides")
            .trim_end_matches('/')
    );

    emit_progress(app, "modpack", "Extracting CurseForge overrides...", 30);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Zip error: {e}"))?;
        let name = entry.name().to_string();
        if let Some(rel) = name.strip_prefix(&overrides_prefix) {
            if rel.is_empty() || rel.contains("..") {
                continue;
            }
            let out_path = instance_dir.join(rel);
            if entry.is_dir() {
                let _ = fs::create_dir_all(&out_path);
            } else {
                if let Some(parent) = out_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Ok(mut out) = File::create(&out_path) {
                    let _ = std::io::copy(&mut entry, &mut out);
                }
            }
        }
    }

    let mut downloaded = 0usize;
    let mut manual_downloads = Vec::new();
    let mods_dir = instance_dir.join("mods");

    if cf_api_key.trim().is_empty() {
        for f in &manifest.files {
            manual_downloads.push(format!(
                "https://www.curseforge.com/minecraft/mc-mods/{}/files/{}",
                f.project_id, f.file_id
            ));
        }
    } else {
        let total = manifest.files.len().max(1);
        for (idx, f) in manifest.files.iter().enumerate() {
            let pct = (35 + ((idx + 1) * 60 / total)) as u8;
            emit_progress(
                app,
                "modpack",
                format!("Resolving CurseForge mod ({}/{})...", idx + 1, total),
                pct.min(98),
            );
            let meta_url = format!(
                "https://api.curseforge.com/v1/mods/{}/files/{}",
                f.project_id, f.file_id
            );
            let resp = client
                .get(&meta_url)
                .header("x-api-key", cf_api_key.trim())
                .send()
                .await;

            let mut ok = false;
            if let Ok(r) = resp {
                if r.status().is_success() {
                    if let Ok(val) = r.json::<serde_json::Value>().await {
                        if let (Some(dl), Some(fname)) = (
                            val["data"]["downloadUrl"].as_str(),
                            val["data"]["fileName"].as_str(),
                        ) {
                            if download_file(client, dl, &mods_dir.join(fname))
                                .await
                                .is_ok()
                            {
                                downloaded += 1;
                                ok = true;
                            }
                        }
                    }
                }
            }
            if !ok {
                manual_downloads.push(format!(
                    "https://www.curseforge.com/minecraft/mc-mods/{}/files/{}",
                    f.project_id, f.file_id
                ));
            }
        }
    }

    emit_progress(app, "modpack", format!("Imported '{}'!", profile.name), 100);
    Ok(ModpackImportReport {
        profile,
        files_downloaded: downloaded,
        manual_downloads,
    })
}

pub async fn download_file(client: &Client, url: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create dir {}: {e}", parent.display()))?;
    }
    let resp = client
        .get(url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("Download failed for {url}: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {} downloading {url}", resp.status()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading bytes from {url}: {e}"))?;

    write_atomic(dest, &bytes)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModUpdateCandidate {
    pub current_file: String,
    pub new_file: String,
    pub download_url: String,
    pub version_number: String,
}

#[derive(Debug, Deserialize)]
struct ModrinthUpdateVersion {
    version_number: String,
    files: Vec<ModrinthUpdateFile>,
}

#[derive(Debug, Deserialize)]
struct ModrinthUpdateFile {
    url: String,
    filename: String,
    primary: bool,
    hashes: HashMap<String, String>,
}

pub async fn check_mod_updates(
    client: &Client,
    paths: &LauncherPaths,
    profile_id: &str,
) -> Result<Vec<ModUpdateCandidate>, String> {
    let profile = load_profile(paths, profile_id)?;
    let mods_dir = category_dir(paths, profile_id, "mods")?;

    let mut hash_to_file: HashMap<String, String> = HashMap::new();
    let entries = fs::read_dir(&mods_dir)
        .map_err(|e| format!("Failed to read mods folder: {e}"))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.ends_with(".jar") {
            continue;
        }
        if let Ok(bytes) = fs::read(&path) {
            let mut hasher = Sha1::new();
            hasher.update(&bytes);
            let digest = hex::encode(hasher.finalize());
            hash_to_file.insert(digest, fname);
        }
    }

    if hash_to_file.is_empty() {
        return Ok(vec![]);
    }

    let hashes: Vec<String> = hash_to_file.keys().cloned().collect();
    let loader_str = modrinth_loader_str(&profile.loader);
    let url = format!("{MODRINTH_API}/version_files/update");
    let resp = client
        .post(&url)
        .header("User-Agent", USER_AGENT)
        .json(&json!({
            "hashes": hashes,
            "algorithm": "sha1",
            "loaders": [loader_str],
            "game_versions": [profile.minecraft_version]
        }))
        .send()
        .await
        .map_err(|e| format!("Modrinth update check failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Modrinth update API returned HTTP {}", resp.status()));
    }

    let latest_map: HashMap<String, ModrinthUpdateVersion> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Modrinth update response: {e}"))?;

    let mut updates = Vec::new();
    for (current_hash, latest) in latest_map {
        let Some(current_file) = hash_to_file.get(&current_hash) else {
            continue;
        };
        let Some(primary) = latest
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| latest.files.first())
        else {
            continue;
        };
        let latest_hash = primary.hashes.get("sha1").map(|s| s.as_str()).unwrap_or("");
        if !latest_hash.eq_ignore_ascii_case(&current_hash) {
            updates.push(ModUpdateCandidate {
                current_file: current_file.clone(),
                new_file: primary.filename.clone(),
                download_url: primary.url.clone(),
                version_number: latest.version_number,
            });
        }
    }

    updates.sort_by(|a, b| a.current_file.to_lowercase().cmp(&b.current_file.to_lowercase()));
    Ok(updates)
}

pub async fn apply_mod_updates(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    profile_id: &str,
    updates: Vec<ModUpdateCandidate>,
) -> Result<usize, String> {
    let profile = load_profile(paths, profile_id)?;
    if profile.is_base {
        return Err(
            "Use 'Sync Base' to update the locked VillageMC Base profile.".to_string(),
        );
    }

    let mods_dir = category_dir(paths, profile_id, "mods")?;
    let total = updates.len().max(1);
    let mut updated = 0usize;

    for (idx, item) in updates.into_iter().enumerate() {
        let pct = ((idx + 1) * 100 / total) as u8;
        emit_progress(
            app,
            "mods",
            format!("Updating {} -> {}...", item.current_file, item.new_file),
            pct.min(98),
        );
        let new_path = mods_dir.join(&item.new_file);
        download_file(client, &item.download_url, &new_path).await?;
        if item.current_file != item.new_file {
            let _ = fs::remove_file(mods_dir.join(&item.current_file));
        }
        updated += 1;
    }

    emit_progress(app, "mods", format!("Updated {updated} mod(s)!"), 100);
    Ok(updated)
}

#[derive(Debug, Deserialize)]
struct ServerPackFileEntry {
    path: String,
    sha1: String,
}

#[derive(Debug, Deserialize)]
struct ServerPackFilesResponse {
    files: Vec<ServerPackFileEntry>,
}

fn parse_ram_string_mb(ram: &str) -> u32 {
    let trimmed = ram.trim().to_ascii_uppercase();
    if let Some(g) = trimmed.strip_suffix('G') {
        if let Ok(n) = g.trim().parse::<u32>() {
            return (n * 1024).clamp(2048, 16384);
        }
    }
    if let Some(m) = trimmed.strip_suffix('M') {
        if let Ok(n) = m.trim().parse::<u32>() {
            return n.clamp(2048, 16384);
        }
    }
    8192
}

pub async fn install_server_modpack(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    pack_id: &str,
) -> Result<ModpackImportReport, String> {
    emit_progress(app, "modpack", "Checking VillageMC server modpacks...", 5);
    let server_resp = fetch_server_modpacks(client).await?;
    let pack = server_resp
        .modpacks
        .iter()
        .find(|m| m.id == pack_id)
        .ok_or_else(|| format!("Server modpack '{pack_id}' not found on VillageMC."))?
        .clone();

    let server_addr = format!("{DEFAULT_SERVER_ADDRESS}:{}", server_resp.modpack_port);

    // Hybrid path 1: Modrinth-hosted pack with project_id -> download from Modrinth CDN
    if pack.source.eq_ignore_ascii_case("modrinth") && !pack.project_id.trim().is_empty() {
        emit_progress(
            app,
            "modpack",
            format!("Downloading '{}' from Modrinth...", pack.name),
            12,
        );
        if let Ok(mut report) =
            install_modrinth_modpack_by_id(app, client, paths, pack.project_id.trim()).await
        {
            report.profile.quick_play_server = Some(server_addr);
            report.profile.ram_mb = Some(parse_ram_string_mb(&pack.ram));
            save_profile(paths, &report.profile)?;
            return Ok(report);
        }
    }

    // Hybrid path 2: Stream exact mods & configs directly from VillageMC server
    let loader = match pack.loader.to_ascii_lowercase().as_str() {
        "fabric" => ModLoader::Fabric,
        "neoforge" => ModLoader::NeoForge,
        "forge" => ModLoader::Forge,
        _ => ModLoader::Vanilla,
    };

    let mc_version = if pack.mc_version.trim().is_empty() {
        "1.21.1".to_string()
    } else {
        pack.mc_version.trim().to_string()
    };

    let profile_id = format!("server-{}", pack.id);
    let profile = Profile {
        id: profile_id.clone(),
        name: pack.name.clone(),
        is_base: false,
        java_major: recommended_java_major(&mc_version),
        minecraft_version: mc_version,
        loader,
        loader_version: if pack.loader_version.trim().is_empty() {
            None
        } else {
            Some(pack.loader_version.trim().to_string())
        },
        ram_mb: Some(parse_ram_string_mb(&pack.ram)),
        quick_play_server: Some(server_addr),
        description: format!(
            "Synced from VillageMC Server ({} · {} mods).",
            pack.loader, pack.mod_count
        ),
        source: format!("villagemc-server:{}", pack.source),
        created_at: Utc::now(),
    };

    save_profile(paths, &profile)?;
    let instance_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&instance_dir)?;

    emit_progress(
        app,
        "modpack",
        format!("Fetching file manifest for '{}'...", pack.name),
        15,
    );

    let files_url = format!(
        "{MODPACKS_ENDPOINT}/{}/files",
        urlencoding::encode(&pack.id)
    );
    let files_resp: ServerPackFilesResponse = client
        .get(&files_url)
        .send()
        .await
        .map_err(|e| format!("Failed fetching server modpack files: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid server modpack file list: {e}"))?;

    let to_download: Vec<(String, std::path::PathBuf)> = files_resp
        .files
        .into_iter()
        .filter_map(|entry| {
            if entry.path.contains("..") {
                return None;
            }
            let dest = instance_dir.join(&entry.path);
            if verify_sha1(&dest, Some(&entry.sha1)) {
                return None;
            }
            let url = format!(
                "{MODPACKS_ENDPOINT}/{}/file?path={}",
                urlencoding::encode(&pack.id),
                urlencoding::encode(&entry.path)
            );
            Some((url, dest))
        })
        .collect();

    let total = to_download.len();
    if total > 0 {
        emit_progress(
            app,
            "modpack",
            format!("Syncing {total} files for '{}' from VillageMC...", pack.name),
            30,
        );

        let completed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let results: Vec<Result<(), String>> = stream::iter(to_download)
            .map(|(url, dest)| {
                let c = client.clone();
                let app_ref = app.clone();
                let done_ref = completed.clone();
                let pack_name = pack.name.clone();
                async move {
                    let res = download_file(&c, &url, &dest).await;
                    let n = done_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    let pct = (30 + (n * 68 / total)) as u8;
                    emit_progress(
                        &app_ref,
                        "modpack",
                        format!("Downloading '{}' ({n}/{total})...", pack_name),
                        pct.min(98),
                    );
                    res
                }
            })
            .buffer_unordered(8)
            .collect()
            .await;

        for r in results {
            r?;
        }
    }

    emit_progress(
        app,
        "modpack",
        format!("'{}' is synced and ready to play!", profile.name),
        100,
    );

    Ok(ModpackImportReport {
        profile,
        files_downloaded: total,
        manual_downloads: vec![],
    })
}
