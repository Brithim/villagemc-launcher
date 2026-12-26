import React, { useEffect, useMemo, useRef, useState } from "react";
import { Sparkles, X, Loader2, AlertTriangle, Server, Play } from "lucide-react";
import { check as checkUpdate, type Update } from "@tauri-apps/plugin-updater";
import { TopNav, type NavTab } from "./components/TopNav";
import { ActivityPill } from "./components/ActivityPill";
import { LogDrawer } from "./components/LogDrawer";
import { PlayPage } from "./pages/PlayPage";
import { NetworkPage } from "./pages/NetworkPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { ModsPage } from "./pages/ModsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { api, isTauriEnv } from "./lib/tauri";
import type {
  AccountPublicView,
  AppSettings,
  GameLogEvent,
  NetworkLinks,
  Profile,
  ProgressEvent,
  ServerModpacksResponse,
  ServerStatus,
} from "./types/launcher";

interface Toast {
  id: number;
  message: string;
  tone: "info" | "success" | "error";
}

interface KickConfirmState {
  profileId: string;
  packId: string;
  packName: string;
  players: string[];
  activeWorld: string;
}

interface ServerWaitState {
  packName: string;
  statusMessage: string;
  elapsedSec: number;
}

const ADMIN_USERS = new Set(["domestix", "my7angels"]);

function getServerModpackId(profile: Profile | null): string | null {
  if (!profile) return null;
  if (profile.id.startsWith("server-")) {
    return profile.id.slice("server-".length);
  }
  return null;
}

function extractOtherOnlinePlayers(
  rawPlayers: unknown[],
  currentUsername?: string
): string[] {
  const me = (currentUsername || "").toLowerCase();
  const names: string[] = [];
  for (const item of rawPlayers) {
    let name = "";
    if (typeof item === "string") {
      name = item.trim();
    } else if (item && typeof item === "object") {
      const obj = item as Record<string, unknown>;
      name = String(obj.name || obj.username || "").trim();
    }
    if (name && name.toLowerCase() !== me && !names.includes(name)) {
      names.push(name);
    }
  }
  return names;
}

function formatPlayerList(names: string[]): string {
  if (names.length === 0) return "another player";
  if (names.length === 1) return names[0];
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.slice(0, -1).join(", ")}, and ${names[names.length - 1]}`;
}

export const App: React.FC = () => {
  const [activeTab, setActiveTab] = useState<NavTab>("play");
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [account, setAccount] = useState<AccountPublicView | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [serverStatus, setServerStatus] = useState<ServerStatus | null>(null);
  const [serverModpacks, setServerModpacks] =
    useState<ServerModpacksResponse | null>(null);
  const [loadingStatus, setLoadingStatus] = useState(false);
  const [links, setLinks] = useState<NetworkLinks>({
    web_panel: "https://maps.villagemc.xyz",
    bluemap_smp: "https://maps.villagemc.xyz/bluemap-smp/",
    bluemap_hub: "https://maps.villagemc.xyz/bluemap/",
  });

  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [gameState, setGameState] = useState<"idle" | "launching" | "running">(
    "idle"
  );
  const [syncing, setSyncing] = useState(false);
  const [downloadingPackId, setDownloadingPackId] = useState<string | null>(
    null
  );
  const [logsOpen, setLogsOpen] = useState(false);
  const [logs, setLogs] = useState<GameLogEvent[]>([]);
  const [toast, setToast] = useState<Toast | null>(null);

  // Kick confirmation & smart server-ready wait
  const [kickPrompt, setKickPrompt] = useState<KickConfirmState | null>(null);
  const [serverWait, setServerWait] = useState<ServerWaitState | null>(null);
  const skipWaitRef = useRef(false);
  const cancelWaitRef = useRef(false);

  // Startup auto-update banner
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [installingUpdate, setInstallingUpdate] = useState(false);

  const notify = (
    message: string,
    tone: "info" | "success" | "error" = "info"
  ) => {
    const id = Date.now();
    setToast({ id, message, tone });
    window.setTimeout(() => {
      setToast((curr) => (curr?.id === id ? null : curr));
    }, 5200);
  };

  const refreshProfiles = async () => {
    const list = await api.listProfiles();
    setProfiles(list);
  };

  const refreshStatus = async () => {
    setLoadingStatus(true);
    try {
      const status = await api.getServerStatus();
      setServerStatus(status);
    } finally {
      setLoadingStatus(false);
    }
  };

  const refreshServerModpacks = async () => {
    try {
      const resp = await api.getServerModpacks();
      setServerModpacks(resp);
    } catch {
      // Orchestrator may not be reachable
    }
  };

  useEffect(() => {
    api.getSettings().then(setSettings);
    api.getAccount().then(setAccount);
    api.getNetworkLinks().then(setLinks);
    refreshProfiles();
    refreshStatus();
    refreshServerModpacks();

    if (isTauriEnv()) {
      checkUpdate()
        .then((u) => {
          if (u) setAvailableUpdate(u);
        })
        .catch(() => {});
    }

    const unlisteners: (() => void)[] = [];
    api
      .onLaunchProgress((ev) => {
        setProgress(ev);
        if (ev.stage === "running") {
          setGameState("running");
        }
      })
      .then((u) => unlisteners.push(u));
    api
      .onGameLog((ev) => setLogs((prev) => [...prev.slice(-499), ev]))
      .then((u) => unlisteners.push(u));
    api
      .onGameExited(() => {
        setGameState("idle");
        setProgress(null);
      })
      .then((u) => unlisteners.push(u));

    const statusTimer = window.setInterval(refreshStatus, 45000);
    return () => {
      window.clearInterval(statusTimer);
      unlisteners.forEach((u) => u());
    };
  }, []);

  const activeProfile = useMemo(() => {
    if (!profiles.length) return null;
    const match = profiles.find((p) => p.id === settings?.active_profile_id);
    return match || profiles[0];
  }, [profiles, settings?.active_profile_id]);

  const handleSelectProfile = async (id: string) => {
    if (!settings) return;
    const next = { ...settings, active_profile_id: id };
    setSettings(next);
    await api.saveSettings(next);
  };

  const handleToggleAutoJoin = async (enabled: boolean) => {
    if (!settings) return;
    const next = { ...settings, auto_join_enabled: enabled };
    setSettings(next);
    await api.saveSettings(next);
  };

  const handleSaveSettings = async (next: AppSettings) => {
    await api.saveSettings(next);
    setSettings(next);
  };

  const launchLocalClient = async (profileId: string, profileName: string) => {
    setGameState("launching");
    setProgress({
      stage: "init",
      message: `Preparing ${profileName}...`,
      percent: 4,
    });
    try {
      await api.launchGame(profileId);
      setGameState("running");
      notify(`Launched ${profileName}!`, "success");
    } catch (err) {
      setGameState("idle");
      setProgress(null);
      notify(String(err), "error");
    }
  };

  const startServerPackAndWaitThenLaunch = async (
    profileId: string,
    packId: string,
    packName: string,
    alreadyBooting = false
  ) => {
    skipWaitRef.current = false;
    cancelWaitRef.current = false;
    setGameState("launching");

    if (!alreadyBooting) {
      setServerWait({
        packName,
        statusMessage: `Requesting VillageMC server to start ${packName}...`,
        elapsedSec: 0,
      });
      setProgress({
        stage: "server",
        message: `Starting ${packName} on server...`,
        percent: 8,
      });
      try {
        await api.startServerModpack(packId);
      } catch (err) {
        setServerWait(null);
        setGameState("idle");
        setProgress(null);
        notify(`Could not start server modpack: ${String(err)}`, "error");
        return;
      }
    }

    const startedAt = Date.now();
    const maxWaitSec = 180;

    while (!skipWaitRef.current && !cancelWaitRef.current) {
      const elapsedSec = Math.floor((Date.now() - startedAt) / 1000);
      if (elapsedSec >= maxWaitSec) {
        notify(
          `Server is still starting after ${maxWaitSec}s — launching client now.`,
          "info"
        );
        break;
      }

      try {
        const ov = await api.getNetworkOverview();
        const mpState = ov.modpacks;
        const isLive =
          mpState.active_modpack_id === packId &&
          mpState.boot_state === "running";

        if (isLive) {
          setServerWait({
            packName,
            statusMessage: `${packName} server is online! Launching Minecraft...`,
            elapsedSec,
          });
          setProgress({
            stage: "server",
            message: `${packName} server is ready!`,
            percent: 95,
          });
          await new Promise((r) => setTimeout(r, 2500));
          break;
        }

        const msg =
          mpState.boot_message ||
          `Booting ${packName} on VillageMC server...`;
        const pct = Math.min(90, 12 + Math.floor((elapsedSec / 90) * 78));
        setServerWait({
          packName,
          statusMessage: msg,
          elapsedSec,
        });
        setProgress({
          stage: "server",
          message: `Waiting for ${packName} server (${elapsedSec}s)...`,
          percent: pct,
        });
      } catch {
        // Keep polling if server momentarily reloads
      }

      await new Promise((r) => setTimeout(r, 3000));
    }

    setServerWait(null);
    if (cancelWaitRef.current) {
      setGameState("idle");
      setProgress(null);
      return;
    }

    refreshStatus();
    await launchLocalClient(profileId, packName);
  };

  const handleLaunch = async () => {
    if (!activeProfile) return;

    const serverPackId = getServerModpackId(activeProfile);
    const isAdmin = Boolean(
      account && ADMIN_USERS.has(account.username.toLowerCase())
    );

    if (serverPackId && isAdmin) {
      setGameState("launching");
      setProgress({
        stage: "preflight",
        message: "Checking VillageMC server status...",
        percent: 5,
      });

      try {
        const overview = await api.getNetworkOverview();
        const mp = overview.modpacks;

        // 1. Modpack is already running on the server -> launch client immediately
        if (
          mp.active_modpack_id === serverPackId &&
          mp.boot_state === "running"
        ) {
          await launchLocalClient(activeProfile.id, activeProfile.name);
          return;
        }

        // 2. Modpack is already booting -> wait for it to finish, then launch
        if (
          mp.boot_state === "loading" &&
          mp.boot_pack_name
            .toLowerCase()
            .includes(activeProfile.name.toLowerCase().slice(0, 8))
        ) {
          await startServerPackAndWaitThenLaunch(
            activeProfile.id,
            serverPackId,
            activeProfile.name,
            true
          );
          return;
        }

        // 3. Check if anyone else is currently online in Cozy Hub / SMP / active map
        const otherPlayers = extractOtherOnlinePlayers(
          overview.online_players,
          account?.username
        );

        if (otherPlayers.length > 0) {
          setGameState("idle");
          setProgress(null);
          setKickPrompt({
            profileId: activeProfile.id,
            packId: serverPackId,
            packName: activeProfile.name,
            players: otherPlayers,
            activeWorld: overview.active_world || "VillageMC",
          });
          return;
        }

        // 4. Server is empty -> auto-start the modpack on the server and wait until ready!
        notify(
          `No one is online — starting ${activeProfile.name} on VillageMC server first!`,
          "info"
        );
        await startServerPackAndWaitThenLaunch(
          activeProfile.id,
          serverPackId,
          activeProfile.name,
          false
        );
        return;
      } catch {
        // If overview check fails, don't block launching the local client
      }
    }

    await launchLocalClient(activeProfile.id, activeProfile.name);
  };

  const handleQuickDownloadPack = async (packId: string, packName: string) => {
    setDownloadingPackId(packId);
    try {
      const report = await api.installServerModpack(packId);
      await refreshProfiles();
      await handleSelectProfile(report.profile.id);
      notify(
        `Synced '${packName}' (${report.files_downloaded} file(s) downloaded)! Click Play VillageMC to launch.`,
        "success"
      );
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setDownloadingPackId(null);
      window.setTimeout(() => setProgress(null), 2500);
    }
  };

  const handleSyncBase = async () => {
    setSyncing(true);
    try {
      const report = await api.syncBaseProfile(true);
      await refreshProfiles();
      if (report.warnings.length > 0) {
        notify(
          `Synced ${report.installed.length} file(s), ${report.warnings.length} note(s).`,
          "info"
        );
      } else {
        notify(
          `VillageMC Base synced! (${report.installed.length} downloaded, ${report.skipped.length} already up to date)`,
          "success"
        );
      }
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setSyncing(false);
      window.setTimeout(() => setProgress(null), 2500);
    }
  };

  const handleInstallBannerUpdate = async () => {
    if (!availableUpdate) return;
    setInstallingUpdate(true);
    try {
      await availableUpdate.downloadAndInstall();
      notify(
        `Updated to v${availableUpdate.version}! Restart VillageMC Launcher to apply.`,
        "success"
      );
      setAvailableUpdate(null);
    } catch (err) {
      notify(`Update failed: ${String(err)}`, "error");
    } finally {
      setInstallingUpdate(false);
    }
  };

  return (
    <div className="h-screen w-screen flex flex-col cozy-bg text-slate-100 overflow-hidden select-none">
      <TopNav
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        account={account}
        onAccountChange={setAccount}
        onNotify={notify}
      />

      <main className="flex-1 overflow-y-auto">
        {/* Startup Auto-Update Banner */}
        {availableUpdate && (
          <div className="max-w-6xl mx-auto px-6 pt-4">
            <div className="glass-card rounded-2xl px-4 py-3 border border-cherry/40 flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-2.5 text-xs">
                <Sparkles className="w-4 h-4 text-cherry shrink-0" />
                <span className="text-white font-semibold">
                  VillageMC Launcher v{availableUpdate.version} is ready!
                </span>
              </div>
              <div className="flex items-center gap-2">
                <button
                  onClick={handleInstallBannerUpdate}
                  disabled={installingUpdate}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110 disabled:opacity-60"
                >
                  {installingUpdate && (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  )}
                  {installingUpdate ? "Updating..." : "Install Update"}
                </button>
                <button
                  onClick={() => setAvailableUpdate(null)}
                  className="p-1 rounded-lg text-slate-400 hover:text-white hover:bg-white/10"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
            </div>
          </div>
        )}

        {/* Smart Server-Ready Wait Banner */}
        {serverWait && (
          <div className="max-w-6xl mx-auto px-6 pt-4">
            <div className="glass-card rounded-2xl px-4 py-3.5 border border-sky/40 flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-3 min-w-0">
                <div className="w-9 h-9 rounded-xl bg-sky/15 border border-sky/30 flex items-center justify-center text-sky shrink-0">
                  <Server className="w-4 h-4 animate-pulse" />
                </div>
                <div className="min-w-0">
                  <p className="text-xs font-bold text-white">
                    Waiting for {serverWait.packName} server to boot (
                    <span className="font-mono text-sky tabular-nums">
                      {serverWait.elapsedSec}s
                    </span>
                    )
                  </p>
                  <p className="text-[11px] text-slate-400 truncate">
                    {serverWait.statusMessage} — client will launch
                    automatically once ready so auto-join connects cleanly.
                  </p>
                </div>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <button
                  onClick={() => {
                    skipWaitRef.current = true;
                  }}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-sky text-slate-950 text-xs font-bold hover:brightness-110"
                >
                  <Play className="w-3 h-3 fill-slate-950" />
                  Launch Client Now
                </button>
                <button
                  onClick={() => {
                    cancelWaitRef.current = true;
                  }}
                  className="px-2.5 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 text-xs text-slate-300"
                >
                  Cancel
                </button>
              </div>
            </div>
          </div>
        )}

        {activeTab === "play" && (
          <PlayPage
            account={account}
            profiles={profiles}
            activeProfile={activeProfile}
            onSelectProfile={handleSelectProfile}
            serverStatus={serverStatus}
            loadingStatus={loadingStatus}
            onRefreshStatus={refreshStatus}
            links={links}
            progress={progress}
            gameState={gameState}
            onLaunch={handleLaunch}
            autoJoinEnabled={settings?.auto_join_enabled ?? true}
            onToggleAutoJoin={handleToggleAutoJoin}
            serverModpacks={serverModpacks}
            onQuickDownloadPack={handleQuickDownloadPack}
            downloadingPackId={downloadingPackId}
            onSyncBase={handleSyncBase}
            syncing={syncing}
          />
        )}

        {activeTab !== "play" && (
          <div className="p-6 md:p-8 pb-24">
            {activeTab === "network" && (
              <NetworkPage
                account={account}
                profiles={profiles}
                onRefreshProfiles={refreshProfiles}
                onSelectProfile={handleSelectProfile}
                onGoToPlay={() => setActiveTab("play")}
                progress={progress}
                onNotify={notify}
              />
            )}

            {activeTab === "profiles" && (
              <ProfilesPage
                profiles={profiles}
                activeProfileId={activeProfile?.id || ""}
                onSelectProfile={handleSelectProfile}
                onRefreshProfiles={refreshProfiles}
                onNotify={notify}
              />
            )}

            {activeTab === "mods" && (
              <ModsPage
                profiles={profiles}
                activeProfile={activeProfile}
                onSelectProfile={handleSelectProfile}
                onSyncBase={handleSyncBase}
                syncing={syncing}
                onGoToProfiles={() => setActiveTab("profiles")}
                onNotify={notify}
              />
            )}

            {activeTab === "settings" && settings && (
              <SettingsPage
                settings={settings}
                onSaveSettings={handleSaveSettings}
                onNotify={notify}
              />
            )}
          </div>
        )}
      </main>

      {/* Online Player Kick Confirmation Modal */}
      {kickPrompt && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
          <div className="glass-card rounded-3xl max-w-md w-full p-6 space-y-5 border border-amber/35">
            <div className="flex items-start gap-3">
              <div className="w-10 h-10 rounded-2xl bg-amber/15 border border-amber/35 flex items-center justify-center text-amber shrink-0">
                <AlertTriangle className="w-5 h-5" />
              </div>
              <div>
                <h2 className="font-display text-lg font-bold text-white">
                  Player Currently Online
                </h2>
                <p className="text-xs text-slate-300 mt-1.5 leading-relaxed">
                  Are you sure you want to load{" "}
                  <span className="text-white font-semibold">
                    {kickPrompt.packName}
                  </span>{" "}
                  and kick{" "}
                  <span className="text-amber font-bold">
                    {formatPlayerList(kickPrompt.players)}
                  </span>{" "}
                  off the server ({kickPrompt.activeWorld})?
                </p>
              </div>
            </div>

            <div className="flex flex-col gap-2">
              <button
                onClick={() => {
                  const p = kickPrompt;
                  setKickPrompt(null);
                  startServerPackAndWaitThenLaunch(
                    p.profileId,
                    p.packId,
                    p.packName,
                    false
                  );
                }}
                className="w-full py-2.5 px-4 rounded-xl bg-cherry text-slate-950 font-bold text-xs hover:brightness-110 transition"
              >
                Yes, Load Modpack &amp; Switch Server
              </button>

              <div className="grid grid-cols-2 gap-2">
                <button
                  onClick={() => {
                    const p = kickPrompt;
                    setKickPrompt(null);
                    launchLocalClient(p.profileId, p.packName);
                  }}
                  className="py-2 px-3 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-semibold text-slate-200 transition"
                >
                  Launch Client Only
                </button>
                <button
                  onClick={() => setKickPrompt(null)}
                  className="py-2 px-3 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-semibold text-slate-400 hover:text-white transition"
                >
                  Cancel
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Persistent Floating Activity & Console Pill */}
      <ActivityPill
        progress={progress}
        logCount={logs.length}
        onToggleLogs={() => setLogsOpen((o) => !o)}
      />

      {/* Toast Notification */}
      {toast && (
        <div
          className={`fixed top-20 right-5 z-50 max-w-sm px-4 py-3 rounded-2xl text-xs font-semibold shadow-2xl backdrop-blur-xl border ${
            toast.tone === "error"
              ? "bg-rose-950/90 border-rose-500/40 text-rose-100"
              : toast.tone === "success"
              ? "bg-emerald-950/90 border-emerald/40 text-emerald-100"
              : "bg-slate-900/90 border-sky/40 text-slate-100"
          }`}
        >
          {toast.message}
        </div>
      )}

      <LogDrawer
        open={logsOpen}
        logs={logs}
        onClose={() => setLogsOpen(false)}
        onClear={() => setLogs([])}
      />
    </div>
  );
};

export default App;
