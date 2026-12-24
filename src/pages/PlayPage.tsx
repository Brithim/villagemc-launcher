import React, { useState } from "react";
import {
  Play,
  RefreshCw,
  Globe,
  ExternalLink,
  FolderOpen,
  Sparkles,
  Users,
  Cpu,
  Wifi,
  WifiOff,
  Loader2,
  ShieldCheck,
  Package,
  Download,
} from "lucide-react";
import type {
  AccountPublicView,
  NetworkLinks,
  Profile,
  ProgressEvent,
  ServerModpacksResponse,
  ServerStatus,
} from "../types/launcher";
import { api } from "../lib/tauri";
import { LaunchProgress } from "../components/LaunchProgress";

interface PlayPageProps {
  account: AccountPublicView | null;
  profiles: Profile[];
  activeProfile: Profile | null;
  onSelectProfile: (id: string) => void;
  serverStatus: ServerStatus | null;
  loadingStatus: boolean;
  onRefreshStatus: () => void;
  links: NetworkLinks;
  progress: ProgressEvent | null;
  gameState: "idle" | "launching" | "running";
  onLaunch: () => void;
  autoJoinEnabled: boolean;
  onToggleAutoJoin: (enabled: boolean) => void;
  serverModpacks: ServerModpacksResponse | null;
  onQuickDownloadPack: (packId: string, packName: string) => void;
  downloadingPackId: string | null;
  onSyncBase: () => void;
  syncing: boolean;
}

export const PlayPage: React.FC<PlayPageProps> = ({
  account,
  profiles,
  activeProfile,
  onSelectProfile,
  serverStatus,
  loadingStatus,
  onRefreshStatus,
  links,
  progress,
  gameState,
  onLaunch,
  autoJoinEnabled,
  onToggleAutoJoin,
  serverModpacks,
  onQuickDownloadPack,
  downloadingPackId,
  onSyncBase,
  syncing,
}) => {
  const [openingFolder, setOpeningFolder] = useState(false);

  const openInstance = async () => {
    if (!activeProfile) return;
    setOpeningFolder(true);
    try {
      await api.openInstanceFolder(activeProfile.id);
    } finally {
      setOpeningFolder(false);
    }
  };

  return (
    <div className="space-y-5 max-w-4xl mx-auto">
      {/* Live Server Status Strip */}
      <div className="glass-card rounded-3xl p-4 flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3.5">
          <div
            className={`w-11 h-11 rounded-2xl flex items-center justify-center border ${
              serverStatus?.online
                ? "bg-emerald/15 border-emerald/35 text-emerald"
                : "bg-slate-800/80 border-white/10 text-slate-400"
            }`}
          >
            {serverStatus?.online ? (
              <Wifi className="w-5 h-5" />
            ) : (
              <WifiOff className="w-5 h-5" />
            )}
          </div>

          <div>
            <div className="flex items-center gap-2">
              <span className="text-sm font-bold text-white">
                {serverStatus?.active_world || "VillageMC Network"}
              </span>
              <span
                className={`px-2 py-0.5 rounded-full text-[10px] font-semibold uppercase tracking-wide ${
                  serverStatus?.online
                    ? "bg-emerald/15 text-emerald border border-emerald/30"
                    : "bg-rose-500/15 text-rose-300 border border-rose-500/30"
                }`}
              >
                {serverStatus?.online ? "Online" : "Offline"}
              </span>
              {serverStatus?.latency_ms != null && (
                <span className="text-[11px] font-mono text-slate-400">
                  {serverStatus.latency_ms} ms
                </span>
              )}
            </div>
            <p className="text-xs text-slate-400 mt-0.5 font-mono">
              {serverStatus?.address || "play.villagemc.xyz"} · MC{" "}
              {serverStatus?.version || "26.4.1"}
            </p>
          </div>
        </div>

        {/* Online Players & Refresh */}
        <div className="flex items-center gap-3">
          {serverStatus?.online && (
            <div className="flex items-center gap-2 px-3 py-1.5 rounded-full glass-pill">
              <Users className="w-3.5 h-3.5 text-sky" />
              <span className="text-xs font-semibold text-white">
                {serverStatus.players_online}/{serverStatus.players_max}
              </span>
              {serverStatus.players.length > 0 && (
                <div className="flex -space-x-1.5 ml-1">
                  {serverStatus.players.slice(0, 5).map((p) => (
                    <img
                      key={p.name}
                      title={p.name}
                      src={`https://mc-heads.net/avatar/${p.uuid || p.name}/24`}
                      alt={p.name}
                      className="w-5 h-5 rounded-md border border-slate-900"
                    />
                  ))}
                </div>
              )}
            </div>
          )}

          <button
            onClick={onRefreshStatus}
            disabled={loadingStatus}
            className="p-2 rounded-xl bg-white/5 hover:bg-white/10 text-slate-300 hover:text-white border border-white/10 transition"
            title="Refresh server status"
          >
            <RefreshCw
              className={`w-4 h-4 ${loadingStatus ? "animate-spin text-sky" : ""}`}
            />
          </button>
        </div>
      </div>

      {/* Hero Play Card */}
      <div className="relative overflow-hidden glass-card rounded-3xl p-7 border border-cherry/25">
        <div className="pointer-events-none absolute -top-20 -right-20 w-72 h-72 rounded-full bg-cherry/15 blur-3xl" />
        <div className="pointer-events-none absolute -bottom-24 -left-16 w-72 h-72 rounded-full bg-sky/10 blur-3xl" />

        <div className="relative z-10 flex flex-col md:flex-row md:items-center justify-between gap-6">
          <div className="space-y-3 max-w-xl">
            <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-cherry/15 border border-cherry/30 text-cherry text-xs font-semibold">
              <Sparkles className="w-3.5 h-3.5" />
              <span>
                {activeProfile?.is_base
                  ? "Curated VillageMC Base · Fabric + Performance + Iris"
                  : `Custom Profile · ${activeProfile?.loader?.toUpperCase()}`}
              </span>
            </div>

            <h2 className="text-3xl font-extrabold tracking-tight text-white">
              {activeProfile?.name || "VillageMC Cozy (26.4.1)"}
            </h2>

            <p className="text-sm text-slate-300 leading-relaxed">
              {activeProfile?.description ||
                "Launch Minecraft 26.4.1 with Fabric, Sodium, Lithium, Iris Shaders, and Temurin Java 25, dropping straight into play.villagemc.xyz."}
            </p>

            <div className="flex flex-wrap items-center gap-2 pt-1 text-xs text-slate-300">
              <span className="px-2.5 py-1 rounded-lg bg-white/5 border border-white/10 font-mono">
                MC {activeProfile?.minecraft_version || "26.4.1"}
              </span>
              <span className="px-2.5 py-1 rounded-lg bg-white/5 border border-white/10 capitalize">
                {activeProfile?.loader || "fabric"}
              </span>
              <span className="px-2.5 py-1 rounded-lg bg-white/5 border border-white/10 flex items-center gap-1">
                <Cpu className="w-3.5 h-3.5 text-amber" />
                Java {activeProfile?.java_major || 25}
              </span>
              {activeProfile?.quick_play_server && (
                <span className="px-2.5 py-1 rounded-lg bg-emerald/10 border border-emerald/25 text-emerald font-mono">
                  Auto-Join: {activeProfile.quick_play_server}
                </span>
              )}
            </div>
          </div>

          {/* Primary Play Action */}
          <div className="flex flex-col gap-3 min-w-[235px]">
            <button
              onClick={onLaunch}
              disabled={gameState !== "idle"}
              className={`group relative flex items-center justify-center gap-2.5 px-7 py-4 rounded-2xl font-extrabold text-base active:scale-[0.99] transition ${
                gameState === "running"
                  ? "bg-emerald/20 border border-emerald/45 text-emerald cursor-default"
                  : "bg-gradient-to-r from-cherry to-pink-400 text-slate-950 shadow-cherry hover:brightness-110 disabled:opacity-70"
              }`}
            >
              {gameState === "launching" ? (
                <Loader2 className="w-5 h-5 animate-spin" />
              ) : gameState === "running" ? (
                <span className="w-2.5 h-2.5 rounded-full bg-emerald animate-pulse" />
              ) : (
                <Play className="w-5 h-5 fill-slate-950" />
              )}
              <span>
                {gameState === "launching"
                  ? "Launching..."
                  : gameState === "running"
                  ? "Running"
                  : "Play VillageMC"}
              </span>
            </button>

            <label className="flex items-center justify-between px-3 py-2 rounded-xl bg-slate-950/60 border border-white/10 cursor-pointer text-[11px] text-slate-300 hover:border-white/20 transition">
              <span>Auto-join server on launch</span>
              <input
                type="checkbox"
                checked={autoJoinEnabled}
                onChange={(e) => onToggleAutoJoin(e.target.checked)}
                className="accent-emerald"
              />
            </label>

            {!account && (
              <p className="text-[11px] text-amber text-center">
                Sign in with Microsoft in the sidebar to play.
              </p>
            )}

            <select
              value={activeProfile?.id || ""}
              onChange={(e) => onSelectProfile(e.target.value)}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-slate-200 focus:outline-none focus:border-cherry/50"
            >
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.is_base ? "🌸 " : "📦 "}
                  {p.name} ({p.minecraft_version})
                </option>
              ))}
            </select>
          </div>
        </div>
      </div>

      {/* Live Progress Bar */}
      <LaunchProgress progress={progress} />

      {/* Server Modpacks Quick-Download Banner */}
      {serverModpacks && serverModpacks.modpacks.length > 0 && (
        <div className="glass-card rounded-2xl p-4 border border-sky/25 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="w-9 h-9 rounded-xl bg-sky/15 border border-sky/30 flex items-center justify-center text-sky shrink-0">
              <Package className="w-4 h-4" />
            </div>
            <div>
              <p className="text-xs font-bold text-white">
                Server Modpack Ready:{" "}
                <span className="text-sky">
                  {serverModpacks.modpacks.find((m) => m.active)?.name ||
                    serverModpacks.modpacks[0].name}
                </span>
              </p>
              <p className="text-[11px] text-slate-400">
                {(() => {
                  const p =
                    serverModpacks.modpacks.find((m) => m.active) ||
                    serverModpacks.modpacks[0];
                  return `MC ${p.mc_version} · ${p.loader} · ${p.mod_count} mods · port ${serverModpacks.modpack_port}`;
                })()}
              </p>
            </div>
          </div>

          {(() => {
            const p =
              serverModpacks.modpacks.find((m) => m.active) ||
              serverModpacks.modpacks[0];
            const hasLocal = profiles.some((pr) => pr.id === `server-${p.id}`);
            return (
              <button
                onClick={() => onQuickDownloadPack(p.id, p.name)}
                disabled={downloadingPackId !== null}
                className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-sky text-slate-950 text-xs font-bold hover:brightness-110 transition disabled:opacity-60"
              >
                {downloadingPackId === p.id ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Download className="w-3.5 h-3.5" />
                )}
                {hasLocal ? "Sync Server Pack" : "Quick Download Pack"}
              </button>
            );
          })()}
        </div>
      )}

      {/* Quick Actions Row */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3">
        <button
          onClick={onSyncBase}
          disabled={syncing}
          className="glass-card rounded-2xl p-4 text-left hover:border-emerald/40 transition group"
        >
          <div className="flex items-center justify-between">
            <ShieldCheck className="w-5 h-5 text-emerald" />
            {syncing && <Loader2 className="w-4 h-4 animate-spin text-emerald" />}
          </div>
          <p className="text-sm font-semibold text-white mt-2.5">
            Sync Base Mods
          </p>
          <p className="text-[11px] text-slate-400 mt-0.5">
            Sodium, Lithium, Iris &amp; Cozy shaders
          </p>
        </button>

        <button
          onClick={() => api.openExternalUrl(links.bluemap_smp)}
          className="glass-card rounded-2xl p-4 text-left hover:border-sky/40 transition"
        >
          <div className="flex items-center justify-between">
            <Globe className="w-5 h-5 text-sky" />
            <ExternalLink className="w-3.5 h-3.5 text-slate-500" />
          </div>
          <p className="text-sm font-semibold text-white mt-2.5">
            BlueMap 3D SMP
          </p>
          <p className="text-[11px] text-slate-400 mt-0.5">
            Explore Cozy Survival in 3D
          </p>
        </button>

        <button
          onClick={() => api.openExternalUrl(links.web_panel)}
          className="glass-card rounded-2xl p-4 text-left hover:border-cherry/40 transition"
        >
          <div className="flex items-center justify-between">
            <Sparkles className="w-5 h-5 text-cherry" />
            <ExternalLink className="w-3.5 h-3.5 text-slate-500" />
          </div>
          <p className="text-sm font-semibold text-white mt-2.5">
            Web Control Panel
          </p>
          <p className="text-[11px] text-slate-400 mt-0.5">
            maps.villagemc.xyz
          </p>
        </button>

        <button
          onClick={openInstance}
          disabled={openingFolder}
          className="glass-card rounded-2xl p-4 text-left hover:border-amber/40 transition"
        >
          <div className="flex items-center justify-between">
            <FolderOpen className="w-5 h-5 text-amber" />
          </div>
          <p className="text-sm font-semibold text-white mt-2.5">
            Instance Folder
          </p>
          <p className="text-[11px] text-slate-400 mt-0.5">
            Open mods, shaders &amp; screenshots
          </p>
        </button>
      </div>
    </div>
  );
};
