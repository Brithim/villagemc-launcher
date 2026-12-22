import React, { useEffect, useState } from "react";
import {
  Globe,
  Package,
  Download,
  Play,
  Square,
  RefreshCw,
  ShieldCheck,
  Loader2,
  Map,
  Clock,
} from "lucide-react";
import type {
  AccountPublicView,
  NetworkOverview,
  Profile,
  ProgressEvent,
} from "../types/launcher";
import { api } from "../lib/tauri";
import { LaunchProgress } from "../components/LaunchProgress";

interface NetworkPageProps {
  account: AccountPublicView | null;
  profiles: Profile[];
  onRefreshProfiles: () => Promise<void>;
  onSelectProfile: (id: string) => void;
  onGoToPlay: () => void;
  progress: ProgressEvent | null;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

const ADMIN_USERS = new Set(["domestix", "my7angels"]);

export const NetworkPage: React.FC<NetworkPageProps> = ({
  account,
  profiles,
  onRefreshProfiles,
  onSelectProfile,
  onGoToPlay,
  progress,
  onNotify,
}) => {
  const [overview, setOverview] = useState<NetworkOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const isAdmin = Boolean(
    account && ADMIN_USERS.has(account.username.toLowerCase())
  );

  const refresh = async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await api.getNetworkOverview();
      setOverview(data);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    refresh();
  }, []);

  const handleDownloadPack = async (packId: string, packName: string) => {
    setBusyId(`dl:${packId}`);
    try {
      const report = await api.installServerModpack(packId);
      await onRefreshProfiles();
      onSelectProfile(report.profile.id);
      onNotify(
        `Synced '${packName}' (${report.files_downloaded} file(s) updated)! Ready to launch.`,
        "success"
      );
      onGoToPlay();
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const handleStartModpack = async (packId: string) => {
    setBusyId(`start:${packId}`);
    try {
      const msg = await api.startServerModpack(packId);
      onNotify(msg, "success");
      setTimeout(refresh, 1500);
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const handleStopActive = async () => {
    setBusyId("stop");
    try {
      const msg = await api.stopServerModpack();
      onNotify(msg, "info");
      setTimeout(refresh, 1500);
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const handleSwitchWorld = async (mapId: string) => {
    setBusyId(`map:${mapId}`);
    try {
      const msg = await api.switchServerWorld(mapId);
      onNotify(msg, "success");
      setTimeout(refresh, 1500);
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const formatUptime = (secs: number) => {
    if (!secs) return "Idle";
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? `${h}h ${m}m` : `${m}m`;
  };

  return (
    <div className="space-y-6 max-w-4xl mx-auto">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-bold text-white flex items-center gap-2">
            <Globe className="w-5 h-5 text-sky" />
            VillageMC Network &amp; Server Modpacks
          </h2>
          <p className="text-xs text-slate-400 mt-0.5">
            Download installed server modpacks in 1 click and manage active
            worlds directly from your launcher.
          </p>
        </div>

        <div className="flex items-center gap-2">
          {isAdmin && (
            <span className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full bg-emerald/15 border border-emerald/35 text-emerald text-[11px] font-semibold">
              <ShieldCheck className="w-3.5 h-3.5" />
              Mojang Admin Verified ({account?.username})
            </span>
          )}
          <button
            onClick={refresh}
            disabled={loading}
            className="p-2 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-slate-300"
            title="Refresh server overview"
          >
            <RefreshCw
              className={`w-4 h-4 ${loading ? "animate-spin text-sky" : ""}`}
            />
          </button>
        </div>
      </div>

      <LaunchProgress progress={progress} />

      {error && (
        <div className="glass-card rounded-2xl p-4 border border-amber/30 text-xs text-amber">
          <p className="font-semibold">Could not reach /launcher/overview</p>
          <p className="text-slate-300 mt-1">{error}</p>
        </div>
      )}

      {overview && (
        <>
          {/* Live State Strip */}
          <div className="glass-card rounded-2xl p-4 flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-0.5">
              <p className="text-[11px] uppercase tracking-wider text-slate-400">
                Active Server World
              </p>
              <p className="text-base font-bold text-white">
                {overview.active_world}
              </p>
              <p className="text-xs text-slate-400">{overview.message}</p>
            </div>

            <div className="flex items-center gap-3">
              <div className="px-3 py-1.5 rounded-xl bg-white/5 border border-white/10 text-xs text-slate-300 flex items-center gap-1.5">
                <Clock className="w-3.5 h-3.5 text-sky" />
                {formatUptime(overview.uptime_seconds)}
              </div>
              {isAdmin && overview.state === "running" && (
                <button
                  onClick={handleStopActive}
                  disabled={busyId === "stop"}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-rose-500/15 hover:bg-rose-500/25 border border-rose-500/35 text-rose-300 text-xs font-semibold"
                >
                  {busyId === "stop" ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <Square className="w-3.5 h-3.5" />
                  )}
                  Stop Active
                </button>
              )}
            </div>
          </div>

          {/* Server Modpacks */}
          <div className="glass-card rounded-3xl p-5 space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Package className="w-5 h-5 text-cherry" />
                <div>
                  <h3 className="text-sm font-bold text-white">
                    Installed Server Modpacks
                  </h3>
                  <p className="text-[11px] text-slate-400">
                    1-click hybrid download (Modrinth CDN or direct from
                    VillageMC server) on port{" "}
                    <code className="text-sky">
                      {overview.modpacks.modpack_port}
                    </code>
                  </p>
                </div>
              </div>
            </div>

            {overview.modpacks.modpacks.length === 0 ? (
              <p className="text-xs text-slate-500">
                No modpacks installed on the server yet.
              </p>
            ) : (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                {overview.modpacks.modpacks.map((mp) => {
                  const localProfile = profiles.find(
                    (p) => p.id === `server-${mp.id}`
                  );
                  return (
                    <div
                      key={mp.id}
                      className={`rounded-2xl p-4 bg-slate-950/65 border space-y-3 ${
                        mp.active
                          ? "border-emerald/45"
                          : "border-white/10"
                      }`}
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div>
                          <div className="flex items-center gap-2">
                            <p className="text-sm font-bold text-white">
                              {mp.name}
                            </p>
                            {mp.active && (
                              <span className="px-2 py-0.5 rounded-full bg-emerald/15 text-emerald text-[10px] font-bold">
                                LIVE
                              </span>
                            )}
                          </div>
                          <p className="text-[11px] text-slate-400 mt-0.5">
                            MC {mp.mc_version} ·{" "}
                            <span className="capitalize">{mp.loader}</span> ·{" "}
                            {mp.mod_count} mods · {mp.ram || "8G"} RAM
                          </p>
                        </div>
                      </div>

                      <div className="flex flex-wrap items-center gap-2">
                        <button
                          onClick={() => handleDownloadPack(mp.id, mp.name)}
                          disabled={busyId !== null}
                          className="flex-1 flex items-center justify-center gap-1.5 px-3 py-2 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110 disabled:opacity-60"
                        >
                          {busyId === `dl:${mp.id}` ? (
                            <Loader2 className="w-3.5 h-3.5 animate-spin" />
                          ) : (
                            <Download className="w-3.5 h-3.5" />
                          )}
                          {localProfile ? "Sync Pack" : "Quick Download"}
                        </button>

                        {isAdmin && !mp.active && (
                          <button
                            onClick={() => handleStartModpack(mp.id)}
                            disabled={busyId !== null}
                            className="flex items-center gap-1.5 px-3 py-2 rounded-xl bg-emerald/15 hover:bg-emerald/25 border border-emerald/35 text-emerald text-xs font-semibold disabled:opacity-60"
                          >
                            {busyId === `start:${mp.id}` ? (
                              <Loader2 className="w-3.5 h-3.5 animate-spin" />
                            ) : (
                              <Play className="w-3.5 h-3.5" />
                            )}
                            Start Server
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* Worlds & Maps Switcher */}
          <div className="glass-card rounded-3xl p-5 space-y-4">
            <div className="flex items-center gap-2">
              <Map className="w-5 h-5 text-emerald" />
              <div>
                <h3 className="text-sm font-bold text-white">
                  Worlds &amp; Adventure Maps
                </h3>
                <p className="text-[11px] text-slate-400">
                  {isAdmin
                    ? "Switch the active VillageMC server world with your verified Microsoft account."
                    : "Sign in as Domestix or my7angels to unlock world switching."}
                </p>
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-3 max-h-96 overflow-y-auto pr-1">
              {overview.catalog.map((m) => {
                const isActive = overview.active_map_id === m.id;
                return (
                  <div
                    key={m.id}
                    className={`rounded-2xl p-3.5 bg-slate-950/60 border flex items-center justify-between gap-3 ${
                      isActive ? "border-emerald/45" : "border-white/10"
                    }`}
                  >
                    <div className="min-w-0">
                      <p className="text-xs font-bold text-white truncate">
                        {m.name}
                      </p>
                      <p className="text-[11px] text-slate-400 truncate">
                        {m.category} · MC {m.mc_version || "26.3"}
                      </p>
                    </div>

                    {isActive ? (
                      <span className="shrink-0 px-2.5 py-1 rounded-lg bg-emerald/15 text-emerald text-[11px] font-bold">
                        Active
                      </span>
                    ) : isAdmin ? (
                      <button
                        onClick={() => handleSwitchWorld(m.id)}
                        disabled={busyId !== null}
                        className="shrink-0 flex items-center gap-1 px-3 py-1.5 rounded-lg bg-sky/15 hover:bg-sky/25 border border-sky/35 text-sky text-[11px] font-semibold disabled:opacity-50"
                      >
                        {busyId === `map:${m.id}` ? (
                          <Loader2 className="w-3 h-3 animate-spin" />
                        ) : (
                          <Play className="w-3 h-3" />
                        )}
                        Load
                      </button>
                    ) : null}
                  </div>
                );
              })}
            </div>
          </div>
        </>
      )}
    </div>
  );
};
