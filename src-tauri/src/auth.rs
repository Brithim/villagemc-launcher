use crate::config::{write_atomic, LauncherPaths};
use chrono::{DateTime, Duration, Utc};
use keyring::Entry;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

const KEYRING_SERVICE: &str = "xyz.villagemc.launcher";
const KEYRING_USER: &str = "active_minecraft_account";
const MS_SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinecraftAccount {
    pub uuid: String,
    pub username: String,
    pub skin_url: Option<String>,
    pub mc_access_token: String,
    pub ms_refresh_token: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountPublicView {
    pub uuid: String,
    pub username: String,
    pub skin_url: Option<String>,
    pub expires_at: DateTime<Utc>,
}

impl From<&MinecraftAccount> for AccountPublicView {
    fn from(acc: &MinecraftAccount) -> Self {
        Self {
            uuid: acc.uuid.clone(),
            username: acc.username.clone(),
            skin_url: acc.skin_url.clone(),
            expires_at: acc.expires_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCodePrompt {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct MsTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MsTokenError {
    error: String,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XboxAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XboxDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XboxDisplayClaims {
    xui: Vec<XboxXui>,
}

#[derive(Debug, Deserialize)]
struct XboxXui {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct McAuthResponse {
    access_token: String,
    expires_in: i64,
}

#[derive(Debug, Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<McSkin>,
}

#[derive(Debug, Deserialize)]
struct McSkin {
    state: String,
    url: String,
}

fn fallback_account_path(paths: &LauncherPaths) -> PathBuf {
    paths.root.join(".account_cache.json")
}

pub fn save_account(paths: &LauncherPaths, account: &MinecraftAccount) -> Result<(), String> {
    let serialized = serde_json::to_string(account)
        .map_err(|e| format!("Failed to serialize account: {e}"))?;

    if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        if entry.set_password(&serialized).is_ok() {
            let _ = fs::remove_file(fallback_account_path(paths));
            return Ok(());
        }
    }

    // Fallback for headless Linux environments without an active Secret Service daemon
    let fallback = fallback_account_path(paths);
    write_atomic(&fallback, serialized.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&fallback, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn load_account(paths: &LauncherPaths) -> Option<MinecraftAccount> {
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        if let Ok(secret) = entry.get_password() {
            if let Ok(acc) = serde_json::from_str::<MinecraftAccount>(&secret) {
                return Some(acc);
            }
        }
    }

    let fallback = fallback_account_path(paths);
    let raw = fs::read_to_string(fallback).ok()?;
    serde_json::from_str::<MinecraftAccount>(&raw).ok()
}

pub fn clear_account(paths: &LauncherPaths) -> Result<(), String> {
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        let _ = entry.delete_credential();
    }
    let fallback = fallback_account_path(paths);
    if fallback.exists() {
        let _ = fs::remove_file(fallback);
    }
    Ok(())
}

pub async fn start_device_code_flow(
    client: &Client,
    client_id: &str,
) -> Result<DeviceCodePrompt, String> {
    if client_id.trim().is_empty() {
        return Err(
            "Microsoft Azure Client ID is not configured yet. Add your Azure App Client ID in Settings → Authentication."
                .to_string(),
        );
    }

    let resp = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[("client_id", client_id.trim()), ("scope", MS_SCOPE)])
        .send()
        .await
        .map_err(|e| format!("Failed to reach Microsoft login endpoint: {e}"))?;

    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Microsoft device code request failed: {body}"));
    }

    resp.json::<DeviceCodePrompt>()
        .await
        .map_err(|e| format!("Invalid Microsoft device code response: {e}"))
}

pub async fn poll_device_code_once(
    client: &Client,
    client_id: &str,
    device_code: &str,
    paths: &LauncherPaths,
) -> Result<Option<MinecraftAccount>, String> {
    let resp = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id.trim()),
            ("device_code", device_code),
        ])
        .send()
        .await
        .map_err(|e| format!("Token polling request failed: {e}"))?;

    if !resp.status().is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        if let Ok(ms_err) = serde_json::from_str::<MsTokenError>(&err_body) {
            match ms_err.error.as_str() {
                "authorization_pending" | "slow_down" => return Ok(None),
                "expired_token" => {
                    return Err("Login code expired. Please start sign-in again.".to_string())
                }
                "authorization_declined" => {
                    return Err("Microsoft sign-in was cancelled.".to_string())
                }
                _ => {
                    return Err(ms_err
                        .error_description
                        .unwrap_or_else(|| format!("Microsoft auth error: {}", ms_err.error)))
                }
            }
        }
        return Err(format!("Microsoft token exchange failed: {err_body}"));
    }

    let ms_tokens: MsTokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Microsoft token response: {e}"))?;

    let refresh_token = ms_tokens.refresh_token.unwrap_or_default();
    let account = exchange_ms_token_for_minecraft(client, &ms_tokens.access_token, &refresh_token).await?;
    save_account(paths, &account)?;
    Ok(Some(account))
}

pub async fn ensure_valid_account(
    client: &Client,
    client_id: &str,
    paths: &LauncherPaths,
) -> Result<MinecraftAccount, String> {
    let account = load_account(paths)
        .ok_or_else(|| "You are not signed in. Sign in with your Microsoft account first.".to_string())?;

    if account.expires_at > Utc::now() + Duration::minutes(5) {
        return Ok(account);
    }

    if account.ms_refresh_token.is_empty() || client_id.trim().is_empty() {
        return Err("Your Minecraft session expired. Please sign in again.".to_string());
    }

    let resp = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id.trim()),
            ("refresh_token", account.ms_refresh_token.as_str()),
            ("scope", MS_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| format!("Failed to refresh Microsoft token: {e}"))?;

    if !resp.status().is_success() {
        return Err("Session refresh failed. Please sign in again.".to_string());
    }

    let ms_tokens: MsTokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse refreshed token: {e}"))?;
    let next_refresh = ms_tokens
        .refresh_token
        .unwrap_or_else(|| account.ms_refresh_token.clone());

    let refreshed = exchange_ms_token_for_minecraft(client, &ms_tokens.access_token, &next_refresh).await?;
    save_account(paths, &refreshed)?;
    Ok(refreshed)
}

async fn exchange_ms_token_for_minecraft(
    client: &Client,
    ms_access_token: &str,
    ms_refresh_token: &str,
) -> Result<MinecraftAccount, String> {
    // 1. Xbox Live (XBL)
    let xbl_resp = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("Xbox Live authentication failed: {e}"))?;

    if !xbl_resp.status().is_success() {
        return Err(format!(
            "Xbox Live rejected login ({}): {}",
            xbl_resp.status(),
            xbl_resp.text().await.unwrap_or_default()
        ));
    }

    let xbl: XboxAuthResponse = xbl_resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Xbox Live response: {e}"))?;
    let user_hash = xbl
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .ok_or_else(|| "Missing Xbox Live user hash".to_string())?;

    // 2. XSTS
    let xsts_resp = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl.token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("XSTS authorization failed: {e}"))?;

    if !xsts_resp.status().is_success() {
        let body = xsts_resp.text().await.unwrap_or_default();
        return Err(format!("Xbox XSTS authorization failed: {body}"));
    }

    let xsts: XboxAuthResponse = xsts_resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse XSTS response: {e}"))?;

    // 3. Minecraft Services Login
    let mc_resp = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({
            "identityToken": format!("XBL3.0 x={user_hash};{}", xsts.token)
        }))
        .send()
        .await
        .map_err(|e| format!("Minecraft Services login failed: {e}"))?;

    if !mc_resp.status().is_success() {
        return Err(format!(
            "Minecraft Services rejected Xbox token: {}",
            mc_resp.text().await.unwrap_or_default()
        ));
    }

    let mc_auth: McAuthResponse = mc_resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Minecraft auth response: {e}"))?;

    // 4. Minecraft Profile
    let profile_resp = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc_auth.access_token)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Minecraft profile: {e}"))?;

    if !profile_resp.status().is_success() {
        return Err(
            "This Microsoft account does not appear to own Minecraft: Java Edition.".to_string(),
        );
    }

    let profile: McProfileResponse = profile_resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Minecraft profile: {e}"))?;

    let skin_url = profile
        .skins
        .iter()
        .find(|s| s.state.eq_ignore_ascii_case("ACTIVE"))
        .or_else(|| profile.skins.first())
        .map(|s| s.url.clone());

    Ok(MinecraftAccount {
        uuid: profile.id,
        username: profile.name,
        skin_url,
        mc_access_token: mc_auth.access_token,
        ms_refresh_token: ms_refresh_token.to_string(),
        expires_at: Utc::now() + Duration::seconds(mc_auth.expires_in),
    })
}
