use crate::config::{DEFAULT_MC_VERSION, DEFAULT_SERVER_ADDRESS, MANIFEST_ENDPOINT, STATUS_ENDPOINT};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlinePlayer {
    pub name: String,
    pub uuid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus {
    pub online: bool,
    pub source: String, // "web_panel" | "slp" | "offline"
    pub address: String,
    pub active_world: String,
    pub motd: String,
    pub version: String,
    pub players_online: u32,
    pub players_max: u32,
    pub players: Vec<OnlinePlayer>,
    pub latency_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratedModEntry {
    pub project_id: String,
    pub slug: String,
    pub name: String,
    pub kind: String, // "mod" | "shader" | "resourcepack"
    pub required: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratedManifest {
    pub source: String, // "remote" | "bundled"
    pub minecraft_version: String,
    pub loader: String,
    pub server_address: String,
    pub entries: Vec<CuratedModEntry>,
}

#[derive(Debug, Deserialize)]
struct PanelStatusPayload {
    online: Option<bool>,
    active_world: Option<String>,
    motd: Option<String>,
    version: Option<String>,
    players_online: Option<u32>,
    players_max: Option<u32>,
    players: Option<Vec<OnlinePlayer>>,
}

pub fn bundled_curated_manifest() -> CuratedManifest {
    CuratedManifest {
        source: "bundled".to_string(),
        minecraft_version: DEFAULT_MC_VERSION.to_string(),
        loader: "fabric".to_string(),
        server_address: DEFAULT_SERVER_ADDRESS.to_string(),
        entries: vec![
            CuratedModEntry {
                project_id: "P7dR8mSH".to_string(),
                slug: "fabric-api".to_string(),
                name: "Fabric API".to_string(),
                kind: "mod".to_string(),
                required: true,
                description: "Core hooks and APIs required by Fabric client mods.".to_string(),
            },
            CuratedModEntry {
                project_id: "AANobbMI".to_string(),
                slug: "sodium".to_string(),
                name: "Sodium".to_string(),
                kind: "mod".to_string(),
                required: true,
                description: "Modern rendering engine for massive FPS gains and smooth frame pacing.".to_string(),
            },
            CuratedModEntry {
                project_id: "YL57xq9U".to_string(),
                slug: "iris".to_string(),
                name: "Iris Shaders".to_string(),
                kind: "mod".to_string(),
                required: true,
                description: "High-performance shader loader built to work seamlessly with Sodium.".to_string(),
            },
            CuratedModEntry {
                project_id: "gvQqBUqZ".to_string(),
                slug: "lithium".to_string(),
                name: "Lithium".to_string(),
                kind: "mod".to_string(),
                required: true,
                description: "General-purpose game logic & tick optimization mod.".to_string(),
            },
            CuratedModEntry {
                project_id: "uXXizFIs".to_string(),
                slug: "ferrite-core".to_string(),
                name: "FerriteCore".to_string(),
                kind: "mod".to_string(),
                required: true,
                description: "Reduces Minecraft memory usage dramatically.".to_string(),
            },
            CuratedModEntry {
                project_id: "NNAgCjsB".to_string(),
                slug: "entityculling".to_string(),
                name: "Entity Culling".to_string(),
                kind: "mod".to_string(),
                required: true,
                description: "Skips rendering hidden mobs and block entities behind walls.".to_string(),
            },
            CuratedModEntry {
                project_id: "HVnmMxH1".to_string(),
                slug: "complementary-reimagined".to_string(),
                name: "Complementary Shaders - Reimagined".to_string(),
                kind: "shader".to_string(),
                required: false,
                description: "Cozy vanilla-faithful shader pack ready for Iris.".to_string(),
            },
        ],
    }
}

pub async fn fetch_curated_manifest(client: &Client) -> CuratedManifest {
    let req = client
        .get(MANIFEST_ENDPOINT)
        .timeout(Duration::from_secs(4))
        .send()
        .await;

    if let Ok(resp) = req {
        if resp.status().is_success() {
            if let Ok(mut parsed) = resp.json::<CuratedManifest>().await {
                parsed.source = "remote".to_string();
                return parsed;
            }
        }
    }

    bundled_curated_manifest()
}

pub async fn fetch_server_status(client: &Client, address: &str) -> ServerStatus {
    let target = if address.trim().is_empty() {
        DEFAULT_SERVER_ADDRESS
    } else {
        address.trim()
    };

    // 1. Try VillageMC web panel endpoint first
    let started = Instant::now();
    if let Ok(resp) = client
        .get(STATUS_ENDPOINT)
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(payload) = resp.json::<PanelStatusPayload>().await {
                let players = payload.players.unwrap_or_default();
                let count = payload.players_online.unwrap_or(players.len() as u32);
                return ServerStatus {
                    online: payload.online.unwrap_or(true),
                    source: "web_panel".to_string(),
                    address: target.to_string(),
                    active_world: payload
                        .active_world
                        .unwrap_or_else(|| "Cozy Hub".to_string()),
                    motd: payload
                        .motd
                        .unwrap_or_else(|| "VillageMC Network".to_string()),
                    version: payload
                        .version
                        .unwrap_or_else(|| DEFAULT_MC_VERSION.to_string()),
                    players_online: count,
                    players_max: payload.players_max.unwrap_or(20),
                    players,
                    latency_ms: Some(started.elapsed().as_millis() as u64),
                };
            }
        }
    }

    // 2. Automatic fallback: direct Minecraft Server List Ping (SLP)
    match ping_minecraft_slp(target).await {
        Ok(status) => status,
        Err(_) => ServerStatus {
            online: false,
            source: "offline".to_string(),
            address: target.to_string(),
            active_world: "Offline / Unreachable".to_string(),
            motd: "Could not reach VillageMC right now".to_string(),
            version: DEFAULT_MC_VERSION.to_string(),
            players_online: 0,
            players_max: 0,
            players: vec![],
            latency_ms: None,
        },
    }
}

fn split_host_port(address: &str) -> (&str, u16) {
    if let Some((host, port_str)) = address.rsplit_once(':') {
        if let Ok(port) = port_str.parse::<u16>() {
            return (host, port);
        }
    }
    (address, 25565)
}

pub fn encode_varint(mut value: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    let mut uval = value as u32;
    loop {
        let mut byte = (uval & 0x7F) as u8;
        uval >>= 7;
        if uval != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if uval == 0 {
            break;
        }
    }
    let _ = &mut value;
    out
}

async fn read_varint<R: AsyncReadExt + Unpin>(reader: &mut R) -> Result<i32, String> {
    let mut num_read = 0;
    let mut result: i32 = 0;
    loop {
        let mut buf = [0u8; 1];
        reader
            .read_exact(&mut buf)
            .await
            .map_err(|e| format!("SLP read failed: {e}"))?;
        let read = buf[0];
        let value = (read & 0x7F) as i32;
        result |= value << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err("VarInt too big".to_string());
        }
        if (read & 0x80) == 0 {
            break;
        }
    }
    Ok(result)
}

pub fn build_slp_handshake_packet(host: &str, port: u16) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend(encode_varint(0x00)); // Packet ID: Handshake
    payload.extend(encode_varint(769)); // Protocol version
    payload.extend(encode_varint(host.len() as i32));
    payload.extend_from_slice(host.as_bytes());
    payload.extend_from_slice(&port.to_be_bytes());
    payload.extend(encode_varint(1)); // Next state: Status

    let mut packet = encode_varint(payload.len() as i32);
    packet.extend(payload);
    packet
}

async fn ping_minecraft_slp(address: &str) -> Result<ServerStatus, String> {
    let (host, port) = split_host_port(address);
    let started = Instant::now();
    let mut stream = tokio::time::timeout(
        Duration::from_secs(4),
        TcpStream::connect((host, port)),
    )
    .await
    .map_err(|_| "SLP connection timed out".to_string())?
    .map_err(|e| format!("SLP connect error: {e}"))?;

    let handshake = build_slp_handshake_packet(host, port);
    let status_req = [0x01u8, 0x00u8]; // length 1, packet ID 0x00
    stream
        .write_all(&handshake)
        .await
        .map_err(|e| format!("SLP handshake write failed: {e}"))?;
    stream
        .write_all(&status_req)
        .await
        .map_err(|e| format!("SLP status write failed: {e}"))?;

    let _packet_len = read_varint(&mut stream).await?;
    let packet_id = read_varint(&mut stream).await?;
    if packet_id != 0x00 {
        return Err(format!("Unexpected SLP packet ID: {packet_id}"));
    }
    let json_len = read_varint(&mut stream).await? as usize;
    let mut json_buf = vec![0u8; json_len.min(1024 * 256)];
    stream
        .read_exact(&mut json_buf)
        .await
        .map_err(|e| format!("SLP JSON read failed: {e}"))?;

    let latency_ms = started.elapsed().as_millis() as u64;
    let raw_json: serde_json::Value = serde_json::from_slice(&json_buf)
        .map_err(|e| format!("Invalid SLP JSON: {e}"))?;

    let version = raw_json["version"]["name"]
        .as_str()
        .unwrap_or(DEFAULT_MC_VERSION)
        .to_string();
    let players_online = raw_json["players"]["online"].as_u64().unwrap_or(0) as u32;
    let players_max = raw_json["players"]["max"].as_u64().unwrap_or(20) as u32;

    let players = raw_json["players"]["sample"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    Some(OnlinePlayer {
                        name: item["name"].as_str()?.to_string(),
                        uuid: item["id"].as_str().map(|s| s.to_string()),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let motd = extract_motd(&raw_json["description"]);

    Ok(ServerStatus {
        online: true,
        source: "slp".to_string(),
        address: address.to_string(),
        active_world: "Cozy Hub".to_string(),
        motd,
        version,
        players_online,
        players_max,
        players,
        latency_ms: Some(latency_ms),
    })
}

fn extract_motd(desc: &serde_json::Value) -> String {
    if let Some(s) = desc.as_str() {
        return s.trim().to_string();
    }
    let mut out = String::new();
    if let Some(t) = desc["text"].as_str() {
        out.push_str(t);
    }
    if let Some(extra) = desc["extra"].as_array() {
        for part in extra {
            if let Some(t) = part["text"].as_str() {
                out.push_str(t);
            }
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "VillageMC Network".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_varint_and_slp_handshake() {
        assert_eq!(encode_varint(0), vec![0x00]);
        assert_eq!(encode_varint(127), vec![0x7f]);
        assert_eq!(encode_varint(128), vec![0x80, 0x01]);
        let pkt = build_slp_handshake_packet("play.villagemc.xyz", 25565);
        assert!(pkt.len() > 20);
        assert_eq!(pkt.last().copied(), Some(1));
    }
}
