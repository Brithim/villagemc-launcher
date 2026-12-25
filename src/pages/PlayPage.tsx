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
  CheckCircle2,
  Lock,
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

function getProfileArtwork(profile: Profile | null): string {
  if (!profile) return "/art/cozy-hero.jpg";
  const lower = `${profile.id} ${profile.name} ${profile.source}`.toLowerCase();
  if (
    lower.includes("vault") ||
    lower.includes("forge") ||
    profile.loader === "forge" ||
    profile.loader === "neoforge"
  ) {
    return "/art/vault-poster.jpg";
  }
  return "/art/cozy-hero.jpg";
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

  const heroArt = getProfileArtwork(activeProfile);

  // Server modpacks not yet downloaded locally
  const undownloadedServerPacks = (serverModpacks?.modpacks || []).filter(
    (mp) => !profiles.some((p) => p.id === `server-${mp.id}`)
  );

  return (
    <div className="pb-24">
      {/* Full-Bleed Edge-to-Edge Atmospheric Hero */}
      <section className="relative w-full min-h-[380px] flex flex-col justify-between overflow-hidden border-b border-white/[0.07]">
        {/* Dynamic Backdrop Image */}
        <img
          src={heroArt}
          alt={activeProfile?.name || "VillageMC"}
          className="absolute inset-0 w-full h-full object-cover object-center scale-[1.02] transition-all duration-700"
        />
        {/* Multi-stop cinematic obsidian scrim for razor-sharp legibility */}
        <div className="absolute inset-0 bg-gradient-to-r from-[#090c12] via-[#090c12]/80 to-[#090c12]/25" />
        <div className="absolute inset-0 bg-gradient-to-t from-[#090c12] via-transparent to-[#090c12]/55" />

        {/* Top Bar inside Hero: Live Server Status Pill */}
        <div className="relative z-10 max-w-6xl w-full mx-auto px-6 pt-5 flex flex-wrap items-center justify-between gap-3">
          <div className="glass-pill rounded-full pl-2.5 pr-3.5 py-1.5 flex items-center gap-3">
            <span
              className={`w-2.5 h-2.5 rounded-full ${
                serverStatus?.online
                  ? "bg-emerald shadow-[0_0_10px_rgba(52,211,153,0.8)]"
                  : "bg-rose-400"
              }`}
            />
            <span className="text-xs font-bold text-white">
              {serverStatus?.active_world || "VillageMC Network"}
            </span>
            <span className="text-[11px] font-mono text-slate-400 hidden sm:inline">
              {serverStatus?.address || "play.villagemc.xyz"}
            </span>
            {serverStatus?.latency_ms != null && (
              <span className="text-[11px] font-mono text-emerald tabular-nums">
                {serverStatus.latency_ms}ms
              </span>
            )}
          </div>

          <div className="flex items-center gap-2">
            {serverStatus?.online && (
              <div className="glass-pill rounded-full px-3 py-1.5 flex items-center gap-2">
                <Users className="w-3.5 h-3.5 text-sky" />
                <span className="text-xs font-semibold text-white tabular-nums">
                  {serverStatus.players_online}/{serverStatus.players_max}
                </span>
                {serverStatus.players.length > 0 && (
                  <div className="flex -space-x-1.5 ml-0.5">
                    {serverStatus.players.slice(0, 5).map((p) => (
                      <img
                        key={p.name}
                        title={p.name}
                        src={`https://mc-heads.net/avatar/${p.uuid || p.name}/24`}
                        alt={p.name}
                        className="w-5 h-5 rounded-full border border-[#090c12]"
                      />
                    ))}
                  </div>
                )}
              </div>
            )}

            <button
              onClick={onRefreshStatus}
              disabled={loadingStatus}
              className="glass-pill p-2 rounded-full text-slate-300 hover:text-white hover:border-white/25 transition"
              title="Refresh server status"
            >
              {serverStatus?.online ? (
                <RefreshCw
                  className={`w-3.5 h-3.5 ${
                    loadingStatus ? "animate-spin text-sky" : ""
                  }`}
                />
              ) : (
                <WifiOff className="w-3.5 h-3.5 text-rose-400" />
              )}
            </button>
          </div>
        </div>

        {/* Bottom Hero Content: Title + Primary Play CTA */}
        <div className="relative z-10 max-w-6xl w-full mx-auto px-6 pb-8 pt-12 flex flex-col md:flex-row md:items-end justify-between gap-6">
          <div className="space-y-3 max-w-xl">
            <div className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full bg-cherry/15 border border-cherry/35 text-cherry text-[11px] font-bold tracking-wide">
              <Sparkles className="w-3 h-3" />
              <span>
                {activeProfile?.is_base
                  ? "CURATED BASE PROFILE · FABRIC + IRIS"
                  : `${activeProfile?.loader?.toUpperCase()} PROFILE`}
              </span>
            </div>

            <h1 className="font-display text-4xl md:text-5xl font-bold tracking-tight text-white drop-shadow-sm">
              {activeProfile?.name || "VillageMC Cozy (26.4.1)"}
            </h1>

            <p className="text-sm text-slate-300 leading-relaxed max-w-lg">
              {activeProfile?.description ||
                "Curated Fabric 26.4.1 profile with Sodium, Lithium, FerriteCore, Entity Culling & Iris Shaders."}
            </p>

            <div className="flex flex-wrap items-center gap-2 pt-1 text-xs">
              <span className="glass-pill px-2.5 py-1 rounded-lg font-mono text-white">
                MC {activeProfile?.minecraft_version || "26.4.1"}
              </span>
              <span className="glass-pill px-2.5 py-1 rounded-lg text-sky capitalize font-medium">
                {activeProfile?.loader || "fabric"}
              </span>
              <span className="glass-pill px-2.5 py-1 rounded-lg text-amber flex items-center gap-1 font-mono">
                <Cpu className="w-3 h-3" />
                Java {activeProfile?.java_major || 25}
              </span>
              {activeProfile?.quick_play_server && autoJoinEnabled && (
                <span className="px-2.5 py-1 rounded-lg bg-emerald/15 border border-emerald/30 text-emerald font-mono flex items-center gap-1">
                  <Wifi className="w-3 h-3" />
                  {activeProfile.quick_play_server}
                </span>
              )}
            </div>
          </div>

          {/* Right Action Cluster */}
          <div className="flex flex-col gap-2.5 min-w-[245px]">
            <button
              onClick={onLaunch}
              disabled={gameState !== "idle"}
              className={`group flex items-center justify-center gap-2.5 px-8 py-4 rounded-2xl font-display font-bold text-lg tracking-tight active:scale-[0.98] transition ${
                gameState === "running"
                  ? "bg-emerald/20 border border-emerald/50 text-emerald cursor-default"
                  : "bg-gradient-to-r from-cherry via-pink-400 to-rose-400 text-slate-950 shadow-cherry hover:brightness-110 disabled:opacity-70"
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

            <div className="flex items-center justify-between gap-2">
              <label className="flex-1 glass-pill flex items-center justify-between px-3 py-2 rounded-xl cursor-pointer text-[11px] text-slate-300 hover:border-white/25 transition">
                <span>Auto-join server</span>
                <input
                  type="checkbox"
                  checked={autoJoinEnabled}
                  onChange={(e) => onToggleAutoJoin(e.target.checked)}
                  className="accent-emerald"
                />
              </label>

              <button
                onClick={openInstance}
                disabled={openingFolder}
                title="Open instance folder"
                className="glass-pill p-2 rounded-xl text-slate-300 hover:text-amber hover:border-amber/40 transition"
              >
                <FolderOpen className="w-4 h-4" />
              </button>
            </div>

            {!account && (
              <p className="text-[11px] text-amber text-center">
                Sign in with Microsoft in the top-right to launch.
              </p>
            )}
          </div>
        </div>
      </section>

      {/* Below Hero: Capsule Poster Shelf & Quick Utilities */}
      <div className="max-w-6xl mx-auto px-6 pt-7 space-y-7">
        {/* Capsule Poster Shelf */}
        <div className="space-y-3.5">
          <div className="flex items-center justify-between">
            <h2 className="font-display text-sm font-bold uppercase tracking-wider text-slate-400">
              Your Profiles &amp; Server Modpacks
            </h2>
            <span className="text-[11px] text-slate-500">
              Click any card to switch active profile
            </span>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-4">
            {/* Local Profiles as 3:4 Vertical Posters */}
            {profiles.map((p) => {
              const isActive = p.id === activeProfile?.id;
              const art = getProfileArtwork(p);
              return (
                <button
                  key={p.id}
                  onClick={() => onSelectProfile(p.id)}
                  className={`poster-card group relative aspect-[3/4] rounded-2xl overflow-hidden text-left border ${
                    isActive
                      ? "border-cherry shadow-cherry ring-1 ring-cherry/40"
                      : "border-white/10 hover:border-white/30"
                  }`}
                >
                  <img
                    src={art}
                    alt={p.name}
                    className="absolute inset-0 w-full h-full object-cover group-hover:scale-105 transition-transform duration-500"
                  />
                  <div className="absolute inset-0 bg-gradient-to-t from-[#090c12] via-[#090c12]/45 to-transparent" />

                  <div className="relative z-10 h-full p-3 flex flex-col justify-between">
                    <div className="flex items-center justify-between">
                      {p.is_base ? (
                        <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-cherry/20 backdrop-blur-md border border-cherry/40 text-cherry text-[10px] font-bold">
                          <Lock className="w-2.5 h-2.5" />
                          Base
                        </span>
                      ) : (
                        <span className="px-2 py-0.5 rounded-full bg-slate-950/70 backdrop-blur-md border border-white/15 text-slate-200 text-[10px] font-semibold capitalize">
                          {p.loader}
                        </span>
                      )}
                      {isActive && (
                        <CheckCircle2 className="w-4 h-4 text-cherry drop-shadow" />
                      )}
                    </div>

                    <div className="space-y-1">
                      <p className="font-display text-sm font-bold text-white leading-snug line-clamp-2">
                        {p.name}
                      </p>
                      <p className="text-[10px] font-mono text-slate-300">
                        MC {p.minecraft_version} · Java {p.java_major}
                      </p>
                    </div>
                  </div>
                </button>
              );
            })}

            {/* Undownloaded Server Modpacks right on the shelf! */}
            {undownloadedServerPacks.map((mp) => (
              <div
                key={mp.id}
                className="poster-card group relative aspect-[3/4] rounded-2xl overflow-hidden border border-sky/30 flex flex-col justify-between"
              >
                <img
                  src="/art/vault-poster.jpg"
                  alt={mp.name}
                  className="absolute inset-0 w-full h-full object-cover opacity-80 group-hover:scale-105 transition-transform duration-500"
                />
                <div className="absolute inset-0 bg-gradient-to-t from-[#090c12] via-[#090c12]/60 to-transparent" />

                <div className="relative z-10 h-full p-3 flex flex-col justify-between">
                  <div className="flex items-center justify-between">
                    <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-sky/20 backdrop-blur-md border border-sky/40 text-sky text-[10px] font-bold">
                      <Package className="w-2.5 h-2.5" />
                      Server Pack
                    </span>
                    {mp.active && (
                      <span className="px-1.5 py-0.5 rounded-full bg-emerald/20 text-emerald text-[9px] font-bold">
                        LIVE
                      </span>
                    )}
                  </div>

                  <div className="space-y-2">
                    <div>
                      <p className="font-display text-sm font-bold text-white leading-snug line-clamp-2">
                        {mp.name}
                      </p>
                      <p className="text-[10px] font-mono text-slate-300 mt-0.5">
                        MC {mp.mc_version} · {mp.mod_count} mods
                      </p>
                    </div>

                    <button
                      onClick={() => onQuickDownloadPack(mp.id, mp.name)}
                      disabled={downloadingPackId !== null}
                      className="w-full flex items-center justify-center gap-1.5 py-1.5 px-2.5 rounded-xl bg-sky text-slate-950 text-[11px] font-bold hover:brightness-110 transition disabled:opacity-60"
                    >
                      {downloadingPackId === mp.id ? (
                        <Loader2 className="w-3 h-3 animate-spin" />
                      ) : (
                        <Download className="w-3 h-3" />
                      )}
                      Quick Download
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* Compact Utility Bar */}
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
          <button
            onClick={onSyncBase}
            disabled={syncing}
            className="glass-card rounded-2xl p-3.5 flex items-center gap-3 text-left hover:border-emerald/40 transition"
          >
            <div className="w-9 h-9 rounded-xl bg-emerald/15 border border-emerald/25 flex items-center justify-center text-emerald shrink-0">
              {syncing ? (
                <Loader2 className="w-4 h-4 animate-spin" />
              ) : (
                <ShieldCheck className="w-4 h-4" />
              )}
            </div>
            <div className="min-w-0">
              <p className="text-xs font-bold text-white truncate">
                Sync Base Mods
              </p>
              <p className="text-[10px] text-slate-400 truncate">
                Sodium, Iris &amp; shaders
              </p>
            </div>
          </button>

          <button
            onClick={() => api.openExternalUrl(links.bluemap_smp)}
            className="glass-card rounded-2xl p-3.5 flex items-center gap-3 text-left hover:border-sky/40 transition"
          >
            <div className="w-9 h-9 rounded-xl bg-sky/15 border border-sky/25 flex items-center justify-center text-sky shrink-0">
              <Globe className="w-4 h-4" />
            </div>
            <div className="min-w-0 flex-1">
              <p className="text-xs font-bold text-white truncate">
                BlueMap 3D SMP
              </p>
              <p className="text-[10px] text-slate-400 truncate">
                Live 3D survival world
              </p>
            </div>
            <ExternalLink className="w-3.5 h-3.5 text-slate-500 shrink-0" />
          </button>

          <button
            onClick={() => api.openExternalUrl(links.web_panel)}
            className="glass-card rounded-2xl p-3.5 flex items-center gap-3 text-left hover:border-cherry/40 transition"
          >
            <div className="w-9 h-9 rounded-xl bg-cherry/15 border border-cherry/25 flex items-center justify-center text-cherry shrink-0">
              <Sparkles className="w-4 h-4" />
            </div>
            <div className="min-w-0 flex-1">
              <p className="text-xs font-bold text-white truncate">
                Web Control Panel
              </p>
              <p className="text-[10px] text-slate-400 truncate">
                maps.villagemc.xyz
              </p>
            </div>
            <ExternalLink className="w-3.5 h-3.5 text-slate-500 shrink-0" />
          </button>

          <button
            onClick={openInstance}
            disabled={openingFolder}
            className="glass-card rounded-2xl p-3.5 flex items-center gap-3 text-left hover:border-amber/40 transition"
          >
            <div className="w-9 h-9 rounded-xl bg-amber/15 border border-amber/25 flex items-center justify-center text-amber shrink-0">
              <FolderOpen className="w-4 h-4" />
            </div>
            <div className="min-w-0">
              <p className="text-xs font-bold text-white truncate">
                Instance Folder
              </p>
              <p className="text-[10px] text-slate-400 truncate">
                Mods, shaders &amp; logs
              </p>
            </div>
          </button>
        </div>
      </div>
    </div>
  );
};
