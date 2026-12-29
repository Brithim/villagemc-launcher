import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import type {
  AccountPublicView,
  AppSettings,
  CreateProfileRequest,
  CuratedManifest,
  DeviceCodePrompt,
  GameLogEvent,
  InstalledContent,
  JavaRuntimeStatus,
  ModpackImportReport,
  ModrinthHit,
  ModUpdateCandidate,
  NetworkLinks,
  NetworkOverview,
  Profile,
  ProgressEvent,
  ServerModpacksResponse,
  ServerStatus,
  SyncReport,
} from "../types/launcher";

export const isTauriEnv = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function getModWebUrl(item: {
  source?: string | null;
  project_id: string;
  slug?: string | null;
  project_type?: string | null;
  kind?: string | null;
  website_url?: string | null;
}): string {
  if (item.website_url && item.website_url.startsWith("http")) {
    return item.website_url;
  }
  const kind = (item.project_type || item.kind || "mod").toLowerCase();
  const slugOrId = item.slug?.trim() || item.project_id;
  const isCf =
    item.source === "curseforge" ||
    (!item.source && /^\d+$/.test(item.project_id));
  if (isCf) {
    const seg =
      kind === "modpack"
        ? "modpacks"
        : kind === "shader"
        ? "shaders"
        : kind === "resourcepack"
        ? "texture-packs"
        : "mc-mods";
    return `https://www.curseforge.com/minecraft/${seg}/${slugOrId}`;
  }
  const seg =
    kind === "shader" ||
    kind === "resourcepack" ||
    kind === "modpack" ||
    kind === "plugin" ||
    kind === "datapack"
      ? kind
      : "mod";
  return `https://modrinth.com/${seg}/${slugOrId}`;
}

const MOCK_BASE_PROFILE: Profile = {
  id: "villagemc-cozy-26-3",
  name: "VillageMC Cozy (26.3)",
  is_base: true,
  minecraft_version: "26.3",
  loader: "fabric",
  loader_version: null,
  java_major: 25,
  ram_mb: 6144,
  quick_play_server: "play.villagemc.xyz",
  description:
    "Curated Fabric 26.3 profile with Sodium, Lithium, FerriteCore, Entity Culling & Iris Shaders. Auto-joins play.villagemc.xyz.",
  source: "villagemc-base",
  created_at: new Date().toISOString(),
};

export const api = {
  getSettings: (): Promise<AppSettings> =>
    isTauriEnv()
      ? invoke("get_settings")
      : Promise.resolve({
          ram_mb: 6144,
          use_zgc: true,
          width: 1280,
          height: 720,
          fullscreen: false,
          active_profile_id: "villagemc-cozy-26-3",
          ms_client_id: "",
          curseforge_api_key: "",
          auto_join_server: "play.villagemc.xyz",
          auto_join_enabled: true,
          close_on_launch: false,
        }),

  saveSettings: (settings: AppSettings): Promise<void> =>
    isTauriEnv() ? invoke("save_settings", { settings }) : Promise.resolve(),

  getNetworkLinks: (): Promise<NetworkLinks> =>
    isTauriEnv()
      ? invoke("get_network_links")
      : Promise.resolve({
          web_panel: "https://maps.villagemc.xyz",
          bluemap_smp: "https://maps.villagemc.xyz/bluemap-smp/",
          bluemap_hub: "https://maps.villagemc.xyz/bluemap/",
        }),

  getAccount: (): Promise<AccountPublicView | null> =>
    isTauriEnv() ? invoke("get_account") : Promise.resolve(null),

  startMsLogin: (): Promise<DeviceCodePrompt> => invoke("start_ms_login"),

  pollMsLogin: (deviceCode: string): Promise<AccountPublicView | null> =>
    invoke("poll_ms_login", { deviceCode }),

  signOut: (): Promise<void> =>
    isTauriEnv() ? invoke("sign_out") : Promise.resolve(),

  getServerStatus: (): Promise<ServerStatus> =>
    isTauriEnv()
      ? invoke("get_server_status")
      : Promise.resolve({
          online: true,
          source: "slp",
          address: "play.villagemc.xyz",
          active_world: "🌲 Cozy Survival SMP",
          motd: "Welcome to VillageMC Cozy Network",
          version: "26.3",
          players_online: 2,
          players_max: 20,
          players: [{ name: "Domestix" }, { name: "my7angels" }],
          latency_ms: 24,
        }),

  getCuratedManifest: (): Promise<CuratedManifest> =>
    isTauriEnv()
      ? invoke("get_curated_manifest")
      : Promise.resolve({
          source: "bundled",
          minecraft_version: "26.3",
          loader: "fabric",
          server_address: "play.villagemc.xyz",
          entries: [
            {
              project_id: "AANobbMI",
              slug: "sodium",
              name: "Sodium",
              kind: "mod",
              required: true,
              description: "Modern rendering engine for massive FPS gains.",
            },
            {
              project_id: "YL57xq9U",
              slug: "iris",
              name: "Iris Shaders",
              kind: "mod",
              required: true,
              description: "High-performance shader loader built for Sodium.",
            },
          ],
        }),

  listProfiles: (): Promise<Profile[]> =>
    isTauriEnv()
      ? invoke("list_profiles")
      : Promise.resolve([MOCK_BASE_PROFILE]),

  createProfile: (req: CreateProfileRequest): Promise<Profile> =>
    invoke("create_profile", { req }),

  deleteProfile: (profileId: string): Promise<void> =>
    invoke("delete_profile", { profileId }),

  getInstancePath: (profileId: string): Promise<string> =>
    invoke("get_instance_path", { profileId }),

  openInstanceFolder: (profileId: string): Promise<void> =>
    invoke("open_instance_folder", { profileId }),

  listInstalledContent: (
    profileId: string,
    category: string
  ): Promise<InstalledContent[]> =>
    isTauriEnv()
      ? invoke("list_installed_content", { profileId, category })
      : Promise.resolve([]),

  toggleContent: (
    profileId: string,
    category: string,
    fileName: string
  ): Promise<string> =>
    invoke("toggle_content", { profileId, category, fileName }),

  deleteContent: (
    profileId: string,
    category: string,
    fileName: string
  ): Promise<void> =>
    invoke("delete_content", { profileId, category, fileName }),

  importLocalFiles: (
    profileId: string,
    category: string,
    sourcePaths: string[]
  ): Promise<number> =>
    invoke("import_local_files", { profileId, category, sourcePaths }),

  getJavaStatus: (major: number): Promise<JavaRuntimeStatus> =>
    isTauriEnv()
      ? invoke("get_java_status", { major })
      : Promise.resolve({ major, installed: false, java_path: null }),

  searchModrinth: (
    query: string,
    projectType: string,
    mcVersion?: string,
    loader?: string,
    sourceFilter: "all" | "modrinth" | "curseforge" = "all"
  ): Promise<ModrinthHit[]> =>
    invoke("search_modrinth", {
      query,
      projectType,
      mcVersion: mcVersion || null,
      loader: loader || null,
      sourceFilter,
    }),

  installModrinthProject: (
    profileId: string,
    projectId: string,
    projectType: string,
    source?: string
  ): Promise<string[]> =>
    invoke("install_modrinth_project", {
      profileId,
      projectId,
      projectType,
      source: source || null,
    }),

  syncBaseProfile: (includeOptionalShaders: boolean): Promise<SyncReport> =>
    invoke("sync_base_profile", { includeOptionalShaders }),

  installModrinthModpack: (
    projectId: string,
    source?: string
  ): Promise<ModpackImportReport> =>
    invoke("install_modrinth_modpack", { projectId, source: source || null }),

  importModpackArchive: (archivePath: string): Promise<ModpackImportReport> =>
    invoke("import_modpack_archive", { archivePath }),

  checkModUpdates: (profileId: string): Promise<ModUpdateCandidate[]> =>
    invoke("check_mod_updates", { profileId }),

  applyModUpdates: (
    profileId: string,
    updates: ModUpdateCandidate[]
  ): Promise<number> => invoke("apply_mod_updates", { profileId, updates }),

  getServerModpacks: (): Promise<ServerModpacksResponse> =>
    invoke("get_server_modpacks"),

  getNetworkOverview: (): Promise<NetworkOverview> =>
    invoke("get_network_overview"),

  installServerModpack: (packId: string): Promise<ModpackImportReport> =>
    invoke("install_server_modpack", { packId }),

  switchServerWorld: (mapId: string): Promise<string> =>
    invoke("switch_server_world", { mapId }),

  startServerModpack: (packId: string): Promise<string> =>
    invoke("start_server_modpack", { packId }),

  stopServerModpack: (): Promise<string> => invoke("stop_server_modpack"),

  saveCuratedManifest: (manifest: CuratedManifest): Promise<CuratedManifest> =>
    invoke("save_curated_manifest", { manifest }),

  launchGame: (profileId: string): Promise<void> =>
    invoke("launch_game", { profileId }),

  openExternalUrl: async (url: string): Promise<void> => {
    if (isTauriEnv()) {
      await openUrl(url);
    } else {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },

  openFolder: async (path: string): Promise<void> => {
    if (isTauriEnv()) {
      await openPath(path);
    }
  },

  pickFiles: async (options: {
    title: string;
    directory?: boolean;
    multiple?: boolean;
    filters?: { name: string; extensions: string[] }[];
  }): Promise<string[]> => {
    if (!isTauriEnv()) return [];
    const selected = await openDialog({
      title: options.title,
      directory: options.directory ?? false,
      multiple: options.multiple ?? false,
      filters: options.filters,
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  },

  onLaunchProgress: (
    handler: (ev: ProgressEvent) => void
  ): Promise<UnlistenFn> =>
    isTauriEnv()
      ? listen<ProgressEvent>("launch-progress", (e) => handler(e.payload))
      : Promise.resolve(() => {}),

  onGameLog: (handler: (ev: GameLogEvent) => void): Promise<UnlistenFn> =>
    isTauriEnv()
      ? listen<GameLogEvent>("game-log", (e) => handler(e.payload))
      : Promise.resolve(() => {}),

  onGameExited: (handler: () => void): Promise<UnlistenFn> =>
    isTauriEnv()
      ? listen("game-exited", () => handler())
      : Promise.resolve(() => {}),
};
