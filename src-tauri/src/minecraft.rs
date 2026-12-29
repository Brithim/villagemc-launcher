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
    natives: Option<HashMap<String, String>>,
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LibraryDownloads {
    artifact: Option<DownloadArtifact>,
    classifiers: Option<HashMap<String, DownloadArtifact>>,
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
    let mut profile: Profile = load_profile(&paths, &profile_id)?;
    let instance_dir = paths.instance_dir(&profile.id);
    ensure_instance_subdirs(&instance_dir)?;

    // Auto-sync curated Base profile mods, shaders & resource packs before launching
    if profile.is_base {
        emit_progress(&app, "sync", "Checking VillageMC Base mods & packs...", 3);
        if let Err(e) = crate::mods::sync_base_profile(
            &app,
            &client,
            &paths,
            &settings.curseforge_api_key,
            true,
        )
        .await
        {
            emit_log(&app, "stderr", format!("Base mod auto-sync warning: {e}"));
        }
        profile = load_profile(&paths, &profile_id)?;
    }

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

    // 5. Download Mojang libraries (+ legacy classifier natives for MC <= 1.18.2)
    emit_progress(&app, "libraries", "Verifying Minecraft libraries...", 40);
    let mut classpath_entries: Vec<PathBuf> = Vec::new();
    let mut lib_tasks: Vec<(String, PathBuf, Option<String>)> = Vec::new();
    let mut native_jars_to_extract: Vec<PathBuf> = Vec::new();
    let cur_os = current_mojang_os();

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

        // Legacy classifier natives (used by MC 1.18.2 & older, e.g. natives-windows / natives-linux)
        if let Some(nat_map) = &lib.natives {
            if let Some(raw_key) = nat_map.get(cur_os) {
                let classifier_key = raw_key.replace("${arch}", "64");
                if let Some(nat_artifact) = lib
                    .downloads
                    .as_ref()
                    .and_then(|d| d.classifiers.as_ref())
                    .and_then(|c| c.get(&classifier_key))
                {
                    let rel = nat_artifact.path.clone().unwrap_or_else(|| {
                        format!(
                            "natives/{}/{}.jar",
                            profile.minecraft_version,
                            classifier_key
                        )
                    });
                    let dest = paths.libraries.join(&rel);
                    lib_tasks.push((
                        nat_artifact.url.clone(),
                        dest.clone(),
                        nat_artifact.sha1.clone(),
                    ));
                    native_jars_to_extract.push(dest);
                }
            }
        }
    }

    // 6. Resolve mod loader (Fabric / Vanilla / Native Forge & NeoForge)
    let mut main_class = version_meta.main_class.clone();
    let mut extra_loader_jvm_args: Vec<String> = Vec::new();
    let mut extra_loader_game_args: Vec<String> = Vec::new();
    let mut loader_version_name = profile.minecraft_version.clone();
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
            let installed = ensure_forge_or_neoforge_profile(
                &app,
                &client,
                &paths,
                &java_bin,
                &profile,
            )
            .await?;
            main_class = installed.main_class;
            loader_version_name = installed.version_id;
            for p in installed.classpath_jars {
                if !classpath_entries.contains(&p) {
                    classpath_entries.push(p);
                }
            }
            for task in installed.lib_downloads {
                lib_tasks.push(task);
            }
            extra_loader_jvm_args = installed.jvm_args;
            extra_loader_game_args = installed.game_args;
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

    // Forge (1.17+) & NeoForge load their own patched 'minecraft' module via BootstrapLauncher;
    // adding the vanilla client JAR to -cp creates a duplicate automatic module (e.g. _1._18._2).
    if !matches!(profile.loader, ModLoader::Forge | ModLoader::NeoForge) {
        classpath_entries.push(client_jar);
    }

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

    // Extract legacy classifier native DLL/SO/DYLIB files into natives/java/ (for MC <= 1.18.2)
    for jar_path in &native_jars_to_extract {
        if let Ok(file) = fs::File::open(jar_path) {
            if let Ok(mut archive) = zip::ZipArchive::new(file) {
                for i in 0..archive.len() {
                    if let Ok(mut entry) = archive.by_index(i) {
                        if entry.is_dir() {
                            continue;
                        }
                        let name = entry.name().to_string();
                        if name.starts_with("META-INF/") || name.contains("..") {
                            continue;
                        }
                        let lower = name.to_ascii_lowercase();
                        if lower.ends_with(".dll")
                            || lower.ends_with(".so")
                            || lower.ends_with(".dylib")
                        {
                            let file_only = Path::new(&name)
                                .file_name()
                                .map(|f| f.to_os_string())
                                .unwrap_or_default();
                            if !file_only.is_empty() {
                                let out_path = natives_java.join(file_only);
                                if let Ok(mut out) = fs::File::create(&out_path) {
                                    let _ = std::io::copy(&mut entry, &mut out);
                                }
                            }
                        }
                    }
                }
            }
        }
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
    jvm_args.push(format!(
        "-Dorg.lwjgl.librarypath={}",
        natives_java.to_string_lossy()
    ));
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
    jvm_args.push("-Dminecraft.launcher.version=0.3.6".to_string());
    jvm_args.extend(extra_loader_jvm_args);
    jvm_args.push("-cp".to_string());
    jvm_args.push(classpath);
    jvm_args.push(main_class);

    let mut game_args: Vec<String> = vec![
        "--username".to_string(),
        account.username.clone(),
        "--version".to_string(),
        loader_version_name,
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
    game_args.extend(extra_loader_game_args);

    if settings.fullscreen {
        game_args.push("--fullscreen".to_string());
    }

    let join_addr = if settings.auto_join_enabled {
        profile
            .quick_play_server
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                if profile.is_base && !settings.auto_join_server.trim().is_empty() {
                    Some(settings.auto_join_server.clone())
                } else {
                    None
                }
            })
    } else {
        None
    };

    if let Some(server_addr) = join_addr {
        if uses_quick_play(&profile.minecraft_version) {
            game_args.push("--quickPlayMultiplayer".to_string());
            game_args.push(server_addr.clone());
        } else {
            let (host, port) = split_server_host_port(&server_addr);
            game_args.push("--server".to_string());
            game_args.push(host);
            game_args.push("--port".to_string());
            game_args.push(port.to_string());
        }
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

pub fn uses_quick_play(mc_version: &str) -> bool {
    let parts: Vec<u32> = mc_version
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    match parts.as_slice() {
        [major, ..] if *major >= 26 => true,
        [1, minor, ..] if *minor >= 20 => true,
        _ => false,
    }
}

fn split_server_host_port(addr: &str) -> (String, u16) {
    if let Some((host, port_str)) = addr.rsplit_once(':') {
        if let Ok(port) = port_str.parse::<u16>() {
            return (host.to_string(), port);
        }
    }
    (addr.to_string(), 25565)
}

struct InstalledLoaderData {
    version_id: String,
    main_class: String,
    classpath_jars: Vec<PathBuf>,
    lib_downloads: Vec<(String, PathBuf, Option<String>)>,
    jvm_args: Vec<String>,
    game_args: Vec<String>,
}

async fn resolve_forge_version(client: &Client, mc_version: &str) -> Result<String, String> {
    let resp: serde_json::Value = client
        .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        .send()
        .await
        .map_err(|e| format!("Failed to reach Forge promotions API: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid Forge promotions JSON: {e}"))?;

    let promos = &resp["promos"];
    let rec_key = format!("{mc_version}-recommended");
    let lat_key = format!("{mc_version}-latest");
    promos[&rec_key]
        .as_str()
        .or_else(|| promos[&lat_key].as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("No Forge build found for Minecraft {mc_version}."))
}

async fn resolve_neoforge_version(client: &Client, mc_version: &str) -> Result<String, String> {
    let resp: serde_json::Value = client
        .get("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge")
        .send()
        .await
        .map_err(|e| format!("Failed to reach NeoForge Maven API: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid NeoForge versions JSON: {e}"))?;

    let prefix = mc_version.strip_prefix("1.").unwrap_or(mc_version);
    let versions = resp["versions"]
        .as_array()
        .ok_or_else(|| "Missing NeoForge versions list".to_string())?;

    versions
        .iter()
        .rev()
        .filter_map(|v| v.as_str())
        .find(|v| v.starts_with(prefix) && !v.contains("beta"))
        .or_else(|| {
            versions
                .iter()
                .rev()
                .filter_map(|v| v.as_str())
                .find(|v| v.starts_with(prefix))
        })
        .map(|s| s.to_string())
        .ok_or_else(|| format!("No NeoForge build found for Minecraft {mc_version}."))
}

async fn ensure_forge_or_neoforge_profile(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    java_bin: &Path,
    profile: &Profile,
) -> Result<InstalledLoaderData, String> {
    let is_neoforge = profile.loader == ModLoader::NeoForge;
    let loader_name = if is_neoforge { "NeoForge" } else { "Forge" };

    emit_progress(
        app,
        "loader",
        format!("Resolving {loader_name} for Minecraft {}...", profile.minecraft_version),
        46,
    );

    let loader_ver = match &profile.loader_version {
        Some(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => {
            if is_neoforge {
                resolve_neoforge_version(client, &profile.minecraft_version).await?
            } else {
                resolve_forge_version(client, &profile.minecraft_version).await?
            }
        }
    };

    let staging_dir = paths.root.join("loader-staging");
    let staging_versions = staging_dir.join("versions");
    let staging_libs = staging_dir.join("libraries");
    let installers_dir = staging_dir.join("installers");
    for d in [&staging_dir, &staging_versions, &staging_libs, &installers_dir] {
        fs::create_dir_all(d).map_err(|e| format!("Failed creating loader staging dir: {e}"))?;
    }

    let dummy_profiles = staging_dir.join("launcher_profiles.json");
    if !dummy_profiles.exists() {
        write_atomic(
            &dummy_profiles,
            br#"{"profiles":{},"selectedProfile":"","version":3}"#,
        )?;
    }

    let expected_id = if is_neoforge {
        format!("neoforge-{loader_ver}")
    } else {
        format!("{}-forge-{loader_ver}", profile.minecraft_version)
    };

    let version_json_path = find_installed_loader_json(&staging_versions, &expected_id, &loader_ver);

    let version_json_path = if let Some(existing) = version_json_path {
        existing
    } else {
        let installer_url = if is_neoforge {
            format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_ver}/neoforge-{loader_ver}-installer.jar"
            )
        } else {
            format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{}-{loader_ver}/forge-{}-{loader_ver}-installer.jar",
                profile.minecraft_version, profile.minecraft_version
            )
        };

        let installer_jar = installers_dir.join(format!("{expected_id}-installer.jar"));
        emit_progress(
            app,
            "loader",
            format!("Downloading {loader_name} {loader_ver} installer..."),
            50,
        );
        download_verified(client, &installer_url, &installer_jar, None).await?;

        emit_progress(
            app,
            "loader",
            format!("Running {loader_name} {loader_ver} installer (one-time setup)..."),
            54,
        );
        emit_log(
            app,
            "system",
            format!("Running {loader_name} {loader_ver} --installClient (one-time)..."),
        );

        let output = Command::new(java_bin)
            .args([
                "-jar",
                &installer_jar.to_string_lossy(),
                "--installClient",
                &staging_dir.to_string_lossy(),
            ])
            .current_dir(&staging_dir)
            .output()
            .await
            .map_err(|e| format!("Failed running {loader_name} installer: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "{loader_name} installer failed ({}): {} {}",
                output.status,
                stderr.chars().take(300).collect::<String>(),
                stdout.chars().take(300).collect::<String>()
            ));
        }

        find_installed_loader_json(&staging_versions, &expected_id, &loader_ver).ok_or_else(|| {
            format!(
                "{loader_name} installer completed, but version profile JSON for '{expected_id}' was not found."
            )
        })?
    };

    let raw = fs::read_to_string(&version_json_path)
        .map_err(|e| format!("Failed reading {loader_name} profile JSON: {e}"))?;
    let parsed: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid {loader_name} profile JSON: {e}"))?;

    let version_id = parsed["id"]
        .as_str()
        .unwrap_or(&expected_id)
        .to_string();
    let main_class = parsed["mainClass"]
        .as_str()
        .ok_or_else(|| format!("Missing mainClass in {loader_name} profile JSON"))?
        .to_string();

    let mut classpath_jars: Vec<PathBuf> = Vec::new();
    let mut lib_downloads: Vec<(String, PathBuf, Option<String>)> = Vec::new();

    if let Some(libs) = parsed["libraries"].as_array() {
        for lib in libs {
            let name = lib["name"].as_str().unwrap_or("");
            let artifact = &lib["downloads"]["artifact"];
            let rel_path = artifact["path"]
                .as_str()
                .map(|s| s.to_string())
                .or_else(|| maven_coord_to_path(name));
            let Some(rel) = rel_path else {
                continue;
            };
            let staged = staging_libs.join(&rel);
            if staged.exists() {
                classpath_jars.push(staged);
                continue;
            }
            if let Some(url) = artifact["url"].as_str().filter(|u| !u.trim().is_empty()) {
                let sha1 = artifact["sha1"].as_str().map(|s| s.to_string());
                classpath_jars.push(staged.clone());
                lib_downloads.push((url.to_string(), staged, sha1));
            }
        }
    }

    let cp_sep = if cfg!(windows) { ";" } else { ":" };
    let lib_dir_str = staging_libs.to_string_lossy().to_string();
    let replace_vars = |s: &str| -> String {
        s.replace("${library_directory}", &lib_dir_str)
            .replace("${classpath_separator}", cp_sep)
            .replace("${version_name}", &version_id)
    };

    let mut jvm_args: Vec<String> = Vec::new();
    if let Some(arr) = parsed["arguments"]["jvm"].as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                jvm_args.push(replace_vars(s));
            }
        }
    }

    let mut game_args: Vec<String> = Vec::new();
    if let Some(arr) = parsed["arguments"]["game"].as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                game_args.push(replace_vars(s));
            }
        }
    }

    Ok(InstalledLoaderData {
        version_id,
        main_class,
        classpath_jars,
        lib_downloads,
        jvm_args,
        game_args,
    })
}

fn find_installed_loader_json(
    versions_dir: &Path,
    expected_id: &str,
    loader_ver: &str,
) -> Option<PathBuf> {
    let direct = versions_dir
        .join(expected_id)
        .join(format!("{expected_id}.json"));
    if direct.exists() {
        return Some(direct);
    }
    if let Ok(entries) = fs::read_dir(versions_dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.contains(loader_ver) {
                let candidate = entry.path().join(format!("{fname}.json"));
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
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

    #[test]
    fn selects_quick_play_or_legacy_server_args() {
        assert!(uses_quick_play("26.3"));
        assert!(uses_quick_play("1.21.4"));
        assert!(uses_quick_play("1.20.1"));
        assert!(!uses_quick_play("1.19.4"));
        assert!(!uses_quick_play("1.18.2"));
    }
}
