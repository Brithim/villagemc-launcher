import React, { useEffect, useState } from "react";
import {
  Search,
  Download,
  Trash2,
  FolderPlus,
  ShieldCheck,
  Sparkles,
  Image,
  Puzzle,
  Loader2,
  Lock,
  ToggleLeft,
  ToggleRight,
  RefreshCw,
  ExternalLink,
} from "lucide-react";
import type {
  InstalledContent,
  ModrinthHit,
  ModUpdateCandidate,
  Profile,
} from "../types/launcher";
import { api, getModWebUrl } from "../lib/tauri";

type ModsTab = "installed" | "browse" | "shaders" | "resourcepacks";

interface ModsPageProps {
  profiles: Profile[];
  activeProfile: Profile | null;
  onSelectProfile: (id: string) => void;
  onSyncBase: () => Promise<void>;
  syncing: boolean;
  onGoToProfiles: () => void;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const ModsPage: React.FC<ModsPageProps> = ({
  profiles,
  activeProfile,
  onSelectProfile,
  onSyncBase,
  syncing,
  onGoToProfiles,
  onNotify,
}) => {
  const [tab, setTab] = useState<ModsTab>("installed");
  const [items, setItems] = useState<InstalledContent[]>([]);
  const [query, setQuery] = useState("");
  const [sourceFilter, setSourceFilter] = useState<
    "all" | "modrinth" | "curseforge"
  >("all");
  const [matchMcVersion, setMatchMcVersion] = useState(true);
  const [results, setResults] = useState<ModrinthHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [installingId, setInstallingId] = useState<string | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [availableUpdates, setAvailableUpdates] = useState<ModUpdateCandidate[]>([]);
  const [applyingUpdates, setApplyingUpdates] = useState(false);

  const activeCategory =
    tab === "shaders"
      ? "shaderpacks"
      : tab === "resourcepacks"
      ? "resourcepacks"
      : "mods";

  const refreshInstalled = async () => {
    if (!activeProfile) return;
    try {
      const list = await api.listInstalledContent(
        activeProfile.id,
        activeCategory
      );
      setItems(list);
    } catch (err) {
      onNotify(String(err), "error");
    }
  };

  useEffect(() => {
    refreshInstalled();
  }, [activeProfile?.id, activeCategory]);

  const handleToggle = async (fileName: string) => {
    if (!activeProfile) return;
    try {
      await api.toggleContent(activeProfile.id, activeCategory, fileName);
      await refreshInstalled();
    } catch (err) {
      onNotify(String(err), "error");
    }
  };

  const handleDelete = async (fileName: string) => {
    if (!activeProfile) return;
    try {
      await api.deleteContent(activeProfile.id, activeCategory, fileName);
      await refreshInstalled();
      onNotify(`Removed ${fileName}.`, "info");
    } catch (err) {
      onNotify(String(err), "error");
    }
  };

  const handleImportLocal = async (directory: boolean) => {
    if (!activeProfile) return;
    const picked = await api.pickFiles({
      title: directory
        ? `Select folder to import into ${activeCategory}`
        : `Select files to import into ${activeCategory}`,
      directory,
      multiple: !directory,
      filters: directory
        ? undefined
        : [
            {
              name: activeCategory === "mods" ? "Mod JARs" : "Pack ZIPs",
              extensions: activeCategory === "mods" ? ["jar"] : ["zip"],
            },
          ],
    });
    if (picked.length === 0) return;

    try {
      const count = await api.importLocalFiles(
        activeProfile.id,
        activeCategory,
        picked
      );
      await refreshInstalled();
      onNotify(`Imported ${count} file(s) into ${activeProfile.name}!`, "success");
    } catch (err) {
      onNotify(String(err), "error");
    }
  };

  const handleSearch = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    setSearching(true);
    try {
      const projectType =
        tab === "shaders"
          ? "shader"
          : tab === "resourcepacks"
          ? "resourcepack"
          : "mod";
      const hits = await api.searchModrinth(
        query,
        projectType,
        projectType === "mod" && matchMcVersion
          ? activeProfile.minecraft_version
          : undefined,
        projectType === "mod" ? activeProfile.loader : undefined,
        sourceFilter
      );
      setResults(hits);
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setSearching(false);
    }
  };

  const handleInstall = async (hit: ModrinthHit) => {
    if (!activeProfile) return;
    setInstallingId(hit.project_id);
    try {
      const projectType =
        tab === "shaders"
          ? "shader"
          : tab === "resourcepacks"
          ? "resourcepack"
          : "mod";
      const installed = await api.installModrinthProject(
        activeProfile.id,
        hit.project_id,
        projectType,
        hit.source
      );
      await refreshInstalled();
      onNotify(
        `Installed ${hit.title} (${installed.length} file${
          installed.length === 1 ? "" : "s"
        } incl. deps)!`,
        "success"
      );
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setInstallingId(null);
    }
  };

  const handleCheckUpdates = async () => {
    if (!activeProfile) return;
    setCheckingUpdates(true);
    try {
      const updates = await api.checkModUpdates(activeProfile.id);
      setAvailableUpdates(updates);
      if (updates.length === 0) {
        onNotify("All Modrinth mods in this profile are up to date!", "success");
      } else {
        onNotify(`Found ${updates.length} mod update(s) available!`, "info");
      }
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setCheckingUpdates(false);
    }
  };

  const handleApplyUpdates = async () => {
    if (!activeProfile || availableUpdates.length === 0) return;
    setApplyingUpdates(true);
    try {
      const count = await api.applyModUpdates(
        activeProfile.id,
        availableUpdates
      );
      setAvailableUpdates([]);
      await refreshInstalled();
      onNotify(`Updated ${count} mod(s)!`, "success");
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setApplyingUpdates(false);
    }
  };

  const modsLocked = Boolean(activeProfile?.is_base && activeCategory === "mods");

  return (
    <div className="space-y-5 max-w-4xl mx-auto">
      {/* Header + Profile Switcher */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-bold text-white">
            Mods, Shaders &amp; Resource Packs
          </h2>
          <p className="text-xs text-slate-400 mt-0.5">
            Browse Modrinth with auto-dependency resolution or import local
            files/folders.
          </p>
        </div>

        <select
          value={activeProfile?.id || ""}
          onChange={(e) => onSelectProfile(e.target.value)}
          className="px-3.5 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white focus:outline-none focus:border-cherry/50"
        >
          {profiles.map((p) => (
            <option key={p.id} value={p.id}>
              {p.is_base ? "🌸 " : "📦 "}
              {p.name} ({p.minecraft_version} · {p.loader})
            </option>
          ))}
        </select>
      </div>

      {/* Base Profile Lock Notice */}
      {modsLocked && (
        <div className="glass-card rounded-2xl p-4 border border-cherry/30 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <Lock className="w-5 h-5 text-cherry shrink-0" />
            <div>
              <p className="text-xs font-bold text-white">
                VillageMC Base Profile Mods Are Curated &amp; Locked
              </p>
              <p className="text-[11px] text-slate-400">
                Use 1-Click Sync to update Sodium, Lithium &amp; Iris — or
                create a Custom Profile to add your own Modrinth/folder mods.
                (Shaders &amp; Resource Packs can always be added!)
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={onSyncBase}
              disabled={syncing}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-emerald/15 border border-emerald/35 text-emerald text-xs font-semibold hover:bg-emerald/25"
            >
              {syncing ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <ShieldCheck className="w-3.5 h-3.5" />
              )}
              Sync Base
            </button>
            <button
              onClick={onGoToProfiles}
              className="px-3 py-1.5 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110"
            >
              Create Custom Profile
            </button>
          </div>
        </div>
      )}

      {/* Sub-navigation Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 p-1 rounded-2xl bg-slate-950/70 border border-white/10">
          {(
            [
              ["installed", "Installed Mods", Puzzle],
              ["browse", "Modrinth Mods", Search],
              ["shaders", "Shaders", Sparkles],
              ["resourcepacks", "Resource Packs", Image],
            ] as const
          ).map(([id, label, Icon]) => (
            <button
              key={id}
              onClick={() => {
                setTab(id);
                setResults([]);
              }}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold transition ${
                tab === id
                  ? "bg-cherry/20 text-cherry border border-cherry/30"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              {label}
            </button>
          ))}
        </div>

        {!modsLocked && tab !== "browse" && (
          <div className="flex items-center gap-2">
            {activeCategory === "mods" && (
              <button
                onClick={
                  availableUpdates.length > 0
                    ? handleApplyUpdates
                    : handleCheckUpdates
                }
                disabled={checkingUpdates || applyingUpdates}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-emerald/15 hover:bg-emerald/25 border border-emerald/35 text-xs font-semibold text-emerald"
              >
                {checkingUpdates || applyingUpdates ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="w-3.5 h-3.5" />
                )}
                {availableUpdates.length > 0
                  ? `Update ${availableUpdates.length} Mod(s)`
                  : "Check Updates"}
              </button>
            )}
            <button
              onClick={() => handleImportLocal(false)}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs text-slate-200"
            >
              <FolderPlus className="w-3.5 h-3.5 text-sky" />
              Import File(s)
            </button>
            <button
              onClick={() => handleImportLocal(true)}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs text-slate-200"
            >
              <FolderPlus className="w-3.5 h-3.5 text-amber" />
              Import Folder
            </button>
          </div>
        )}
      </div>

      {/* Modrinth Search Bar (for browse / shaders / resourcepacks) */}
      {tab === "shaders" && (
        <div className="glass-card rounded-2xl p-4 space-y-2.5 border border-cherry/20">
          <p className="text-[11px] font-bold uppercase tracking-wider text-cherry">
            Cozy Shader Presets (1-Click Install)
          </p>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
            {[
              {
                id: "HVnmMxH1",
                name: "Complementary Reimagined",
                note: "Vanilla-faithful cozy lighting",
              },
              {
                id: "Q1vvjJYV",
                name: "BSL Shaders",
                note: "Warm dreamy atmosphere",
              },
              {
                id: "izsIPI7a",
                name: "MakeUp - Ultra Fast",
                note: "High-FPS lightweight shaders",
              },
            ].map((preset) => (
              <button
                key={preset.id}
                onClick={() =>
                  handleInstall({
                    project_id: preset.id,
                    slug: preset.id,
                    title: preset.name,
                    description: preset.note,
                    downloads: 0,
                    project_type: "shader",
                    author: "Curated",
                  })
                }
                disabled={installingId === preset.id}
                className="rounded-xl bg-slate-950/65 hover:bg-cherry/10 border border-white/10 hover:border-cherry/35 p-3 text-left transition flex items-center justify-between gap-2"
              >
                <div className="min-w-0">
                  <p className="text-xs font-bold text-white truncate">
                    {preset.name}
                  </p>
                  <p className="text-[10px] text-slate-400 truncate">
                    {preset.note}
                  </p>
                </div>
                {installingId === preset.id ? (
                  <Loader2 className="w-4 h-4 animate-spin text-cherry shrink-0" />
                ) : (
                  <Download className="w-4 h-4 text-cherry shrink-0" />
                )}
              </button>
            ))}
          </div>
        </div>
      )}

      {tab !== "installed" && (
        <form onSubmit={handleSearch} className="flex flex-wrap gap-2">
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
                onClick={() => setSourceFilter(val)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold transition ${
                  sourceFilter === val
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
          <div className="relative flex-1 min-w-[200px]">
            <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={`Search or paste a Modrinth / CurseForge URL...`}
              className="w-full pl-10 pr-4 py-2.5 rounded-xl bg-slate-950/75 border border-white/10 text-xs text-white placeholder:text-slate-500 focus:outline-none focus:border-cherry/50"
            />
          </div>
          {tab === "browse" && (
            <label className="flex items-center gap-1.5 px-3 py-2 rounded-xl bg-slate-950/75 border border-white/10 text-[11px] text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={matchMcVersion}
                onChange={(e) => setMatchMcVersion(e.target.checked)}
                className="accent-cherry"
              />
              <span>{activeProfile?.minecraft_version || "26.4.1"} only</span>
            </label>
          )}
          <button
            type="submit"
            disabled={searching}
            className="px-4 py-2.5 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110 transition"
          >
            {searching ? "Searching..." : "Search"}
          </button>
        </form>
      )}

      {/* Search Results */}
      {tab !== "installed" && results.length > 0 && (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {results.map((hit) => {
            const webUrl = getModWebUrl(hit);
            return (
              <div
                key={`${hit.source || "modrinth"}-${hit.project_id}`}
                className="glass-card rounded-2xl p-3.5 flex items-center justify-between gap-3"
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
                      <Puzzle className="w-5 h-5 text-slate-500" />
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
                  onClick={() => handleInstall(hit)}
                  disabled={installingId === hit.project_id || modsLocked}
                  className="shrink-0 flex items-center gap-1 px-3 py-1.5 rounded-lg bg-emerald/15 border border-emerald/35 text-emerald text-[11px] font-semibold hover:bg-emerald/25 disabled:opacity-50"
                >
                  {installingId === hit.project_id ? (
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

      {/* Installed Content List */}
      {tab !== "browse" && (
        <div className="glass-card rounded-3xl p-4 space-y-2">
          <div className="flex items-center justify-between px-1 pb-1">
            <h3 className="text-xs font-bold uppercase tracking-wider text-slate-400">
              Installed {activeCategory} ({items.length})
            </h3>
          </div>

          {items.length === 0 ? (
            <p className="text-xs text-slate-500 px-1 py-4">
              No files in <code className="text-slate-300">{activeCategory}/</code>{" "}
              yet.{" "}
              {activeProfile?.is_base && activeCategory === "mods"
                ? "Click Sync Base to download VillageMC's curated performance + Iris pack."
                : "Search Modrinth above or import files from your computer."}
            </p>
          ) : (
            <div className="divide-y divide-white/5">
              {items.map((item) => (
                <div
                  key={item.file_name}
                  className="py-2.5 px-1 flex items-center justify-between gap-3"
                >
                  <div className="min-w-0">
                    <p
                      className={`text-xs font-mono truncate ${
                        item.enabled
                          ? "text-slate-100"
                          : "text-slate-500 line-through"
                      }`}
                    >
                      {item.file_name}
                    </p>
                    <p className="text-[10px] text-slate-500">
                      {(item.size_bytes / 1024).toFixed(1)} KB
                    </p>
                  </div>

                  {!modsLocked && (
                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        onClick={() => handleToggle(item.file_name)}
                        className="p-1.5 rounded-lg hover:bg-white/10 text-slate-300"
                        title={item.enabled ? "Disable" : "Enable"}
                      >
                        {item.enabled ? (
                          <ToggleRight className="w-5 h-5 text-emerald" />
                        ) : (
                          <ToggleLeft className="w-5 h-5 text-slate-500" />
                        )}
                      </button>
                      <button
                        onClick={() => handleDelete(item.file_name)}
                        className="p-1.5 rounded-lg text-slate-400 hover:text-rose-400 hover:bg-rose-500/10"
                        title="Delete"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
