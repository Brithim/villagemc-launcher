use crate::config::LauncherPaths;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tar::Archive;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaRuntimeStatus {
    pub major: u32,
    pub installed: bool,
    pub java_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProgressEvent {
    pub stage: String,
    pub message: String,
    pub percent: u8,
}

pub fn emit_progress(app: &AppHandle, stage: &str, message: impl Into<String>, percent: u8) {
    let _ = app.emit(
        "launch-progress",
        ProgressEvent {
            stage: stage.to_string(),
            message: message.into(),
            percent,
        },
    );
}

pub fn find_java_executable(runtime_dir: &Path) -> Option<PathBuf> {
    if !runtime_dir.exists() {
        return None;
    }
    let bin_name = if cfg!(windows) { "javaw.exe" } else { "java" };
    let direct = runtime_dir.join("bin").join(bin_name);
    if direct.exists() {
        return Some(direct);
    }
    if let Ok(entries) = fs::read_dir(runtime_dir) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("bin").join(bin_name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn get_runtime_status(paths: &LauncherPaths, major: u32) -> JavaRuntimeStatus {
    let dir = paths.runtimes.join(format!("temurin-{major}"));
    let found = find_java_executable(&dir);
    JavaRuntimeStatus {
        major,
        installed: found.is_some(),
        java_path: found.map(|p| p.to_string_lossy().to_string()),
    }
}

pub async fn ensure_java_runtime(
    app: &AppHandle,
    client: &Client,
    paths: &LauncherPaths,
    major: u32,
) -> Result<PathBuf, String> {
    let runtime_dir = paths.runtimes.join(format!("temurin-{major}"));
    if let Some(existing) = find_java_executable(&runtime_dir) {
        return Ok(existing);
    }

    emit_progress(
        app,
        "java",
        format!("Downloading Adoptium Temurin Java {major}..."),
        10,
    );

    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x64"
    };

    let url = format!(
        "https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/jre/hotspot/normal/eclipse"
    );

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to request Temurin Java {major}: {e}"))?;

    if !resp.status().is_success() {
        // Fallback to JDK if JRE is unavailable for that version
        let jdk_url = format!(
            "https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/jdk/hotspot/normal/eclipse"
        );
        let jdk_resp = client
            .get(&jdk_url)
            .send()
            .await
            .map_err(|e| format!("Failed to request Temurin JDK {major}: {e}"))?;
        if !jdk_resp.status().is_success() {
            return Err(format!(
                "Adoptium Temurin Java {major} is not available for {os}/{arch} (HTTP {}).",
                jdk_resp.status()
            ));
        }
        return download_and_extract_runtime(app, jdk_resp, &runtime_dir, major).await;
    }

    download_and_extract_runtime(app, resp, &runtime_dir, major).await
}

async fn download_and_extract_runtime(
    app: &AppHandle,
    resp: reqwest::Response,
    runtime_dir: &Path,
    major: u32,
) -> Result<PathBuf, String> {
    fs::create_dir_all(runtime_dir)
        .map_err(|e| format!("Failed to create runtime dir: {e}"))?;

    let is_zip = cfg!(windows);
    let archive_path = runtime_dir.join(if is_zip { "runtime.zip" } else { "runtime.tar.gz" });
    let total = resp.content_length().unwrap_or(0);
    let mut downloaded: u64 = 0;

    let mut file = File::create(&archive_path)
        .map_err(|e| format!("Failed to create temp Java archive: {e}"))?;
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let data = chunk.map_err(|e| format!("Java download interrupted: {e}"))?;
        file.write_all(&data)
            .map_err(|e| format!("Failed writing Java archive: {e}"))?;
        downloaded += data.len() as u64;
        if total > 0 {
            let pct = (10 + (downloaded * 65 / total)) as u8;
            emit_progress(
                app,
                "java",
                format!(
                    "Downloading Temurin Java {major} ({:.1} / {:.1} MB)...",
                    downloaded as f64 / 1_048_576.0,
                    total as f64 / 1_048_576.0
                ),
                pct.min(75),
            );
        }
    }
    drop(file);

    emit_progress(
        app,
        "java",
        format!("Extracting Temurin Java {major}..."),
        82,
    );

    if is_zip {
        extract_zip(&archive_path, runtime_dir)?;
    } else {
        extract_tar_gz(&archive_path, runtime_dir)?;
    }
    let _ = fs::remove_file(&archive_path);

    let java_bin = find_java_executable(runtime_dir)
        .ok_or_else(|| format!("Extracted Temurin Java {major}, but java executable was not found."))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&java_bin, fs::Permissions::from_mode(0o755));
    }

    emit_progress(app, "java", format!("Temurin Java {major} ready!"), 100);
    Ok(java_bin)
}

fn extract_tar_gz(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let tar_gz = File::open(archive_path)
        .map_err(|e| format!("Failed to open Java tar.gz: {e}"))?;
    let dec = GzDecoder::new(tar_gz);
    let mut archive = Archive::new(dec);
    archive
        .unpack(dest_dir)
        .map_err(|e| format!("Failed to extract Java tar.gz: {e}"))
}

fn extract_zip(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(archive_path)
        .map_err(|e| format!("Failed to open Java zip: {e}"))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| format!("Invalid Java zip archive: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("Zip entry error: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Failed to mkdir: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed to mkdir: {e}"))?;
            }
            let mut out = File::create(&out_path).map_err(|e| format!("Failed to create file: {e}"))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("Failed extracting zip: {e}"))?;
        }
    }
    Ok(())
}
