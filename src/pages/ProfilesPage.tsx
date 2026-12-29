import React, { useState } from "react";
import {
  Plus,
  Trash2,
  FolderOpen,
  Package,
  Upload,
  Search,
  Download,
  Loader2,
  Lock,
  CheckCircle2,
  ExternalLink,
} from "lucide-react";
import type { ModLoader, ModrinthHit, Profile } from "../types/launcher";
import { api, getModWebUrl } from "../lib/tauri";

interface ProfilesPageProps {
  profiles: Profile[];
  activeProfileId: string;
  onSelectProfile: (id: string) => void;
  onRefreshProfiles: () => Promise<void>;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const ProfilesPage: React.FC<ProfilesPageProps> = ({
  profiles,
  activeProfileId,
  onSelectProfile,
  onRefreshProfiles,
  onNotify,
}) => {
  const [showCreate, setShowCreate] = useState(false);
  const [name, setName] = useState("");
  const [mcVersion, setMcVersion] = useState("26.4.1");
  const [loader, setLoader] = useState<ModLoader>("fabric");
  const [cloneFromBase, setCloneFromBase] = useState(true);
  const [quickPlay, setQuickPlay] = useState("play.villagemc.xyz");
  const [creating, setCreating] = useState(false);

  // Modpack Loader state
  const [importingArchive, setImportingArchive] = useState(false);
  const [packQuery, setPackQuery] = useState("");
  const [packSource, setPackSource] = useState<
    "all" | "modrinth" | "curseforge"
  >("all");
  const [packResults, setPackResults] = useState<ModrinthHit[]>([]);
  const [searchingPacks, setSearchingPacks] = useState(false);
  const [installingPackId, setInstallingPackId] = useState<string | null>(null);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    setCreating(true);
    try {
      const created = await api.createProfile({
        name: name.trim(),
        minecraft_version: mcVersion.trim() || "26.3",
        loader,
        clone_from_base: cloneFromBase,
        quick_play_server: quickPlay.trim() || null,
        description: cloneFromBase
          ? "Custom profile cloned from VillageMC Cozy Base — ready for your own Modrinth or local mods."
          : `Custom ${loader} ${mcVersion} profile.`,
      });
      await onRefreshProfiles();
      onSelectProfile(created.id);
      setShowCreate(false);
      setName("");
      onNotify(`Created profile '${created.name}'!`, "success");
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setCreating(false);
    }
  };

  const handleDelete = async (profile: Profile) => {
    try {
      await api.deleteProfile(profile.id);
      await onRefreshProfiles();
      onNotify(`Deleted profile '${profile.name}'.`, "info");
    } catch (err) {
      onNotify(String(err), "error");
    }
  };

  const handleImportArchive = async () => {
    const files = await api.pickFiles({
      title: "Select Modrinth (.mrpack) or CurseForge (.zip) Modpack",
      multiple: false,
      filters: [{ name: "Modpack Archives", extensions: ["mrpack", "zip"] }],
    });
    if (files.length === 0) return;

    setImportingArchive(true);
    try {
      const report = await api.importModpackArchive(files[0]);
      await onRefreshProfiles();
      onSelectProfile(report.profile.id);
      if (report.manual_downloads.length > 0) {
        onNotify(
          `Imported '${report.profile.name}' (${report.files_downloaded} downloaded, ${report.manual_downloads.length} need manual CurseForge download or API key).`,
          "info"
        );
      } else {
        onNotify(
          `Imported modpack '${report.profile.name}' (${report.files_downloaded} files)!`,
          "success"
        );
      }
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setImportingArchive(false);
    }
  };

  const searchModpacks = async (e: React.FormEvent) => {
    e.preventDefault();
    setSearchingPacks(true);
    try {
      const hits = await api.searchModrinth(
        packQuery,
        "modpack",
        undefined,
        undefined,
        packSource
      );
      setPackResults(hits);
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setSearchingPacks(false);
    }
  };

  const installPack = async (hit: ModrinthHit) => {
    setInstallingPackId(hit.project_id);
    try {
      const report = await api.installModrinthModpack(
        hit.project_id,
        hit.source
      );
      await onRefreshProfiles();
      onSelectProfile(report.profile.id);
      onNotify(
        `Installed modpack '${report.profile.name}' (${report.files_downloaded} files)!`,
        "success"
      );
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setInstallingPackId(null);
    }
  };

  return (
    <div className="space-y-6 max-w-4xl mx-auto">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-bold text-white">
            Profiles &amp; Modpack Loader
          </h2>
          <p className="text-xs text-slate-400 mt-0.5">
            Keep the VillageMC Base profile clean, create custom profiles for
            your own mods, or import full modpacks.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            onClick={handleImportArchive}
            disabled={importingArchive}
            className="flex items-center gap-2 px-3.5 py-2 rounded-xl bg-sky/15 border border-sky/35 text-sky text-xs font-semibold hover:bg-sky/25 transition"
          >
            {importingArchive ? (
              <Loader2 className="w-4 h-4 animate-spin" />
            ) : (
              <Upload className="w-4 h-4" />
            )}
            Import .mrpack / CurseForge .zip
          </button>

          <button
            onClick={() => setShowCreate(true)}
            className="flex items-center gap-2 px-3.5 py-2 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110 transition"
          >
            <Plus className="w-4 h-4" />
            New Custom Profile
          </button>
        </div>
      </div>

      {/* Profiles Poster Grid */}
      <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-4">
        {profiles.map((p) => {
          const isActive = p.id === activeProfileId;
          const lower = `${p.id} ${p.name} ${p.source}`.toLowerCase();
          const art =
            lower.includes("vault") ||
            p.loader === "forge" ||
            p.loader === "neoforge"
              ? "/art/vault-poster.jpg"
              : "/art/cozy-hero.jpg";

          return (
            <div
              key={p.id}
              onClick={() => onSelectProfile(p.id)}
              className={`poster-card group relative aspect-[3/4] rounded-2xl overflow-hidden cursor-pointer border ${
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
              <div className="absolute inset-0 bg-gradient-to-t from-[#090c12] via-[#090c12]/50 to-transparent" />

              <div className="relative z-10 h-full p-3.5 flex flex-col justify-between">
                <div className="flex items-start justify-between gap-1">
                  {p.is_base ? (
                    <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-cherry/20 backdrop-blur-md text-cherry text-[10px] font-bold border border-cherry/40">
                      <Lock className="w-2.5 h-2.5" />
                      Base
                    </span>
                  ) : (
                    <span className="px-2 py-0.5 rounded-full bg-slate-950/75 backdrop-blur-md text-sky text-[10px] font-semibold capitalize border border-white/15">
                      {p.loader}
                    </span>
                  )}

                  <div
                    className="flex items-center gap-1"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <button
                      onClick={async () => {
                        await api.openInstanceFolder(p.id);
                      }}
                      className="p-1.5 rounded-lg bg-slate-950/70 text-slate-300 hover:text-white hover:bg-slate-900"
                      title="Open instance folder"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                    </button>
                    {!p.is_base && (
                      <button
                        onClick={() => handleDelete(p)}
                        className="p-1.5 rounded-lg bg-slate-950/70 text-slate-300 hover:text-rose-400 hover:bg-rose-950/80"
                        title="Delete profile"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    )}
                  </div>
                </div>

                <div className="space-y-1.5">
                  <div className="flex items-center gap-1.5">
                    <h3 className="font-display text-sm font-bold text-white leading-tight line-clamp-2">
                      {p.name}
                    </h3>
                    {isActive && (
                      <CheckCircle2 className="w-4 h-4 text-emerald shrink-0" />
                    )}
                  </div>
                  <div className="flex flex-wrap items-center gap-1 text-[10px] font-mono">
                    <span className="px-1.5 py-0.5 rounded bg-white/10 text-slate-200">
                      MC {p.minecraft_version}
                    </span>
                    <span className="px-1.5 py-0.5 rounded bg-white/10 text-amber">
                      Java {p.java_major}
                    </span>
                  </div>
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {/* Unified Modrinth & CurseForge Modpack Browser */}
      <div className="glass-card rounded-3xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Package className="w-5 h-5 text-sky" />
            <div>
              <h3 className="text-sm font-bold text-white">
                Modrinth &amp; CurseForge Modpack Browser
              </h3>
              <p className="text-[11px] text-slate-400">
                Search and install complete Fabric, NeoForge, or Forge modpacks
                as isolated profiles.
              </p>
            </div>
          </div>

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
                onClick={() => setPackSource(val)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold transition ${
                  packSource === val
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
        </div>

        <form onSubmit={searchModpacks} className="flex gap-2">
          <div className="relative flex-1">
            <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={packQuery}
              onChange={(e) => setPackQuery(e.target.value)}
              placeholder="Search modpacks or paste a Modrinth / CurseForge URL..."
              className="w-full pl-10 pr-4 py-2.5 rounded-xl bg-slate-950/75 border border-white/10 text-xs text-white placeholder:text-slate-500 focus:outline-none focus:border-sky/50"
            />
          </div>
          <button
            type="submit"
            disabled={searchingPacks}
            className="px-4 py-2.5 rounded-xl bg-sky text-slate-950 text-xs font-bold hover:brightness-110 transition"
          >
            {searchingPacks ? "Searching..." : "Search Packs"}
          </button>
        </form>

        {packResults.length > 0 && (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3 max-h-80 overflow-y-auto pr-1">
            {packResults.map((hit) => {
              const webUrl = getModWebUrl(hit);
              return (
                <div
                  key={`${hit.source || "modrinth"}-${hit.project_id}`}
                  className="rounded-2xl bg-slate-950/60 border border-white/10 p-3 flex items-center justify-between gap-3"
                >
                  <button
                    type="button"
                    onClick={() => api.openExternalUrl(webUrl)}
                    title={`Open ${hit.title} on ${
                      hit.source === "curseforge" ? "CurseForge" : "Modrinth"
                    }`}
                    className="flex items-center gap-3 min-w-0 flex-1 text-left group"
                  >
                    {hit.icon_url ? (
                      <img
                        src={hit.icon_url}
                        alt={hit.title}
                        className="w-10 h-10 rounded-xl object-cover shrink-0 bg-slate-800 group-hover:ring-2 group-hover:ring-sky/50 transition"
                      />
                    ) : (
                      <div className="w-10 h-10 rounded-xl bg-slate-800 flex items-center justify-center shrink-0">
                        <Package className="w-5 h-5 text-slate-500" />
                      </div>
                    )}
                    <div className="min-w-0">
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
                      <p className="text-[11px] text-slate-400 truncate">
                        {hit.description}
                      </p>
                    </div>
                  </button>
                  <button
                    onClick={() => installPack(hit)}
                    disabled={installingPackId === hit.project_id}
                    className="shrink-0 flex items-center gap-1 px-3 py-1.5 rounded-lg bg-emerald/15 border border-emerald/35 text-emerald text-[11px] font-semibold hover:bg-emerald/25 transition"
                  >
                    {installingPackId === hit.project_id ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : (
                      <Download className="w-3.5 h-3.5" />
                    )}
                    Install
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Create Custom Profile Modal */}
      {showCreate && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
          <form
            onSubmit={handleCreate}
            className="glass-card rounded-3xl max-w-md w-full p-6 space-y-4 border border-cherry/30"
          >
            <h3 className="text-lg font-bold text-white">
              Create Custom Profile
            </h3>

            <div className="space-y-1.5">
              <label className="text-xs font-medium text-slate-300">
                Profile Name
              </label>
              <input
                required
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. Cozy + MiniHUD & Zoomify"
                className="w-full px-3.5 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-sm text-white focus:outline-none focus:border-cherry/50"
              />
            </div>

            <label className="flex items-center gap-2.5 p-3 rounded-xl bg-white/5 border border-white/10 cursor-pointer">
              <input
                type="checkbox"
                checked={cloneFromBase}
                onChange={(e) => setCloneFromBase(e.target.checked)}
                className="accent-cherry"
              />
              <div>
                <p className="text-xs font-semibold text-white">
                  Clone from VillageMC Cozy Base (26.4.1 + Fabric + Iris)
                </p>
                <p className="text-[11px] text-slate-400">
                  Copies performance mods &amp; shaders so you can add your own
                  mods on top.
                </p>
              </div>
            </label>

            {!cloneFromBase && (
              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-1">
                  <label className="text-xs text-slate-300">MC Version</label>
                  <input
                    type="text"
                    value={mcVersion}
                    onChange={(e) => setMcVersion(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-xs text-slate-300">Mod Loader</label>
                  <select
                    value={loader}
                    onChange={(e) => setLoader(e.target.value as ModLoader)}
                    className="w-full px-3 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white"
                  >
                    <option value="fabric">Fabric</option>
                    <option value="neoforge">NeoForge</option>
                    <option value="forge">Forge</option>
                    <option value="vanilla">Vanilla</option>
                  </select>
                </div>
              </div>
            )}

            <div className="space-y-1">
              <label className="text-xs text-slate-300">
                Auto-Join Server (optional)
              </label>
              <input
                type="text"
                value={quickPlay}
                onChange={(e) => setQuickPlay(e.target.value)}
                placeholder="play.villagemc.xyz"
                className="w-full px-3 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
              />
            </div>

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setShowCreate(false)}
                className="px-4 py-2 rounded-xl text-xs font-semibold text-slate-300 hover:bg-white/10"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={creating}
                className="px-4 py-2 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110"
              >
                {creating ? "Creating..." : "Create Profile"}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};
