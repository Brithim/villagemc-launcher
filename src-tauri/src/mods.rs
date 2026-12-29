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
const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";
const USER_AGENT: &str = "VillageMC-Launcher/0.3.2 (https://villagemc.xyz)";

fn default_source_modrinth() -> String {
    "modrinth".to_string()
}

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
    #[serde(default = "default_source_modrinth")]
    pub source: String, // "modrinth" | "curseforge"
    #[serde(default)]
    pub website_url: Option<String>,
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

fn extract_modrinth_slug_from_url(query: &str) -> Option<String> {
    let trimmed = query.trim();
    let without_proto = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let without_www = without_proto
        .strip_prefix("www.")
        .unwrap_or(without_proto);
    let rest = without_www.strip_prefix("modrinth.com/")?;
    let mut parts = rest.split('/');
    let section = parts.next()?;
    if matches!(
        section,
        "mod" | "shader" | "resourcepack" | "modpack" | "plugin" | "datapack" | "project"
    ) {
        let slug = parts
            .next()?
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .trim();
        if !slug.is_empty() {
            return Some(slug.to_string());
        }
    }
    None
}

fn extract_curseforge_slug_from_url(query: &str) -> Option<(Option<u32>, String)> {
    let trimmed = query.trim();
    let without_proto = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let without_www = without_proto
        .strip_prefix("www.")
        .unwrap_or(without_proto);
    let rest = without_www.strip_prefix("curseforge.com/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("minecraft") {
        let class_id = match parts[1].to_ascii_lowercase().as_str() {
            "mc-mods" => Some(6),
            "modpacks" => Some(4471),
            "shaders" | "customization" => Some(6552),
            "texture-packs" => Some(12),
            _ => None,
        };
        let slug = parts[2].split(['?', '#']).next().unwrap_or("").trim();
        if !slug.is_empty() {
            return Some((class_id, slug.to_string()));
        }
    } else if parts.len() >= 2 && parts[0].eq_ignore_ascii_case("projects") {
        let slug = parts[1].split(['?', '#']).next().unwrap_or("").trim();
        if !slug.is_empty() {
            return Some((None, slug.to_string()));
        }
    }
    None
}

fn modrinth_web_url(project_type: &str, slug: &str) -> String {
    let seg = match project_type {
        "shader" | "resourcepack" | "modpack" | "plugin" | "datapack" => project_type,
        _ => "mod",
    };
    format!("https://modrinth.com/{seg}/{slug}")
}

pub async fn search_modrinth(
    client: &Client,
    query: &str,
    project_type: &str, // "mod" | "modpack" | "shader" | "resourcepack"
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ModrinthHit>, String> {
    // Support pasting a direct https://modrinth.com/... URL right into the search box
    if let Some(slug) = extract_modrinth_slug_from_url(query) {
        let proj_url = format!("{MODRINTH_API}/project/{}", urlencoding::encode(&slug));
        if let Ok(resp) = client
            .get(&proj_url)
            .header("User-Agent", USER_AGENT)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let (Some(id), Some(title)) = (val["id"].as_str(), val["title"].as_str()) {
                        let resolved_slug = val["slug"].as_str().unwrap_or(&slug).to_string();
                        let resolved_type = val["project_type"]
                            .as_str()
                            .unwrap_or(project_type)
                            .to_string();
                        let web_url = modrinth_web_url(&resolved_type, &resolved_slug);
                        return Ok(vec![ModrinthHit {
                            project_id: id.to_string(),
                            slug: resolved_slug,
                            title: title.to_string(),
                            description: val["description"].as_str().unwrap_or("").to_string(),
                            icon_url: val["icon_url"].as_str().map(|s| s.to_string()),
                            downloads: val["downloads"].as_u64().unwrap_or(0),
                            project_type: resolved_type,
                            author: "Modrinth".to_string(),
                            source: "modrinth".to_string(),
                            website_url: Some(web_url),
                        }]);
                    }
                }
            }
        }
    }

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

    let mut parsed: ModrinthSearchResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Modrinth search response: {e}"))?;
    for hit in &mut parsed.hits {
        if hit.website_url.is_none() && !hit.slug.is_empty() {
            hit.website_url = Some(modrinth_web_url(&hit.project_type, &hit.slug));
        }
    }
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

    // Fallback 1: If exact minor version (e.g. 26.4.1) has no tag yet, try same loader on any version in the same series (e.g. 26.4 or 26.3)
    if let Some(l) = loader {
        let fb_url = format!(
            "{MODRINTH_API}/project/{project_id}/version?loaders={}",
            urlencoding::encode(&format!("[\"{l}\"]"))
        );
        if let Ok(fb_resp) = client
            .get(&fb_url)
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

    // Fallback 2: for shaders/resourcepacks if exact version tag isn't listed yet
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

async fn resolve_curseforge_file_download(
    client: &Client,
    cf_api_key: &str,
    mod_id: &str,
    mc_version: &str,
    loader: Option<&str>,
    kind: &str,
) -> Result<(String, String), String> {
    if cf_api_key.trim().is_empty() {
        return Err("CurseForge API key not set in Settings".to_string());
    }

    let mut urls: Vec<String> = Vec::new();
    if kind == "mod" {
        let mut filtered = format!(
            "{CURSEFORGE_API}/mods/{mod_id}/files?pageSize=10&gameVersion={}",
            urlencoding::encode(mc_version)
        );
        if let Some(lt) = curseforge_loader_type(loader) {
            filtered.push_str(&format!("&modLoaderType={lt}"));
        }
        urls.push(filtered);
    } else {
        // For shaders & resource packs, try matching MC version first, then latest overall
        urls.push(format!(
            "{CURSEFORGE_API}/mods/{mod_id}/files?pageSize=10&gameVersion={}",
            urlencoding::encode(mc_version)
        ));
        urls.push(format!("{CURSEFORGE_API}/mods/{mod_id}/files?pageSize=10"));
    }

    for url in urls {
        let resp = client
            .get(&url)
            .header("Accept", "application/json")
            .header("x-api-key", cf_api_key.trim())
            .send()
            .await
            .map_err(|e| format!("CurseForge request failed: {e}"))?;
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(raw) = resp.json::<serde_json::Value>().await {
            if let Some(arr) = raw["data"].as_array() {
                for item in arr {
                    if let (Some(fname), Some(dl)) = (
                        item["fileName"].as_str(),
                        item["downloadUrl"].as_str(),
                    ) {
                        return Ok((fname.to_string(), dl.to_string()));
                    }
                }
            }
        }
    }

    Err(format!(
        "No downloadable CurseForge file found for {mod_id} (MC {mc_version})"
    ))
}

fn enable_resource_pack_in_options(instance_dir: &Path, filename: &str) {
    let options_path = instance_dir.join("options.txt");
    let token = format!("\"file/{filename}\"");
    let raw = fs::read_to_string(&options_path).unwrap_or_default();
    let mut lines: Vec<String> = raw.lines().map(|l| l.to_string()).collect();
    let mut found = false;

    for line in &mut lines {
        if let Some(rest) = line.strip_prefix("resourcePacks:") {
            found = true;
            if rest.contains(&token) {
                return;
            }
            let trimmed = rest.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let inner = trimmed[1..trimmed.len() - 1].trim();
                let updated = if inner.is_empty() {
                    format!("resourcePacks:[\"vanilla\",{token}]")
                } else {
                    format!("resourcePacks:[{inner},{token}]")
                };
                *line = updated;
            }
        }
    }

    if !found {
        lines.push(format!("resourcePacks:[\"vanilla\",{token}]"));
    }
    let _ = write_atomic(&options_path, (lines.join("\n") + "\n").as_bytes());
}

pub async fn sync_base_profile(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    cf_api_key: &str,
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

    let instance_dir = paths.instance_dir(BASE_PROFILE_ID);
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

        let is_curseforge = entry.source.eq_ignore_ascii_case("curseforge")
            || (!entry.project_id.is_empty()
                && entry.project_id.chars().all(|c| c.is_ascii_digit()));

        let resolved: Result<(String, String), String> = if is_curseforge {
            resolve_curseforge_file_download(
                client,
                cf_api_key,
                &entry.project_id,
                &base_profile.minecraft_version,
                loader_param,
                &entry.kind,
            )
            .await
        } else {
            resolve_modrinth_version(
                client,
                &entry.project_id,
                &base_profile.minecraft_version,
                loader_param,
            )
            .await
            .and_then(|ver| {
                ver.files
                    .iter()
                    .find(|f| f.primary)
                    .or_else(|| ver.files.first())
                    .map(|f| (f.filename.clone(), f.url.clone()))
                    .ok_or_else(|| format!("No downloadable file for {}", entry.name))
            })
        };

        match resolved {
            Ok((filename, dl_url)) => {
                let category = match entry.kind.as_str() {
                    "shader" => "shaderpacks",
                    "resourcepack" => "resourcepacks",
                    _ => "mods",
                };
                if category == "mods" {
                    expected_mod_files.insert(filename.clone());
                }
                let dest_dir = category_dir(paths, BASE_PROFILE_ID, category)?;
                let dest_path = dest_dir.join(&filename);
                if dest_path.exists() {
                    skipped.push(filename.clone());
                } else {
                    match download_file(client, &dl_url, &dest_path).await {
                        Ok(_) => installed.push(filename.clone()),
                        Err(e) => {
                            if category == "mods" {
                                mod_warnings += 1;
                            }
                            warnings.push(format!("{}: {e}", entry.name));
                            continue;
                        }
                    }
                }
                // Auto-enable required resource packs in options.txt so they load in-game immediately
                if category == "resourcepacks" && entry.required {
                    enable_resource_pack_in_options(&instance_dir, &filename);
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
    cf_api_key: &str,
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
    let target_profile_id = format!("server-{}", pack.id);
    let target_ram = parse_ram_string_mb(&pack.ram);

    // Helper closure to re-home an upstream-imported client modpack under `server-<pack_id>`
    // so Smart Auto-Start & Kick Confirmation always recognize it as linked to this server pack.
    let rehome_as_server_profile = |mut report: ModpackImportReport,
                                    source_label: &str|
     -> Result<ModpackImportReport, String> {
        let old_dir = paths.instance_dir(&report.profile.id);
        let new_dir = paths.instance_dir(&target_profile_id);
        if old_dir != new_dir {
            if new_dir.exists() {
                let _ = fs::remove_dir_all(&new_dir);
            }
            if fs::rename(&old_dir, &new_dir).is_err() {
                crate::profiles::copy_dir_recursive(&old_dir, &new_dir)?;
                let _ = fs::remove_dir_all(&old_dir);
            }
        }
        report.profile.id = target_profile_id.clone();
        report.profile.name = pack.name.clone();
        report.profile.quick_play_server = Some(server_addr.clone());
        report.profile.ram_mb = Some(target_ram);
        report.profile.source = format!("villagemc-server:{source_label}-client");
        report.profile.description = format!(
            "Official {} client modpack linked to VillageMC Server (port {}).",
            source_label, server_resp.modpack_port
        );
        save_profile(paths, &report.profile)?;
        Ok(report)
    };

    // Priority 1: Modrinth official client modpack (.mrpack)
    if pack.source.eq_ignore_ascii_case("modrinth") {
        let resolved_pid = if !pack.project_id.trim().is_empty() {
            Some(pack.project_id.trim().to_string())
        } else {
            search_modrinth(
                client,
                &pack.name,
                "modpack",
                if pack.mc_version.trim().is_empty() {
                    None
                } else {
                    Some(pack.mc_version.as_str())
                },
                None,
            )
            .await
            .ok()
            .and_then(|hits| hits.into_iter().next().map(|h| h.project_id))
        };

        if let Some(pid) = resolved_pid {
            emit_progress(
                app,
                "modpack",
                format!("Downloading official Modrinth client pack for '{}'...", pack.name),
                12,
            );
            if let Ok(report) = install_modrinth_modpack_by_id(app, client, paths, &pid).await {
                return rehome_as_server_profile(report, "modrinth");
            }
        }
    }

    // Priority 2: CurseForge official client modpack (.zip)
    if pack.source.eq_ignore_ascii_case("curseforge") && !cf_api_key.trim().is_empty() {
        let mc_opt = if pack.mc_version.trim().is_empty() {
            None
        } else {
            Some(pack.mc_version.as_str())
        };
        let resolved_cf_id = if !pack.project_id.trim().is_empty() {
            Some(pack.project_id.trim().to_string())
        } else {
            // Try normalized name first (e.g. "Vault Hunters Third Edition" -> "Vault Hunters 3rd Edition"),
            // then exact name, then first two words (sorted by downloads) so we always match the real official pack!
            let normalized = pack
                .name
                .replace("Third", "3rd")
                .replace("Second", "2nd")
                .replace("First", "1st");
            let short_name: String = pack
                .name
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            let mut found: Option<String> = None;
            for candidate in [&normalized, &pack.name, &short_name] {
                if candidate.trim().is_empty() {
                    continue;
                }
                if let Ok(hits) =
                    search_curseforge(client, cf_api_key, candidate, "modpack", mc_opt, None).await
                {
                    if let Some(best) = hits.into_iter().next() {
                        found = Some(best.project_id);
                        break;
                    }
                }
            }
            found
        };

        if let Some(cf_id) = resolved_cf_id {
            emit_progress(
                app,
                "modpack",
                format!("Downloading official CurseForge client pack for '{}'...", pack.name),
                12,
            );
            if let Ok(report) =
                install_curseforge_modpack_by_id(app, client, paths, cf_api_key, &cf_id).await
            {
                return rehome_as_server_profile(report, "curseforge");
            }
        }
    }

    // Priority 3 (Fallback): Stream mods & configs directly from VillageMC server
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

fn curseforge_class_id(project_type: &str) -> u32 {
    match project_type {
        "modpack" => 4471,
        "shader" => 6552,
        "resourcepack" => 12,
        _ => 6, // mods
    }
}

fn curseforge_loader_type(loader: Option<&str>) -> Option<u32> {
    match loader?.to_ascii_lowercase().as_str() {
        "forge" => Some(1),
        "fabric" => Some(4),
        "neoforge" => Some(6),
        _ => None,
    }
}

pub async fn search_curseforge(
    client: &Client,
    cf_api_key: &str,
    query: &str,
    project_type: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ModrinthHit>, String> {
    if cf_api_key.trim().is_empty() {
        return Err(
            "CurseForge API key is not configured yet. Add your key in Settings → Authentication & API Keys."
                .to_string(),
        );
    }

    let url = if let Some((url_class_id, slug)) = extract_curseforge_slug_from_url(query) {
        let mut u = format!(
            "{CURSEFORGE_API}/mods/search?gameId=432&slug={}",
            urlencoding::encode(&slug)
        );
        if let Some(cid) = url_class_id {
            u.push_str(&format!("&classId={cid}"));
        }
        u
    } else {
        let class_id = curseforge_class_id(project_type);
        let mut u = format!(
            "{CURSEFORGE_API}/mods/search?gameId=432&classId={class_id}&sortField=2&sortOrder=desc&pageSize=20"
        );
        if !query.trim().is_empty() {
            u.push_str(&format!("&searchFilter={}", urlencoding::encode(query.trim())));
        }
        if project_type == "mod" || project_type == "modpack" {
            if let Some(ver) = mc_version.filter(|v| !v.trim().is_empty()) {
                u.push_str(&format!("&gameVersion={}", urlencoding::encode(ver.trim())));
            }
            if project_type == "mod" {
                if let Some(lt) = curseforge_loader_type(loader) {
                    u.push_str(&format!("&modLoaderType={lt}"));
                }
            }
        }
        u
    };

    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .header("x-api-key", cf_api_key.trim())
        .send()
        .await
        .map_err(|e| format!("CurseForge search failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "CurseForge API returned HTTP {} (check your CurseForge API key in Settings).",
            resp.status()
        ));
    }

    let raw: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid CurseForge search JSON: {e}"))?;

    let hits = raw["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    let id = m["id"].as_u64()?;
                    let title = m["name"].as_str()?.to_string();
                    let slug = m["slug"].as_str().unwrap_or("").to_string();
                    let description = m["summary"].as_str().unwrap_or("").to_string();
                    let icon_url = m["logo"]["thumbnailUrl"]
                        .as_str()
                        .or_else(|| m["logo"]["url"].as_str())
                        .map(|s| s.to_string());
                    let downloads = m["downloadCount"].as_u64().unwrap_or(0);
                    let author = m["authors"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|a| a["name"].as_str())
                        .unwrap_or("CurseForge")
                        .to_string();
                    let website_url = m["links"]["websiteUrl"]
                        .as_str()
                        .map(|s| s.to_string())
                        .or_else(|| {
                            if slug.is_empty() {
                                None
                            } else {
                                let seg = match project_type {
                                    "modpack" => "modpacks",
                                    "shader" => "shaders",
                                    "resourcepack" => "texture-packs",
                                    _ => "mc-mods",
                                };
                                Some(format!("https://www.curseforge.com/minecraft/{seg}/{slug}"))
                            }
                        });
                    Some(ModrinthHit {
                        project_id: id.to_string(),
                        slug,
                        title,
                        description,
                        icon_url,
                        downloads,
                        project_type: project_type.to_string(),
                        author,
                        source: "curseforge".to_string(),
                        website_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(hits)
}

pub async fn search_catalog(
    client: &Client,
    cf_api_key: &str,
    query: &str,
    project_type: &str,
    source_filter: &str, // "all" | "modrinth" | "curseforge"
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ModrinthHit>, String> {
    // Direct URL paste automatically routes to the matching platform
    if extract_modrinth_slug_from_url(query).is_some() {
        return search_modrinth(client, query, project_type, mc_version, loader).await;
    }
    if extract_curseforge_slug_from_url(query).is_some() {
        return search_curseforge(client, cf_api_key, query, project_type, mc_version, loader).await;
    }

    match source_filter {
        "modrinth" => search_modrinth(client, query, project_type, mc_version, loader).await,
        "curseforge" => {
            search_curseforge(client, cf_api_key, query, project_type, mc_version, loader).await
        }
        _ => {
            let (mr_res, cf_res) = tokio::join!(
                search_modrinth(client, query, project_type, mc_version, loader),
                search_curseforge(client, cf_api_key, query, project_type, mc_version, loader)
            );
            let mut combined: Vec<ModrinthHit> = Vec::new();
            let mr_ok = match mr_res {
                Ok(mut list) => {
                    combined.append(&mut list);
                    true
                }
                Err(_) => false,
            };
            if let Ok(mut cf_list) = cf_res {
                combined.append(&mut cf_list);
            } else if !mr_ok {
                return Err("Both Modrinth and CurseForge searches failed.".to_string());
            }
            combined.sort_by(|a, b| b.downloads.cmp(&a.downloads));
            Ok(combined)
        }
    }
}

pub async fn install_curseforge_project(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    cf_api_key: &str,
    profile_id: &str,
    mod_id: &str,
    project_type: &str,
) -> Result<Vec<String>, String> {
    if cf_api_key.trim().is_empty() {
        return Err(
            "CurseForge API key is required to download CurseForge files. Add it in Settings."
                .to_string(),
        );
    }

    let profile = load_profile(paths, profile_id)?;
    if profile.is_base && project_type == "mod" {
        return Err(
            "VillageMC Base profile mods are locked. Create a Custom Profile to install extra CurseForge mods!"
                .to_string(),
        );
    }

    let mut installed = Vec::new();
    let mut visited = HashSet::new();
    install_cf_mod_once(
        app,
        client,
        paths,
        cf_api_key,
        &profile,
        mod_id,
        project_type,
        &mut visited,
        &mut installed,
        true,
    )
    .await?;
    Ok(installed)
}

#[allow(clippy::too_many_arguments)]
async fn install_cf_mod_once(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    cf_api_key: &str,
    profile: &Profile,
    mod_id: &str,
    project_type: &str,
    visited: &mut HashSet<String>,
    installed: &mut Vec<String>,
    resolve_deps: bool,
) -> Result<(), String> {
    if !visited.insert(mod_id.to_string()) {
        return Ok(());
    }

    let mut url = format!("{CURSEFORGE_API}/mods/{mod_id}/files?pageSize=10");
    if project_type == "mod" {
        url.push_str(&format!(
            "&gameVersion={}",
            urlencoding::encode(&profile.minecraft_version)
        ));
        if let Some(lt) = curseforge_loader_type(Some(modrinth_loader_str(&profile.loader))) {
            url.push_str(&format!("&modLoaderType={lt}"));
        }
    }

    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .header("x-api-key", cf_api_key.trim())
        .send()
        .await
        .map_err(|e| format!("Failed to fetch CurseForge files for {mod_id}: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "CurseForge files API returned HTTP {} for mod {mod_id}.",
            resp.status()
        ));
    }

    let raw: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid CurseForge files JSON: {e}"))?;

    let mut chosen_val = raw["data"].as_array().and_then(|arr| arr.first()).cloned();

    // Fallback: if exact MC minor version (e.g. 26.4.1) has no CurseForge file yet, try same loader
    if chosen_val.is_none() && project_type == "mod" {
        let mut fb_url = format!("{CURSEFORGE_API}/mods/{mod_id}/files?pageSize=10");
        if let Some(lt) = curseforge_loader_type(Some(modrinth_loader_str(&profile.loader))) {
            fb_url.push_str(&format!("&modLoaderType={lt}"));
        }
        if let Ok(fb_resp) = client
            .get(&fb_url)
            .header("Accept", "application/json")
            .header("x-api-key", cf_api_key.trim())
            .send()
            .await
        {
            if fb_resp.status().is_success() {
                if let Ok(fb_raw) = fb_resp.json::<serde_json::Value>().await {
                    chosen_val = fb_raw["data"].as_array().and_then(|arr| arr.first()).cloned();
                }
            }
        }
    }

    let chosen = chosen_val.as_ref().ok_or_else(|| {
        format!(
            "No CurseForge release found for mod {mod_id} on MC {}.",
            profile.minecraft_version
        )
    })?;

    let filename = chosen["fileName"]
        .as_str()
        .ok_or_else(|| "Missing fileName in CurseForge response".to_string())?
        .to_string();
    let dl_url = chosen["downloadUrl"].as_str().ok_or_else(|| {
        format!(
            "This CurseForge author disabled third-party downloads. Download '{filename}' manually from CurseForge and import it via 'Import File(s)'."
        )
    })?;

    let category = match project_type {
        "shader" => "shaderpacks",
        "resourcepack" => "resourcepacks",
        _ => "mods",
    };

    let dest_dir = category_dir(paths, &profile.id, category)?;
    let dest_path = dest_dir.join(&filename);
    emit_progress(app, "mods", format!("Downloading {filename}..."), 55);
    download_file(client, dl_url, &dest_path).await?;
    installed.push(filename);

    // Resolve required dependencies (relationType == 3) 1 level deep
    if resolve_deps && project_type == "mod" {
        if let Some(deps) = chosen["dependencies"].as_array() {
            for dep in deps {
                if dep["relationType"].as_u64() == Some(3) {
                    if let Some(dep_id) = dep["modId"].as_u64() {
                        let dep_str = dep_id.to_string();
                        if !visited.contains(&dep_str) {
                            let _ = Box::pin(install_cf_mod_once(
                                app,
                                client,
                                paths,
                                cf_api_key,
                                profile,
                                &dep_str,
                                project_type,
                                visited,
                                installed,
                                false,
                            ))
                            .await;
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

pub async fn install_curseforge_modpack_by_id(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    cf_api_key: &str,
    mod_id: &str,
) -> Result<ModpackImportReport, String> {
    if cf_api_key.trim().is_empty() {
        return Err(
            "CurseForge API key is required to install CurseForge modpacks. Add it in Settings."
                .to_string(),
        );
    }

    emit_progress(app, "modpack", "Fetching CurseForge modpack files...", 10);
    let url = format!("{CURSEFORGE_API}/mods/{mod_id}/files?pageSize=5");
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .header("x-api-key", cf_api_key.trim())
        .send()
        .await
        .map_err(|e| format!("Failed to fetch CurseForge modpack files: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "CurseForge modpack lookup failed (HTTP {}).",
            resp.status()
        ));
    }

    let raw: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid CurseForge modpack JSON: {e}"))?;

    let chosen = raw["data"]
        .as_array()
        .and_then(|arr| arr.first())
        .ok_or_else(|| "No downloadable release found for this CurseForge modpack.".to_string())?;

    let dl_url = chosen["downloadUrl"].as_str().ok_or_else(|| {
        "This CurseForge modpack has third-party downloads disabled — download the .zip from CurseForge and import it via 'Import .mrpack / CurseForge .zip'."
            .to_string()
    })?;

    let tmp_path = paths.root.join(format!("tmp-cf-{mod_id}.zip"));
    emit_progress(app, "modpack", "Downloading CurseForge modpack archive...", 22);
    download_file(client, dl_url, &tmp_path).await?;
    let report = import_curseforge_zip(app, client, paths, &tmp_path, cf_api_key).await;
    let _ = fs::remove_file(&tmp_path);
    report
}
