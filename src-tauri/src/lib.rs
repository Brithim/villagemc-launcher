pub mod auth;
pub mod config;
pub mod java;
pub mod minecraft;
pub mod mods;
pub mod profiles;
pub mod server;

use auth::{AccountPublicView, DeviceCodePrompt};
use config::{AppSettings, LauncherPaths, BLUEMAP_HUB_URL, BLUEMAP_SMP_URL, WEB_PANEL_URL};
use java::JavaRuntimeStatus;
use mods::{ModUpdateCandidate, ModpackImportReport, ModrinthHit, SyncReport};
use profiles::{CreateProfileRequest, InstalledContent, Profile};
use reqwest::Client;
use serde::Serialize;
use server::{CuratedManifest, NetworkOverview, ServerModpacksResponse, ServerStatus};
use std::path::PathBuf;
use tauri::{AppHandle, State};

pub struct AppState {
    pub paths: LauncherPaths,
    pub http: Client,
}

#[derive(Debug, Serialize)]
pub struct NetworkLinks {
    pub web_panel: String,
    pub bluemap_smp: String,
    pub bluemap_hub: String,
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.paths.load_settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.paths.save_settings(&settings)
}

#[tauri::command]
fn get_network_links() -> NetworkLinks {
    NetworkLinks {
        web_panel: WEB_PANEL_URL.to_string(),
        bluemap_smp: BLUEMAP_SMP_URL.to_string(),
        bluemap_hub: BLUEMAP_HUB_URL.to_string(),
    }
}

#[tauri::command]
fn get_account(state: State<'_, AppState>) -> Option<AccountPublicView> {
    auth::load_account(&state.paths).map(|a| AccountPublicView::from(&a))
}

#[tauri::command]
async fn start_ms_login(state: State<'_, AppState>) -> Result<DeviceCodePrompt, String> {
    let settings = state.paths.load_settings();
    auth::start_device_code_flow(&state.http, &settings.ms_client_id).await
}

#[tauri::command]
async fn poll_ms_login(
    state: State<'_, AppState>,
    device_code: String,
) -> Result<Option<AccountPublicView>, String> {
    let settings = state.paths.load_settings();
    let acc = auth::poll_device_code_once(
        &state.http,
        &settings.ms_client_id,
        &device_code,
        &state.paths,
    )
    .await?;
    Ok(acc.as_ref().map(AccountPublicView::from))
}

#[tauri::command]
fn sign_out(state: State<'_, AppState>) -> Result<(), String> {
    auth::clear_account(&state.paths)
}

#[tauri::command]
async fn get_server_status(state: State<'_, AppState>) -> Result<ServerStatus, String> {
    let settings = state.paths.load_settings();
    Ok(server::fetch_server_status(&state.http, &settings.auto_join_server).await)
}

#[tauri::command]
async fn get_curated_manifest(state: State<'_, AppState>) -> Result<CuratedManifest, String> {
    Ok(server::fetch_curated_manifest(&state.http).await)
}

#[tauri::command]
fn list_profiles(state: State<'_, AppState>) -> Result<Vec<Profile>, String> {
    profiles::list_profiles(&state.paths)
}

#[tauri::command]
fn create_profile(
    state: State<'_, AppState>,
    req: CreateProfileRequest,
) -> Result<Profile, String> {
    profiles::create_custom_profile(&state.paths, req)
}

#[tauri::command]
fn delete_profile(state: State<'_, AppState>, profile_id: String) -> Result<(), String> {
    profiles::delete_profile(&state.paths, &profile_id)
}

#[tauri::command]
fn get_instance_path(state: State<'_, AppState>, profile_id: String) -> String {
    state
        .paths
        .instance_dir(&profile_id)
        .to_string_lossy()
        .to_string()
}

#[tauri::command]
fn open_instance_folder(state: State<'_, AppState>, profile_id: String) -> Result<(), String> {
    let dir = state.paths.instance_dir(&profile_id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create instance folder: {e}"))?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Failed to open Finder: {e}"))?;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Failed to open file manager: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn list_installed_content(
    state: State<'_, AppState>,
    profile_id: String,
    category: String,
) -> Result<Vec<InstalledContent>, String> {
    profiles::list_installed_content(&state.paths, &profile_id, &category)
}

#[tauri::command]
fn toggle_content(
    state: State<'_, AppState>,
    profile_id: String,
    category: String,
    file_name: String,
) -> Result<String, String> {
    profiles::toggle_content(&state.paths, &profile_id, &category, &file_name)
}

#[tauri::command]
fn delete_content(
    state: State<'_, AppState>,
    profile_id: String,
    category: String,
    file_name: String,
) -> Result<(), String> {
    profiles::delete_content(&state.paths, &profile_id, &category, &file_name)
}

#[tauri::command]
fn import_local_files(
    state: State<'_, AppState>,
    profile_id: String,
    category: String,
    source_paths: Vec<String>,
) -> Result<usize, String> {
    profiles::import_local_files(&state.paths, &profile_id, &category, source_paths)
}

#[tauri::command]
fn get_java_status(state: State<'_, AppState>, major: u32) -> JavaRuntimeStatus {
    java::get_runtime_status(&state.paths, major)
}

#[tauri::command]
async fn search_modrinth(
    state: State<'_, AppState>,
    query: String,
    project_type: String,
    mc_version: Option<String>,
    loader: Option<String>,
    source_filter: Option<String>,
) -> Result<Vec<ModrinthHit>, String> {
    let settings = state.paths.load_settings();
    let filter = source_filter.as_deref().unwrap_or("all");
    mods::search_catalog(
        &state.http,
        &settings.curseforge_api_key,
        &query,
        &project_type,
        filter,
        mc_version.as_deref(),
        loader.as_deref(),
    )
    .await
}

#[tauri::command]
async fn install_modrinth_project(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    project_id: String,
    project_type: String,
    source: Option<String>,
) -> Result<Vec<String>, String> {
    if source.as_deref() == Some("curseforge") {
        let settings = state.paths.load_settings();
        return mods::install_curseforge_project(
            &app,
            &state.http,
            &state.paths,
            &settings.curseforge_api_key,
            &profile_id,
            &project_id,
            &project_type,
        )
        .await;
    }
    mods::install_modrinth_project(
        &app,
        &state.http,
        &state.paths,
        &profile_id,
        &project_id,
        &project_type,
    )
    .await
}

#[tauri::command]
async fn sync_base_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    include_optional_shaders: bool,
) -> Result<SyncReport, String> {
    let settings = state.paths.load_settings();
    mods::sync_base_profile(
        &app,
        &state.http,
        &state.paths,
        &settings.curseforge_api_key,
        include_optional_shaders,
    )
    .await
}

#[tauri::command]
async fn install_modrinth_modpack(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    source: Option<String>,
) -> Result<ModpackImportReport, String> {
    if source.as_deref() == Some("curseforge") {
        let settings = state.paths.load_settings();
        return mods::install_curseforge_modpack_by_id(
            &app,
            &state.http,
            &state.paths,
            &settings.curseforge_api_key,
            &project_id,
        )
        .await;
    }
    mods::install_modrinth_modpack_by_id(&app, &state.http, &state.paths, &project_id).await
}

#[tauri::command]
async fn import_modpack_archive(
    app: AppHandle,
    state: State<'_, AppState>,
    archive_path: String,
) -> Result<ModpackImportReport, String> {
    let path = PathBuf::from(&archive_path);
    let lower = archive_path.to_ascii_lowercase();
    if lower.ends_with(".mrpack") {
        mods::import_mrpack_file(&app, &state.http, &state.paths, &path).await
    } else if lower.ends_with(".zip") {
        let settings = state.paths.load_settings();
        mods::import_curseforge_zip(
            &app,
            &state.http,
            &state.paths,
            &path,
            &settings.curseforge_api_key,
        )
        .await
    } else {
        Err("Unsupported modpack format. Please select a Modrinth .mrpack or CurseForge .zip file."
            .to_string())
    }
}

#[tauri::command]
async fn check_mod_updates(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<Vec<ModUpdateCandidate>, String> {
    mods::check_mod_updates(&state.http, &state.paths, &profile_id).await
}

#[tauri::command]
async fn apply_mod_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    updates: Vec<ModUpdateCandidate>,
) -> Result<usize, String> {
    mods::apply_mod_updates(&app, &state.http, &state.paths, &profile_id, updates).await
}

#[tauri::command]
async fn get_server_modpacks(state: State<'_, AppState>) -> Result<ServerModpacksResponse, String> {
    server::fetch_server_modpacks(&state.http).await
}

#[tauri::command]
async fn get_network_overview(state: State<'_, AppState>) -> Result<NetworkOverview, String> {
    server::fetch_network_overview(&state.http).await
}

#[tauri::command]
async fn install_server_modpack(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: String,
) -> Result<ModpackImportReport, String> {
    let settings = state.paths.load_settings();
    mods::install_server_modpack(
        &app,
        &state.http,
        &state.paths,
        &settings.curseforge_api_key,
        &pack_id,
    )
    .await
}

#[tauri::command]
async fn switch_server_world(
    state: State<'_, AppState>,
    map_id: String,
) -> Result<String, String> {
    let settings = state.paths.load_settings();
    let acc = auth::ensure_valid_account(&state.http, &settings.ms_client_id, &state.paths).await?;
    server::switch_server_world(&state.http, &acc.mc_access_token, &map_id).await
}

#[tauri::command]
async fn start_server_modpack(
    state: State<'_, AppState>,
    pack_id: String,
) -> Result<String, String> {
    let settings = state.paths.load_settings();
    let acc = auth::ensure_valid_account(&state.http, &settings.ms_client_id, &state.paths).await?;
    server::start_server_modpack(&state.http, &acc.mc_access_token, &pack_id).await
}

#[tauri::command]
async fn stop_server_modpack(state: State<'_, AppState>) -> Result<String, String> {
    let settings = state.paths.load_settings();
    let acc = auth::ensure_valid_account(&state.http, &settings.ms_client_id, &state.paths).await?;
    server::stop_server_modpack(&state.http, &acc.mc_access_token).await
}

#[tauri::command]
async fn save_curated_manifest(
    state: State<'_, AppState>,
    manifest: CuratedManifest,
) -> Result<CuratedManifest, String> {
    let settings = state.paths.load_settings();
    let acc = auth::ensure_valid_account(&state.http, &settings.ms_client_id, &state.paths).await?;
    server::save_curated_manifest(&state.http, &acc.mc_access_token, &manifest).await
}

#[tauri::command]
async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<(), String> {
    let settings = state.paths.load_settings();
    minecraft::launch_profile(
        app,
        state.http.clone(),
        state.paths.clone(),
        settings,
        profile_id,
    )
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = LauncherPaths::resolve().expect("Failed to initialize VillageMC launcher directories");
    let _ = profiles::ensure_base_profile(&paths);

    let http = Client::builder()
        .user_agent("VillageMC-Launcher/0.1.0")
        .build()
        .expect("Failed to create HTTP client");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState { paths, http })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            get_network_links,
            get_account,
            start_ms_login,
            poll_ms_login,
            sign_out,
            get_server_status,
            get_curated_manifest,
            list_profiles,
            create_profile,
            delete_profile,
            get_instance_path,
            open_instance_folder,
            list_installed_content,
            toggle_content,
            delete_content,
            import_local_files,
            get_java_status,
            search_modrinth,
            install_modrinth_project,
            sync_base_profile,
            install_modrinth_modpack,
            import_modpack_archive,
            check_mod_updates,
            apply_mod_updates,
            get_server_modpacks,
            get_network_overview,
            install_server_modpack,
            switch_server_world,
            start_server_modpack,
            stop_server_modpack,
            save_curated_manifest,
            launch_game,
        ])
        .run(tauri::generate_context!())
        .expect("error while running VillageMC Launcher");
}
