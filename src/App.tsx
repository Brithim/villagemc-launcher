import React, { useEffect, useMemo, useState } from "react";
import { Sparkles, X, Loader2 } from "lucide-react";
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
      // Orchestrator may not have restarted yet; silently ignore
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

  const handleLaunch = async () => {
    if (!activeProfile) return;
    setGameState("launching");
    setProgress({
      stage: "init",
      message: `Preparing ${activeProfile.name}...`,
      percent: 4,
    });
    try {
      await api.launchGame(activeProfile.id);
      setGameState("running");
      notify(`Launched ${activeProfile.name}!`, "success");
    } catch (err) {
      setGameState("idle");
      setProgress(null);
      notify(String(err), "error");
    }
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
