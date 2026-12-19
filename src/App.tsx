import React, { useEffect, useMemo, useState } from "react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { LogDrawer } from "./components/LogDrawer";
import { PlayPage } from "./pages/PlayPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { ModsPage } from "./pages/ModsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { api } from "./lib/tauri";
import type {
  AccountPublicView,
  AppSettings,
  GameLogEvent,
  NetworkLinks,
  Profile,
  ProgressEvent,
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
  const [loadingStatus, setLoadingStatus] = useState(false);
  const [links, setLinks] = useState<NetworkLinks>({
    web_panel: "https://maps.villagemc.xyz",
    bluemap_smp: "https://maps.villagemc.xyz/bluemap-smp/",
    bluemap_hub: "https://maps.villagemc.xyz/bluemap/",
  });

  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [launching, setLaunching] = useState(false);
  const [handoffLoading, setHandoffLoading] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);
  const [logs, setLogs] = useState<GameLogEvent[]>([]);
  const [toast, setToast] = useState<Toast | null>(null);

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

  useEffect(() => {
    api.getSettings().then(setSettings);
    api.getAccount().then(setAccount);
    api.getNetworkLinks().then(setLinks);
    refreshProfiles();
    refreshStatus();

    const unlisteners: (() => void)[] = [];
    api
      .onLaunchProgress((ev) => setProgress(ev))
      .then((u) => unlisteners.push(u));
    api
      .onGameLog((ev) =>
        setLogs((prev) => [...prev.slice(-499), ev])
      )
      .then((u) => unlisteners.push(u));
    api
      .onGameExited(() => {
        setLaunching(false);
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

  const handleSaveSettings = async (next: AppSettings) => {
    await api.saveSettings(next);
    setSettings(next);
  };

  const handleLaunch = async () => {
    if (!activeProfile) return;
    setLaunching(true);
    setProgress({
      stage: "init",
      message: `Preparing ${activeProfile.name}...`,
      percent: 4,
    });
    try {
      await api.launchGame(activeProfile.id);
      notify(`Launched ${activeProfile.name}!`, "success");
    } catch (err) {
      setLaunching(false);
      setProgress(null);
      notify(String(err), "error");
    }
  };

  const handleLaunchViaOfficial = async () => {
    if (!activeProfile) return;
    setHandoffLoading(true);
    try {
      const msg = await api.launchViaOfficialLauncher(activeProfile.id);
      notify(msg, "success");
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setHandoffLoading(false);
      window.setTimeout(() => setProgress(null), 2500);
    }
  };

  const handleLaunchViaPrism = async () => {
    if (!activeProfile) return;
    setHandoffLoading(true);
    try {
      const msg = await api.launchViaPrismLauncher(activeProfile.id);
      notify(msg, "success");
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setHandoffLoading(false);
      window.setTimeout(() => setProgress(null), 2500);
    }
  };

  const handleSyncBase = async () => {
    setSyncing(true);
    try {
      const report = await api.syncBaseProfile(true);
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

  return (
    <div className="h-screen w-screen flex cozy-bg text-slate-100 overflow-hidden select-none">
      <Sidebar
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        account={account}
        onAccountChange={setAccount}
        onOpenLogs={() => setLogsOpen((o) => !o)}
        logCount={logs.length}
        onNotify={notify}
      />

      <main className="flex-1 h-full overflow-y-auto p-6 md:p-8 pb-20">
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
            launching={launching}
            onLaunch={handleLaunch}
            onLaunchViaOfficial={handleLaunchViaOfficial}
            onLaunchViaPrism={handleLaunchViaPrism}
            handoffLoading={handoffLoading}
            onSyncBase={handleSyncBase}
            syncing={syncing}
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
      </main>

      {/* Toast Notification */}
      {toast && (
        <div
          className={`fixed top-5 right-5 z-50 max-w-sm px-4 py-3 rounded-2xl text-xs font-semibold shadow-2xl backdrop-blur-xl border ${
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
