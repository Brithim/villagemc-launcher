export type ModLoader = "fabric" | "neoforge" | "forge" | "vanilla";

export interface AppSettings {
  ram_mb: number;
  use_zgc: boolean;
  width: number;
  height: number;
  fullscreen: boolean;
  active_profile_id: string;
  ms_client_id: string;
  curseforge_api_key: string;
  auto_join_server: string;
  close_on_launch: boolean;
}

export interface NetworkLinks {
  web_panel: string;
  bluemap_smp: string;
  bluemap_hub: string;
}

export interface AccountPublicView {
  uuid: string;
  username: string;
  skin_url?: string | null;
  expires_at: string;
}

export interface DeviceCodePrompt {
  device_code: string;
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
  message: string;
}

export interface OnlinePlayer {
  name: string;
  uuid?: string | null;
}

export interface ServerStatus {
  online: boolean;
  source: "web_panel" | "slp" | "offline" | string;
  address: string;
  active_world: string;
  motd: string;
  version: string;
  players_online: number;
  players_max: number;
  players: OnlinePlayer[];
  latency_ms?: number | null;
}

export interface CuratedModEntry {
  project_id: string;
  slug: string;
  name: string;
  kind: "mod" | "shader" | "resourcepack" | string;
  required: boolean;
  description: string;
}

export interface CuratedManifest {
  source: "remote" | "bundled" | string;
  minecraft_version: string;
  loader: string;
  server_address: string;
  entries: CuratedModEntry[];
}

export interface Profile {
  id: string;
  name: string;
  is_base: boolean;
  minecraft_version: string;
  loader: ModLoader;
  loader_version?: string | null;
  java_major: number;
  ram_mb?: number | null;
  quick_play_server?: string | null;
  description: string;
  source: string;
  created_at: string;
}

export interface CreateProfileRequest {
  name: string;
  minecraft_version: string;
  loader: ModLoader;
  clone_from_base: boolean;
  quick_play_server?: string | null;
  description?: string | null;
}

export interface InstalledContent {
  file_name: string;
  enabled: boolean;
  size_bytes: number;
  category: "mods" | "shaderpacks" | "resourcepacks" | string;
}

export interface ModrinthHit {
  project_id: string;
  slug: string;
  title: string;
  description: string;
  icon_url?: string | null;
  downloads: number;
  project_type: string;
  author: string;
}

export interface SyncReport {
  manifest_source: string;
  installed: string[];
  skipped: string[];
  warnings: string[];
}

export interface ModpackImportReport {
  profile: Profile;
  files_downloaded: number;
  manual_downloads: string[];
}

export interface JavaRuntimeStatus {
  major: number;
  installed: boolean;
  java_path?: string | null;
}

export interface ProgressEvent {
  stage: string;
  message: string;
  percent: number;
}

export interface ModUpdateCandidate {
  current_file: string;
  new_file: string;
  download_url: string;
  version_number: string;
}

export interface GameLogEvent {
  stream: "stdout" | "stderr" | "system" | string;
  line: string;
}
