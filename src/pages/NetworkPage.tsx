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
  Sliders,
  Plus,
  Trash2,
  Save,
  Search,
  ExternalLink,
} from "lucide-react";
import type {
  AccountPublicView,
  CuratedManifest,
  CuratedModEntry,
  ModrinthHit,
  NetworkOverview,
  Profile,
  ProgressEvent,
} from "../types/launcher";
import { api, getModWebUrl } from "../lib/tauri";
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

  // Curated Base Manifest Editor state
  const [manifest, setManifest] = useState<CuratedManifest | null>(null);
  const [savingManifest, setSavingManifest] = useState(false);
  const [modQuery, setModQuery] = useState("");
  const [modKind, setModKind] = useState<"mod" | "shader" | "resourcepack">(
    "mod"
  );
  const [modSource, setModSource] = useState<
    "all" | "modrinth" | "curseforge"
  >("all");
  const [matchMcVersion, setMatchMcVersion] = useState(true);
  const [modHits, setModHits] = useState<ModrinthHit[]>([]);
  const [searchingMods, setSearchingMods] = useState(false);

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
    api.getCuratedManifest().then(setManifest).catch(() => {});
  }, []);

  const handleSearchManifestMod = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!manifest) return;
    setSearchingMods(true);
    try {
      const hits = await api.searchModrinth(
        modQuery,
        modKind,
        modKind === "mod" && matchMcVersion
          ? manifest.minecraft_version
          : undefined,
        modKind === "mod" ? manifest.loader : undefined,
        modSource
      );
      setModHits(hits.slice(0, 10));
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setSearchingMods(false);
    }
  };

  const addEntryToManifest = (hit: ModrinthHit) => {
    if (!manifest) return;
    if (manifest.entries.some((e) => e.project_id === hit.project_id)) {
      onNotify(`'${hit.title}' is already in the Base profile manifest.`, "info");
      return;
    }
    const nextEntry: CuratedModEntry = {
      project_id: hit.project_id,
      slug: hit.slug,
      name: hit.title,
      kind: modKind,
      required: modKind === "mod",
      description: hit.description,
      source: hit.source || "modrinth",
    };
    setManifest({ ...manifest, entries: [...manifest.entries, nextEntry] });
    onNotify(`Added '${hit.title}' — click Save & Publish to push to server.`, "info");
  };

  const removeManifestEntry = (projectId: string) => {
    if (!manifest) return;
    setManifest({
      ...manifest,
      entries: manifest.entries.filter((e) => e.project_id !== projectId),
    });
  };

  const toggleManifestRequired = (projectId: string) => {
    if (!manifest) return;
    setManifest({
      ...manifest,
      entries: manifest.entries.map((e) =>
        e.project_id === projectId ? { ...e, required: !e.required } : e
      ),
    });
  };

  const handleSaveManifest = async () => {
    if (!manifest) return;
    setSavingManifest(true);
    try {
      const saved = await api.saveCuratedManifest(manifest);
      setManifest(saved);
      onNotify(
        "Published updated VillageMC Base manifest to server! Everyone can now click Sync Base Mods.",
        "success"
      );
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setSavingManifest(false);
    }
  };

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

          {/* Base Profile Manifest Editor (Admin Only) */}
          {isAdmin && manifest && (
            <div className="glass-card rounded-3xl p-5 space-y-4 border border-cherry/25">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-2">
                  <Sliders className="w-5 h-5 text-cherry" />
                  <div>
                    <h3 className="text-sm font-bold text-white">
                      Edit Synced Base Profile Manifest
                    </h3>
                    <p className="text-[11px] text-slate-400">
                      Controls what gets synced to every player when they click{" "}
                      <span className="text-emerald font-semibold">
                        Sync Base Mods
                      </span>{" "}
                      ({manifest.source === "remote" ? "Live from Server" : "Bundled Default"}).
                    </p>
                  </div>
                </div>

                <button
                  onClick={handleSaveManifest}
                  disabled={savingManifest}
                  className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110 disabled:opacity-60"
                >
                  {savingManifest ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <Save className="w-3.5 h-3.5" />
                  )}
                  Save &amp; Publish to Server
                </button>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                <div className="space-y-1">
                  <label className="text-[10px] uppercase tracking-wider text-slate-400">
                    MC Version
                  </label>
                  <input
                    type="text"
                    value={manifest.minecraft_version}
                    onChange={(e) =>
                      setManifest({
                        ...manifest,
                        minecraft_version: e.target.value,
                      })
                    }
                    className="w-full px-3 py-1.5 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-white font-mono"
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] uppercase tracking-wider text-slate-400">
                    Loader
                  </label>
                  <select
                    value={manifest.loader}
                    onChange={(e) =>
                      setManifest({ ...manifest, loader: e.target.value })
                    }
                    className="w-full px-3 py-1.5 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-white"
                  >
                    <option value="fabric">fabric</option>
                    <option value="neoforge">neoforge</option>
                    <option value="forge">forge</option>
                  </select>
                </div>
                <div className="space-y-1">
                  <label className="text-[10px] uppercase tracking-wider text-slate-400">
                    Server Address
                  </label>
                  <input
                    type="text"
                    value={manifest.server_address}
                    onChange={(e) =>
                      setManifest({
                        ...manifest,
                        server_address: e.target.value,
                      })
                    }
                    className="w-full px-3 py-1.5 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-white font-mono"
                  />
                </div>
              </div>

              {/* Current Manifest Entries */}
              <div className="divide-y divide-white/5 rounded-2xl bg-slate-950/55 border border-white/10 px-3">
                {manifest.entries.map((entry) => {
                  const entryUrl = getModWebUrl(entry);
                  return (
                    <div
                      key={entry.project_id}
                      className="py-2.5 flex items-center justify-between gap-3"
                    >
                      <button
                        type="button"
                        onClick={() => api.openExternalUrl(entryUrl)}
                        title={`Open ${entry.name} web page`}
                        className="min-w-0 flex-1 text-left group"
                      >
                        <div className="flex items-center gap-2">
                          <span className="text-xs font-bold text-white group-hover:text-sky group-hover:underline truncate">
                            {entry.name}
                          </span>
                          <ExternalLink className="w-3 h-3 text-slate-500 group-hover:text-sky shrink-0 transition" />
                          <span className="px-1.5 py-0.5 rounded bg-white/5 text-[10px] text-sky uppercase">
                            {entry.kind}
                          </span>
                          <span
                            className={`px-1.5 py-0.5 rounded text-[9px] font-bold uppercase ${
                              entry.source === "curseforge" ||
                              /^\d+$/.test(entry.project_id)
                                ? "bg-amber/15 text-amber"
                                : "bg-emerald/15 text-emerald"
                            }`}
                          >
                            {entry.source === "curseforge" ||
                            /^\d+$/.test(entry.project_id)
                              ? "CF"
                              : "MR"}
                          </span>
                          <span className="text-[10px] font-mono text-slate-500">
                            {entry.project_id}
                          </span>
                        </div>
                        <p className="text-[11px] text-slate-400 truncate">
                          {entry.description}
                        </p>
                      </button>
                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          type="button"
                          onClick={() => toggleManifestRequired(entry.project_id)}
                          className={`px-2 py-1 rounded-lg text-[10px] font-semibold border ${
                            entry.required
                              ? "bg-emerald/15 border-emerald/35 text-emerald"
                              : "bg-white/5 border-white/10 text-slate-400"
                          }`}
                        >
                          {entry.required ? "Required" : "Optional"}
                        </button>
                        <button
                          type="button"
                          onClick={() => removeManifestEntry(entry.project_id)}
                          className="p-1.5 rounded-lg text-slate-400 hover:text-rose-400 hover:bg-rose-500/10"
                          title="Remove from Base manifest"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>

              {/* Search Modrinth & CurseForge to add items */}
              <form
                onSubmit={handleSearchManifestMod}
                className="flex flex-wrap gap-2"
              >
                <div className="flex items-center gap-1 p-1 rounded-xl bg-slate-950/80 border border-white/10">
                  {(
                    [
                      ["all", "All"],
                      ["modrinth", "Modrinth"],
                      ["curseforge", "CurseForge"],
                    ] as const
                  ).map(([val, label]) => (
                    <button
                      key={val}
                      type="button"
                      onClick={() => setModSource(val)}
                      className={`px-2 py-1 rounded-lg text-[10px] font-semibold transition ${
                        modSource === val
                          ? val === "curseforge"
                            ? "bg-amber/20 text-amber"
                            : "bg-emerald/20 text-emerald"
                          : "text-slate-400 hover:text-white"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <select
                  value={modKind}
                  onChange={(e) =>
                    setModKind(
                      e.target.value as "mod" | "shader" | "resourcepack"
                    )
                  }
                  className="px-3 py-2 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-white"
                >
                  <option value="mod">Mod</option>
                  <option value="shader">Shader</option>
                  <option value="resourcepack">Resource Pack</option>
                </select>
                <div className="relative flex-1 min-w-[200px]">
                  <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2" />
                  <input
                    type="text"
                    value={modQuery}
                    onChange={(e) => setModQuery(e.target.value)}
                    placeholder="Search or paste a Modrinth / CurseForge URL..."
                    className="w-full pl-9 pr-3 py-2 rounded-xl bg-slate-950/80 border border-white/10 text-xs text-white placeholder:text-slate-500"
                  />
                </div>
                {modKind === "mod" && (
                  <label className="flex items-center gap-1.5 px-2.5 py-2 rounded-xl bg-slate-950/80 border border-white/10 text-[11px] text-slate-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={matchMcVersion}
                      onChange={(e) => setMatchMcVersion(e.target.checked)}
                      className="accent-sky"
                    />
                    <span>{manifest.minecraft_version} only</span>
                  </label>
                )}
                <button
                  type="submit"
                  disabled={searchingMods}
                  className="px-3.5 py-2 rounded-xl bg-sky text-slate-950 text-xs font-bold hover:brightness-110"
                >
                  {searchingMods ? "Searching..." : "Search"}
                </button>
              </form>

              {modHits.length > 0 && (
                <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                  {modHits.map((hit) => {
                    const webUrl = getModWebUrl(hit);
                    return (
                      <div
                        key={`${hit.source || "modrinth"}-${hit.project_id}`}
                        className="rounded-xl bg-slate-950/75 border border-white/10 p-2.5 flex items-center justify-between gap-2"
                      >
                        <button
                          type="button"
                          onClick={() => api.openExternalUrl(webUrl)}
                          title={`Open ${hit.title} on ${
                            hit.source === "curseforge"
                              ? "CurseForge"
                              : "Modrinth"
                          }`}
                          className="min-w-0 flex-1 text-left group"
                        >
                          <div className="flex items-center gap-1.5">
                            <p className="text-xs font-bold text-white group-hover:text-sky group-hover:underline truncate">
                              {hit.title}
                            </p>
                            <ExternalLink className="w-3 h-3 text-slate-500 group-hover:text-sky shrink-0 transition" />
                            <span
                              className={`shrink-0 px-1.5 py-0.5 rounded text-[9px] font-bold uppercase ${
                                hit.source === "curseforge"
                                  ? "bg-amber/15 text-amber"
                                  : "bg-emerald/15 text-emerald"
                              }`}
                            >
                              {hit.source === "curseforge" ? "CF" : "MR"}
                            </span>
                          </div>
                          <p className="text-[10px] text-slate-400 truncate">
                            {hit.description}
                          </p>
                        </button>
                        <button
                          type="button"
                          onClick={() => addEntryToManifest(hit)}
                          className="shrink-0 flex items-center gap-1 px-2.5 py-1 rounded-lg bg-emerald/15 border border-emerald/35 text-emerald text-[11px] font-semibold hover:bg-emerald/25"
                        >
                          <Plus className="w-3 h-3" />
                          Add
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}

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
