use crate::auth::ensure_valid_account;
use crate::config::{write_atomic, AppSettings, LauncherPaths};
use crate::java::{emit_progress, ensure_java_runtime};
use crate::profiles::{ensure_instance_subdirs, load_profile, ModLoader, Profile};
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const MOJANG_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const FABRIC_META_URL: &str = "https://meta.fabricmc.net/v2";

#[derive(Debug, Clone, Serialize)]
pub struct GameLogEvent {
    pub stream: String, // "stdout" | "stderr" | "system"
    pub line: String,
}

#[derive(Debug, Deserialize)]
struct VersionManifest {
    versions: Vec<VersionEntry>,
}

#[derive(Debug, Deserialize)]
struct VersionEntry {
    id: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct VersionMeta {
    id: String,
    #[serde(rename = "mainClass")]
    main_class: String,
    #[serde(rename = "assetIndex")]
    asset_index: AssetIndexRef,
    downloads: VersionDownloads,
    libraries: Vec<MojangLibrary>,
}

#[derive(Debug, Deserialize)]
struct AssetIndexRef {
    id: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct VersionDownloads {
    client: DownloadArtifact,
}

#[derive(Debug, Deserialize)]
struct DownloadArtifact {
    url: String,
    sha1: Option<String>,
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MojangLibrary {
    name: String,
    downloads: Option<LibraryDownloads>,
    rules: Option<Vec<LibraryRule>>,
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LibraryDownloads {
    artifact: Option<DownloadArtifact>,
}

#[derive(Debug, Deserialize)]
struct LibraryRule {
    action: String,
    os: Option<OsRule>,
}

#[derive(Debug, Deserialize)]
struct OsRule {
    name: Option<String>,
    arch: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AssetIndexFile {
    objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Deserialize)]
struct AssetObject {
    hash: String,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderListItem {
    loader: FabricLoaderVersion,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderVersion {
    version: String,
    stable: bool,
}

#[derive(Debug, Deserialize)]
struct FabricProfileJson {
    #[serde(rename = "mainClass")]
    main_class: String,
    libraries: Vec<FabricLibrary>,
}

#[derive(Debug, Deserialize)]
struct FabricLibrary {
    name: String,
    url: Option<String>,
}

fn emit_log(app: &AppHandle, stream: &str, line: impl Into<String>) {
    let _ = app.emit(
        "game-log",
        GameLogEvent {
            stream: stream.to_string(),
            line: line.into(),
        },
    );
}

fn current_mojang_os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn current_mojang_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "x64"
    }
}

fn arch_matches(rule_arch: &str) -> bool {
    let cur = current_mojang_arch();
    match rule_arch.to_ascii_lowercase().as_str() {
        "x86_64" | "amd64" | "x64" => cur == "x64",
        "aarch64" | "arm64" => cur == "arm64",
        "x86" | "i386" | "i686" => cur == "x86",
        other => other == cur,
    }
}

fn library_name_matches_arch(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let cur = current_mojang_arch();
    if lower.contains("natives-") {
        let is_arm = lower.contains("arm64") || lower.contains("aarch64");
        let is_x86 = lower.ends_with("-x86") || lower.contains("-x86:");
        if cur == "x64" && (is_arm || is_x86) {
            return false;
        }
        if cur == "arm64" && !is_arm {
            return false;
        }
    }
    true
}

fn rules_allow_current_os(rules: &Option<Vec<LibraryRule>>) -> bool {
    let Some(rules) = rules else {
        return true;
    };
    let os_name = current_mojang_os();
    let mut allowed = false;
    for rule in rules {
        let matches = match &rule.os {
            None => true,
            Some(o) => {
                let name_ok = o.name.as_deref().map(|n| n == os_name).unwrap_or(true);
                let arch_ok = o.arch.as_deref().map(arch_matches).unwrap_or(true);
                name_ok && arch_ok
            }
        };
        if matches {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

pub fn maven_coord_to_path(coord: &str) -> Option<String> {
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    if parts.len() >= 4 {
        let classifier = parts[3];
        Some(format!(
            "{group}/{artifact}/{version}/{artifact}-{version}-{classifier}.jar"
        ))
    } else {
        Some(format!("{group}/{artifact}/{version}/{artifact}-{version}.jar"))
    }
}

pub fn verify_sha1(path: &Path, expected: Option<&str>) -> bool {
    if !path.exists() {
        return false;
    }
    let Some(expected_hex) = expected else {
        return true;
    };
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let mut hasher = Sha1::new();
    hasher.update(&bytes);
    let digest = hex::encode(hasher.finalize());
    digest.eq_ignore_ascii_case(expected_hex)
}

async fn download_verified(
    client: &Client,
    url: &str,
    dest: &Path,
    sha1: Option<&str>,
) -> Result<(), String> {
    if verify_sha1(dest, sha1) {
        return Ok(());
    }
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} downloading {url}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading {url}: {e}"))?;
    write_atomic(dest, &bytes)
}

pub async fn launch_profile(
    app: AppHandle,
    client: Client,
    paths: LauncherPaths,
    settings: AppSettings,
    profile_id: String,
) -> Result<(), String> {
    let profile: Profile = load_profile(&paths, &profile_id)?;
    let instance_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&instance_dir)?;

    emit_log(
        &app,
        "system",
        format!(
            "Preparing launch for '{}' (MC {} / {:?})...",
            profile.name, profile.minecraft_version, profile.loader
        ),
    );

    // 1. Validate Microsoft / Minecraft account
    emit_progress(&app, "auth", "Verifying Minecraft account...", 5);
    let account = ensure_valid_account(&client, &settings.ms_client_id, &paths).await?;

    // 2. Ensure Temurin Java runtime for this profile
    let java_bin = ensure_java_runtime(&app, &client, &paths, profile.java_major).await?;

    // 3. Fetch Mojang version metadata
    emit_progress(
        &app,
        "manifest",
        format!("Fetching Mojang manifest for {}...", profile.minecraft_version),
        20,
    );
    let manifest: VersionManifest = client
        .get(MOJANG_MANIFEST_URL)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Mojang manifest: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid Mojang manifest JSON: {e}"))?;

    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == profile.minecraft_version)
        .ok_or_else(|| {
            format!(
                "Minecraft version '{}' was not found in Mojang's version manifest.",
                profile.minecraft_version
            )
        })?;

    let version_dir = paths.versions.join(&profile.minecraft_version);
    fs::create_dir_all(&version_dir).map_err(|e| format!("Failed to create version dir: {e}"))?;
    let meta_cache = version_dir.join(format!("{}.json", profile.minecraft_version));

    let version_meta: VersionMeta = if meta_cache.exists() {
        let raw = fs::read_to_string(&meta_cache)
            .map_err(|e| format!("Failed reading cached version JSON: {e}"))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Corrupt cached version JSON: {e}"))?
    } else {
        let raw = client
            .get(&entry.url)
            .send()
            .await
            .map_err(|e| format!("Failed fetching version JSON: {e}"))?
            .text()
            .await
            .map_err(|e| format!("Failed reading version JSON: {e}"))?;
        write_atomic(&meta_cache, raw.as_bytes())?;
        serde_json::from_str(&raw).map_err(|e| format!("Invalid version JSON: {e}"))?
    };

    // 4. Download client JAR
    emit_progress(
        &app,
        "client",
        format!("Verifying Minecraft {} client jar...", version_meta.id),
        30,
    );
    let client_jar = version_dir.join(format!("{}.jar", version_meta.id));
    download_verified(
        &client,
        &version_meta.downloads.client.url,
        &client_jar,
        version_meta.downloads.client.sha1.as_deref(),
    )
    .await?;

    // 5. Download Mojang libraries
    emit_progress(&app, "libraries", "Verifying Minecraft libraries...", 40);
    let mut classpath_entries: Vec<PathBuf> = Vec::new();
    let mut lib_tasks: Vec<(String, PathBuf, Option<String>)> = Vec::new();

    for lib in &version_meta.libraries {
        if !rules_allow_current_os(&lib.rules) || !library_name_matches_arch(&lib.name) {
            continue;
        }
        if let Some(artifact) = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
            let rel = artifact
                .path
                .clone()
                .or_else(|| maven_coord_to_path(&lib.name));
            if let Some(rel_path) = rel {
                let dest = paths.libraries.join(&rel_path);
                classpath_entries.push(dest.clone());
                lib_tasks.push((artifact.url.clone(), dest, artifact.sha1.clone()));
            }
        } else if let (Some(base_url), Some(rel_path)) =
            (lib.url.as_deref(), maven_coord_to_path(&lib.name))
        {
            let dest = paths.libraries.join(&rel_path);
            let url = format!("{}/{}", base_url.trim_end_matches('/'), rel_path);
            classpath_entries.push(dest.clone());
            lib_tasks.push((url, dest, None));
        }
    }

    // 6. Resolve mod loader (Fabric / Vanilla / NeoForge & Forge)
    let mut main_class = version_meta.main_class.clone();
    match profile.loader {
        ModLoader::Fabric => {
            emit_progress(
                &app,
                "loader",
                format!("Resolving Fabric Loader for {}...", profile.minecraft_version),
                48,
            );
            let loader_ver = match &profile.loader_version {
                Some(v) if !v.is_empty() => v.clone(),
                _ => {
                    let list_url = format!(
                        "{FABRIC_META_URL}/versions/loader/{}",
                        profile.minecraft_version
                    );
                    let list: Vec<FabricLoaderListItem> = client
                        .get(&list_url)
                        .send()
                        .await
                        .map_err(|e| format!("Failed to reach Fabric Meta API: {e}"))?
                        .json()
                        .await
                        .map_err(|e| format!("Invalid Fabric loader list: {e}"))?;
                    list.iter()
                        .find(|i| i.loader.stable)
                        .or_else(|| list.first())
                        .map(|i| i.loader.version.clone())
                        .ok_or_else(|| {
                            format!(
                                "No Fabric loader build found for Minecraft {}.",
                                profile.minecraft_version
                            )
                        })?
                }
            };

            let profile_url = format!(
                "{FABRIC_META_URL}/versions/loader/{}/{}/profile/json",
                profile.minecraft_version, loader_ver
            );
            let fabric_meta: FabricProfileJson = client
                .get(&profile_url)
                .send()
                .await
                .map_err(|e| format!("Failed to fetch Fabric profile JSON: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Invalid Fabric profile JSON: {e}"))?;

            main_class = fabric_meta.main_class;
            for flib in fabric_meta.libraries {
                if let Some(rel_path) = maven_coord_to_path(&flib.name) {
                    let base = flib
                        .url
                        .unwrap_or_else(|| "https://maven.fabricmc.net/".to_string());
                    let url = format!("{}/{}", base.trim_end_matches('/'), rel_path);
                    let dest = paths.libraries.join(&rel_path);
                    classpath_entries.push(dest.clone());
                    lib_tasks.push((url, dest, None));
                }
            }
        }
        ModLoader::Vanilla => {}
        ModLoader::NeoForge | ModLoader::Forge => {
            emit_log(
                &app,
                "system",
                format!(
                    "Note: {:?} installer processor support is queued; launching with base libraries if pre-installed.",
                    profile.loader
                ),
            );
        }
    }

    // Parallel library downloads (concurrency 12)
    let lib_results: Vec<Result<(), String>> = stream::iter(lib_tasks)
        .map(|(url, dest, sha1)| {
            let c = client.clone();
            async move { download_verified(&c, &url, &dest, sha1.as_deref()).await }
        })
        .buffer_unordered(12)
        .collect()
        .await;

    for res in lib_results {
        res?;
    }

    classpath_entries.push(client_jar);

    // 7. Download Mojang assets in parallel (concurrency 16)
    emit_progress(&app, "assets", "Verifying game assets...", 62);
    let indexes_dir = paths.assets.join("indexes");
    let objects_dir = paths.assets.join("objects");
    fs::create_dir_all(&indexes_dir).map_err(|e| format!("Failed mkdir indexes: {e}"))?;
    fs::create_dir_all(&objects_dir).map_err(|e| format!("Failed mkdir objects: {e}"))?;

    let index_path = indexes_dir.join(format!("{}.json", version_meta.asset_index.id));
    download_verified(&client, &version_meta.asset_index.url, &index_path, None).await?;
    let index_raw = fs::read_to_string(&index_path)
        .map_err(|e| format!("Failed reading asset index: {e}"))?;
    let asset_index: AssetIndexFile = serde_json::from_str(&index_raw)
        .map_err(|e| format!("Invalid asset index JSON: {e}"))?;

    let missing_assets: Vec<(String, PathBuf, String)> = asset_index
        .objects
        .into_values()
        .filter_map(|obj| {
            let prefix = obj.hash.get(0..2)?;
            let dest = objects_dir.join(prefix).join(&obj.hash);
            if dest.exists() {
                return None;
            }
            let url = format!(
                "https://resources.download.minecraft.net/{prefix}/{}",
                obj.hash
            );
            Some((url, dest, obj.hash))
        })
        .collect();

    if !missing_assets.is_empty() {
        emit_progress(
            &app,
            "assets",
            format!("Downloading {} game assets...", missing_assets.len()),
            72,
        );
        let asset_results: Vec<Result<(), String>> = stream::iter(missing_assets)
            .map(|(url, dest, sha1)| {
                let c = client.clone();
                async move { download_verified(&c, &url, &dest, Some(&sha1)).await }
            })
            .buffer_unordered(16)
            .collect()
            .await;

        for res in asset_results {
            res?;
        }
    }

    // 8. Build JVM + Minecraft arguments (matching Mojang 26.3 + Java 25 requirements)
    emit_progress(&app, "launch", format!("Launching {}...", profile.name), 95);
    let natives_root = instance_dir.join("natives");
    let natives_java = natives_root.join("java");
    let natives_jna = natives_root.join("jna");
    let natives_lwjgl = natives_root.join("lwjgl");
    let natives_netty = natives_root.join("netty");
    for d in [&natives_java, &natives_jna, &natives_lwjgl, &natives_netty] {
        let _ = fs::create_dir_all(d);
    }

    let cp_sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = classpath_entries
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(cp_sep);

    let ram_mb = profile.ram_mb.unwrap_or(settings.ram_mb);
    let mut jvm_args: Vec<String> = vec![
        format!("-Xms{}M", (ram_mb / 2).max(1024)),
        format!("-Xmx{ram_mb}M"),
    ];
    if settings.use_zgc {
        jvm_args.push("-XX:+UseZGC".to_string());
    }
    if cfg!(windows) {
        jvm_args.push(
            "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump"
                .to_string(),
        );
    }
    if profile.java_major >= 25 {
        jvm_args.push("-XX:StackShadowPages=32".to_string());
        jvm_args.push("--enable-native-access=ALL-UNNAMED".to_string());
        jvm_args.push("--add-exports".to_string());
        jvm_args.push("java.base/jdk.internal.misc=ALL-UNNAMED".to_string());
    }
    jvm_args.push(format!("-Djava.library.path={}", natives_java.to_string_lossy()));
    jvm_args.push(format!("-Djna.tmpdir={}", natives_jna.to_string_lossy()));
    jvm_args.push(format!(
        "-Dorg.lwjgl.system.SharedLibraryExtractPath={}",
        natives_lwjgl.to_string_lossy()
    ));
    jvm_args.push(format!(
        "-Dio.netty.native.workdir={}",
        natives_netty.to_string_lossy()
    ));
    jvm_args.push("-Dminecraft.launcher.brand=VillageMC".to_string());
    jvm_args.push("-Dminecraft.launcher.version=0.1.3".to_string());
    jvm_args.push("-cp".to_string());
    jvm_args.push(classpath);
    jvm_args.push(main_class);

    let mut game_args: Vec<String> = vec![
        "--username".to_string(),
        account.username.clone(),
        "--version".to_string(),
        profile.minecraft_version.clone(),
        "--gameDir".to_string(),
        instance_dir.to_string_lossy().to_string(),
        "--assetsDir".to_string(),
        paths.assets.to_string_lossy().to_string(),
        "--assetIndex".to_string(),
        version_meta.asset_index.id.clone(),
        "--uuid".to_string(),
        account.uuid.clone(),
        "--accessToken".to_string(),
        account.mc_access_token.clone(),
        "--userType".to_string(),
        "msa".to_string(),
        "--versionType".to_string(),
        "VillageMC".to_string(),
        "--width".to_string(),
        settings.width.to_string(),
        "--height".to_string(),
        settings.height.to_string(),
    ];

    if settings.fullscreen {
        game_args.push("--fullscreen".to_string());
    }

    let join_addr = profile
        .quick_play_server
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            if profile.is_base && !settings.auto_join_server.trim().is_empty() {
                Some(settings.auto_join_server.clone())
            } else {
                None
            }
        });

    if let Some(server_addr) = join_addr {
        game_args.push("--quickPlayMultiplayer".to_string());
        game_args.push(server_addr.clone());
        emit_log(
            &app,
            "system",
            format!("Auto-join enabled: connecting straight to {server_addr}"),
        );
    }

    let mut child = Command::new(&java_bin)
        .args(&jvm_args)
        .args(&game_args)
        .current_dir(&instance_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start Minecraft process: {e}"))?;

    emit_progress(&app, "running", "Minecraft is running! Have fun on VillageMC 🌸", 100);
    emit_log(&app, "system", "Minecraft process started.");

    if let Some(stdout) = child.stdout.take() {
        let app_clone = app.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                emit_log(&app_clone, "stdout", line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let app_clone = app.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                emit_log(&app_clone, "stderr", line);
            }
        });
    }

    let app_exit = app.clone();
    tokio::spawn(async move {
        match child.wait().await {
            Ok(status) => emit_log(
                &app_exit,
                "system",
                format!("Minecraft exited with status: {status}"),
            ),
            Err(e) => emit_log(&app_exit, "stderr", format!("Process wait error: {e}")),
        }
        let _ = app_exit.emit("game-exited", ());
    });

    Ok(())
}

fn resolve_official_minecraft_dir() -> Result<PathBuf, String> {
    if cfg!(windows) {
        let appdata = std::env::var("APPDATA")
            .map_err(|_| "Could not locate %APPDATA% directory on Windows.".to_string())?;
        Ok(PathBuf::from(appdata).join(".minecraft"))
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME")
            .map_err(|_| "Could not locate HOME directory.".to_string())?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("minecraft"))
    } else {
        let home = std::env::var("HOME")
            .map_err(|_| "Could not locate HOME directory.".to_string())?;
        Ok(PathBuf::from(home).join(".minecraft"))
    }
}

pub async fn sync_and_open_official_launcher(
    app: AppHandle,
    client: Client,
    paths: LauncherPaths,
    settings: AppSettings,
    profile_id: String,
) -> Result<String, String> {
    let profile: Profile = load_profile(&paths, &profile_id)?;
    let instance_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&instance_dir)?;

    let mc_dir = resolve_official_minecraft_dir()?;
    fs::create_dir_all(&mc_dir)
        .map_err(|e| format!("Failed to access official .minecraft folder: {e}"))?;

    emit_progress(
        &app,
        "handoff",
        format!("Preparing '{}' for Official Minecraft Launcher...", profile.name),
        25,
    );

    let version_id = match profile.loader {
        ModLoader::Fabric => {
            let loader_ver = match &profile.loader_version {
                Some(v) if !v.is_empty() => v.clone(),
                _ => {
                    let list_url = format!(
                        "{FABRIC_META_URL}/versions/loader/{}",
                        profile.minecraft_version
                    );
                    let list: Vec<FabricLoaderListItem> = client
                        .get(&list_url)
                        .send()
                        .await
                        .map_err(|e| format!("Failed to reach Fabric Meta API: {e}"))?
                        .json()
                        .await
                        .map_err(|e| format!("Invalid Fabric loader list: {e}"))?;
                    list.iter()
                        .find(|i| i.loader.stable)
                        .or_else(|| list.first())
                        .map(|i| i.loader.version.clone())
                        .ok_or_else(|| {
                            format!(
                                "No Fabric loader found for Minecraft {}.",
                                profile.minecraft_version
                            )
                        })?
                }
            };

            emit_progress(
                &app,
                "handoff",
                format!(
                    "Installing Fabric {loader_ver} ({}) into .minecraft...",
                    profile.minecraft_version
                ),
                55,
            );

            let profile_url = format!(
                "{FABRIC_META_URL}/versions/loader/{}/{}/profile/json",
                profile.minecraft_version, loader_ver
            );
            let raw_json = client
                .get(&profile_url)
                .send()
                .await
                .map_err(|e| format!("Failed to fetch Fabric profile JSON: {e}"))?
                .text()
                .await
                .map_err(|e| format!("Failed to read Fabric profile JSON: {e}"))?;

            let parsed: serde_json::Value = serde_json::from_str(&raw_json)
                .map_err(|e| format!("Invalid Fabric profile JSON: {e}"))?;
            let id = parsed["id"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("fabric-loader-{loader_ver}-{}", profile.minecraft_version));

            let ver_dir = mc_dir.join("versions").join(&id);
            fs::create_dir_all(&ver_dir)
                .map_err(|e| format!("Failed to create version folder in .minecraft: {e}"))?;
            write_atomic(&ver_dir.join(format!("{id}.json")), raw_json.as_bytes())?;
            id
        }
        _ => profile.minecraft_version.clone(),
    };

    emit_progress(
        &app,
        "handoff",
        "Registering installation in Official Minecraft Launcher...",
        80,
    );

    let profiles_file = mc_dir.join("launcher_profiles.json");
    let mut root: serde_json::Value = if profiles_file.exists() {
        let raw = fs::read_to_string(&profiles_file).unwrap_or_default();
        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({ "profiles": {}, "version": 3 }))
    } else {
        serde_json::json!({ "profiles": {}, "version": 3 })
    };

    if !root["profiles"].is_object() {
        root["profiles"] = serde_json::json!({});
    }

    let ram_mb = profile.ram_mb.unwrap_or(settings.ram_mb);
    let java_args = if settings.use_zgc {
        format!("-Xmx{ram_mb}M -XX:+UseZGC")
    } else {
        format!("-Xmx{ram_mb}M")
    };

    let now_iso = chrono::Utc::now().to_rfc3339();
    let entry_key = format!("villagemc-{}", profile.id);
    root["profiles"][&entry_key] = serde_json::json!({
        "name": profile.name,
        "type": "custom",
        "created": now_iso,
        "lastUsed": now_iso,
        "icon": "Furnace",
        "lastVersionId": version_id,
        "gameDir": instance_dir.to_string_lossy().to_string(),
        "javaArgs": java_args,
        "resolution": {
            "width": settings.width,
            "height": settings.height
        }
    });

    let serialized = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to serialize launcher_profiles.json: {e}"))?;
    write_atomic(&profiles_file, serialized.as_bytes())?;

    emit_progress(
        &app,
        "handoff",
        "Opening Official Minecraft Launcher...",
        95,
    );

    let launched = spawn_official_minecraft_launcher();
    emit_progress(
        &app,
        "handoff",
        format!(
            "Synced '{}' to Official Minecraft Launcher!",
            profile.name
        ),
        100,
    );

    if launched {
        Ok(format!(
            "Synced '{}' (with all mods & shaders) into Official Minecraft Launcher and opened it! Select '{}' and hit Play.",
            profile.name, profile.name
        ))
    } else {
        Ok(format!(
            "Synced '{}' into .minecraft/launcher_profiles.json! Open the Official Minecraft Launcher, select '{}', and hit Play.",
            profile.name, profile.name
        ))
    }
}

fn spawn_official_minecraft_launcher() -> bool {
    #[cfg(windows)]
    {
        // Try modern Windows 10/11 Microsoft Store Minecraft Launcher first
        if std::process::Command::new("cmd")
            .args([
                "/C",
                "start",
                "",
                "shell:AppsFolder\\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft",
            ])
            .spawn()
            .is_ok()
        {
            return true;
        }
        // Fallback to legacy Win32 installer location
        for candidate in [
            r"C:\Program Files (x86)\Minecraft Launcher\MinecraftLauncher.exe",
            r"C:\Program Files\Minecraft Launcher\MinecraftLauncher.exe",
        ] {
            if Path::new(candidate).exists() && std::process::Command::new(candidate).spawn().is_ok()
            {
                return true;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        if std::process::Command::new("minecraft-launcher").spawn().is_ok() {
            return true;
        }
        if std::process::Command::new("flatpak")
            .args(["run", "com.mojang.Minecraft"])
            .spawn()
            .is_ok()
        {
            return true;
        }
        false
    }
}

fn resolve_prism_data_dir() -> Result<PathBuf, String> {
    if cfg!(windows) {
        let appdata = std::env::var("APPDATA")
            .map_err(|_| "Could not locate %APPDATA% on Windows.".to_string())?;
        Ok(PathBuf::from(appdata).join("PrismLauncher"))
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME")
            .map_err(|_| "Could not locate HOME directory.".to_string())?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("PrismLauncher"))
    } else {
        let home = std::env::var("HOME")
            .map_err(|_| "Could not locate HOME directory.".to_string())?;
        let flatpak = PathBuf::from(&home)
            .join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher");
        if flatpak.exists() {
            return Ok(flatpak);
        }
        Ok(PathBuf::from(home).join(".local/share/PrismLauncher"))
    }
}

pub async fn sync_and_open_prism_launcher(
    app: AppHandle,
    client: Client,
    paths: LauncherPaths,
    settings: AppSettings,
    profile_id: String,
) -> Result<String, String> {
    let profile: Profile = load_profile(&paths, &profile_id)?;
    let source_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&source_dir)?;

    let prism_dir = resolve_prism_data_dir()?;
    let instances_dir = prism_dir.join("instances");
    fs::create_dir_all(&instances_dir)
        .map_err(|e| format!("Failed to access PrismLauncher instances folder: {e}"))?;

    emit_progress(
        &app,
        "prism",
        format!("Preparing '{}' for Prism Launcher...", profile.name),
        20,
    );

    // Resolve Fabric loader version if needed
    let mut components: Vec<serde_json::Value> = vec![serde_json::json!({
        "cachedName": "Minecraft",
        "important": true,
        "uid": "net.minecraft",
        "version": profile.minecraft_version
    })];

    if profile.loader == ModLoader::Fabric {
        let loader_ver = match &profile.loader_version {
            Some(v) if !v.is_empty() => v.clone(),
            _ => {
                let list_url = format!(
                    "{FABRIC_META_URL}/versions/loader/{}",
                    profile.minecraft_version
                );
                let list: Vec<FabricLoaderListItem> = client
                    .get(&list_url)
                    .send()
                    .await
                    .map_err(|e| format!("Failed to reach Fabric Meta API: {e}"))?
                    .json()
                    .await
                    .map_err(|e| format!("Invalid Fabric loader list: {e}"))?;
                list.iter()
                    .find(|i| i.loader.stable)
                    .or_else(|| list.first())
                    .map(|i| i.loader.version.clone())
                    .ok_or_else(|| {
                        format!(
                            "No Fabric loader found for Minecraft {}.",
                            profile.minecraft_version
                        )
                    })?
            }
        };

        components.push(serde_json::json!({
            "cachedName": "Fabric Loader",
            "uid": "net.fabricmc.fabric-loader",
            "version": loader_ver
        }));
    }

    let safe_folder: String = profile
        .id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let prism_inst_dir = instances_dir.join(&safe_folder);
    let prism_mc_dir = prism_inst_dir.join(".minecraft");
    ensure_instance_subdirs(&prism_mc_dir)?;

    emit_progress(
        &app,
        "prism",
        "Syncing mods, shaders & resource packs into Prism instance...",
        55,
    );

    for folder in ["mods", "shaderpacks", "resourcepacks"] {
        let src = source_dir.join(folder);
        let dst = prism_mc_dir.join(folder);
        if profile.is_base && folder == "mods" && dst.exists() {
            let _ = fs::remove_dir_all(&dst);
        }
        let _ = crate::profiles::copy_dir_recursive(&src, &dst);
    }

    let ram_mb = profile.ram_mb.unwrap_or(settings.ram_mb);
    let join_addr = profile
        .quick_play_server
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            if profile.is_base && !settings.auto_join_server.trim().is_empty() {
                Some(settings.auto_join_server.clone())
            } else {
                None
            }
        });

    let mut cfg = format!(
        "[General]\n\
         ConfigVersion=1.2\n\
         InstanceType=OneSix\n\
         name={}\n\
         OverrideMemory=true\n\
         MinMemAlloc={}\n\
         MaxMemAlloc={}\n\
         OverrideJavaArgs={}\n\
         JvmArgs={}\n",
        profile.name,
        (ram_mb / 2).max(1024),
        ram_mb,
        if settings.use_zgc { "true" } else { "false" },
        if settings.use_zgc { "-XX:+UseZGC" } else { "" }
    );

    if let Some(addr) = &join_addr {
        cfg.push_str(&format!(
            "JoinServerOnLaunch=true\nJoinServerOnLaunchAddress={addr}\n"
        ));
    }

    write_atomic(&prism_inst_dir.join("instance.cfg"), cfg.as_bytes())?;

    let mmc_pack = serde_json::json!({
        "components": components,
        "formatVersion": 1
    });
    let mmc_bytes = serde_json::to_vec_pretty(&mmc_pack)
        .map_err(|e| format!("Failed to serialize mmc-pack.json: {e}"))?;
    write_atomic(&prism_inst_dir.join("mmc-pack.json"), &mmc_bytes)?;

    emit_progress(
        &app,
        "prism",
        format!("Launching '{}' via Prism Launcher...", profile.name),
        90,
    );

    let launched = spawn_prism_launcher(&safe_folder);
    emit_progress(
        &app,
        "prism",
        format!("Synced '{}' to Prism Launcher!", profile.name),
        100,
    );

    if launched {
        Ok(format!(
            "Synced '{}' (mods, shaders & auto-join) and launched Prism Launcher!",
            profile.name
        ))
    } else {
        Ok(format!(
            "Synced '{}' into Prism Launcher's instances folder! Open Prism Launcher and launch '{}'.",
            profile.name, profile.name
        ))
    }
}

fn spawn_prism_launcher(instance_id: &str) -> bool {
    #[cfg(windows)]
    {
        let mut candidates: Vec<PathBuf> = vec![
            PathBuf::from(r"C:\Program Files\PrismLauncher\prismlauncher.exe"),
            PathBuf::from(r"C:\Program Files (x86)\PrismLauncher\prismlauncher.exe"),
        ];
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.insert(
                0,
                PathBuf::from(local)
                    .join("Programs")
                    .join("PrismLauncher")
                    .join("prismlauncher.exe"),
            );
        }
        for exe in candidates {
            if exe.exists()
                && std::process::Command::new(&exe)
                    .args(["--launch", instance_id])
                    .spawn()
                    .is_ok()
            {
                return true;
            }
        }
        std::process::Command::new("prismlauncher")
            .args(["--launch", instance_id])
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        if std::process::Command::new("prismlauncher")
            .args(["--launch", instance_id])
            .spawn()
            .is_ok()
        {
            return true;
        }
        std::process::Command::new("flatpak")
            .args([
                "run",
                "org.prismlauncher.PrismLauncher",
                "--launch",
                instance_id,
            ])
            .spawn()
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_maven_coords_to_paths() {
        assert_eq!(
            maven_coord_to_path("net.fabricmc:fabric-loader:0.16.10"),
            Some("net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar".to_string())
        );
        assert_eq!(
            maven_coord_to_path("org.lwjgl:lwjgl:3.3.3:natives-linux"),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar".to_string())
        );
    }
}
