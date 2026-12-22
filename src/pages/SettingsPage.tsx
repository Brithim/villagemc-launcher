import React, { useEffect, useState } from "react";
import {
  Save,
  Cpu,
  KeyRound,
  RefreshCw,
  Monitor,
  CheckCircle2,
  DownloadCloud,
  Loader2,
} from "lucide-react";
import { check as checkUpdate } from "@tauri-apps/plugin-updater";
import type { AppSettings, JavaRuntimeStatus } from "../types/launcher";
import { api, isTauriEnv } from "../lib/tauri";

interface SettingsPageProps {
  settings: AppSettings;
  onSaveSettings: (next: AppSettings) => Promise<void>;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const SettingsPage: React.FC<SettingsPageProps> = ({
  settings,
  onSaveSettings,
  onNotify,
}) => {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [javaStatuses, setJavaStatuses] = useState<JavaRuntimeStatus[]>([]);
  const [checkingUpdate, setCheckingUpdate] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    Promise.all([
      api.getJavaStatus(25),
      api.getJavaStatus(21),
      api.getJavaStatus(17),
    ]).then(setJavaStatuses);
  }, []);

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSaveSettings(draft);
      onNotify("Settings saved!", "success");
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setSaving(false);
    }
  };

  const handleCheckUpdate = async () => {
    if (!isTauriEnv()) {
      onNotify("Auto-updater runs inside the desktop Tauri app.", "info");
      return;
    }
    setCheckingUpdate(true);
    try {
      const update = await checkUpdate();
      if (update) {
        onNotify(
          `Update v${update.version} available! Downloading and installing...`,
          "info"
        );
        await update.downloadAndInstall();
        onNotify("Update installed! Restart the launcher to apply.", "success");
      } else {
        onNotify("You are already on the latest VillageMC Launcher!", "success");
      }
    } catch (err) {
      onNotify(`Update check skipped: ${String(err)}`, "info");
    } finally {
      setCheckingUpdate(false);
    }
  };

  return (
    <form onSubmit={handleSave} className="space-y-5 max-w-3xl mx-auto">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xl font-bold text-white">Launcher Settings</h2>
          <p className="text-xs text-slate-400 mt-0.5">
            Memory, JVM flags, display, Java runtimes, and authentication keys.
          </p>
        </div>

        <button
          type="submit"
          disabled={saving}
          className="flex items-center gap-2 px-4 py-2 rounded-xl bg-cherry text-slate-950 text-xs font-bold hover:brightness-110 transition"
        >
          <Save className="w-4 h-4" />
          {saving ? "Saving..." : "Save Changes"}
        </button>
      </div>

      {/* Memory & JVM */}
      <div className="glass-card rounded-3xl p-5 space-y-4">
        <div className="flex items-center gap-2 text-sm font-bold text-white">
          <Cpu className="w-4 h-4 text-amber" />
          <span>Memory &amp; JVM Performance</span>
        </div>

        <div className="space-y-2">
          <div className="flex justify-between text-xs">
            <span className="text-slate-300">Allocated RAM</span>
            <span className="font-mono font-bold text-cherry">
              {(draft.ram_mb / 1024).toFixed(1)} GB ({draft.ram_mb} MB)
            </span>
          </div>
          <input
            type="range"
            min={2048}
            max={16384}
            step={512}
            value={draft.ram_mb}
            onChange={(e) =>
              setDraft({ ...draft, ram_mb: Number(e.target.value) })
            }
            className="w-full accent-cherry"
          />
          <div className="flex justify-between text-[10px] text-slate-500 font-mono">
            <span>2 GB</span>
            <span>6 GB (Recommended)</span>
            <span>16 GB</span>
          </div>
        </div>

        <label className="flex items-center gap-3 cursor-pointer">
          <input
            type="checkbox"
            checked={draft.use_zgc}
            onChange={(e) => setDraft({ ...draft, use_zgc: e.target.checked })}
            className="accent-emerald"
          />
          <div>
            <p className="text-xs font-semibold text-white">
              Enable Generational ZGC (<code>-XX:+UseZGC</code>)
            </p>
            <p className="text-[11px] text-slate-400">
              Eliminates garbage-collection stutter on Java 25 &amp; 21.
            </p>
          </div>
        </label>
      </div>

      {/* Display & Server */}
      <div className="glass-card rounded-3xl p-5 space-y-4">
        <div className="flex items-center gap-2 text-sm font-bold text-white">
          <Monitor className="w-4 h-4 text-sky" />
          <span>Display &amp; Default Server</span>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <div className="space-y-1">
            <label className="text-xs text-slate-400">Window Width</label>
            <input
              type="number"
              value={draft.width}
              onChange={(e) =>
                setDraft({ ...draft, width: Number(e.target.value) || 1280 })
              }
              className="w-full px-3 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
            />
          </div>
          <div className="space-y-1">
            <label className="text-xs text-slate-400">Window Height</label>
            <input
              type="number"
              value={draft.height}
              onChange={(e) =>
                setDraft({ ...draft, height: Number(e.target.value) || 720 })
              }
              className="w-full px-3 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
            />
          </div>
          <div className="space-y-1">
            <label className="text-xs text-slate-400">Auto-Join Server</label>
            <input
              type="text"
              value={draft.auto_join_server}
              onChange={(e) =>
                setDraft({ ...draft, auto_join_server: e.target.value })
              }
              className="w-full px-3 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
            />
          </div>
        </div>

        <div className="flex flex-wrap gap-5">
          <label className="flex items-center gap-2.5 cursor-pointer text-xs text-slate-200">
            <input
              type="checkbox"
              checked={draft.fullscreen}
              onChange={(e) =>
                setDraft({ ...draft, fullscreen: e.target.checked })
              }
              className="accent-cherry"
            />
            Launch Minecraft in Fullscreen
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer text-xs text-slate-200">
            <input
              type="checkbox"
              checked={draft.auto_join_enabled}
              onChange={(e) =>
                setDraft({ ...draft, auto_join_enabled: e.target.checked })
              }
              className="accent-emerald"
            />
            Auto-Join Server on Launch
          </label>
        </div>
      </div>

      {/* Managed Java Runtimes */}
      <div className="glass-card rounded-3xl p-5 space-y-3">
        <div className="flex items-center gap-2 text-sm font-bold text-white">
          <DownloadCloud className="w-4 h-4 text-emerald" />
          <span>Auto-Managed Temurin Java Runtimes</span>
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
          {javaStatuses.map((rt) => (
            <div
              key={rt.major}
              className="rounded-2xl bg-slate-950/65 border border-white/10 p-3 flex items-center justify-between"
            >
              <div>
                <p className="text-xs font-bold text-white">
                  Temurin Java {rt.major}
                </p>
                <p className="text-[10px] text-slate-400">
                  {rt.installed ? "Ready locally" : "Auto-downloads on launch"}
                </p>
              </div>
              {rt.installed && (
                <CheckCircle2 className="w-4 h-4 text-emerald shrink-0" />
              )}
            </div>
          ))}
        </div>
      </div>

      {/* Authentication & API Keys */}
      <div className="glass-card rounded-3xl p-5 space-y-4">
        <div className="flex items-center gap-2 text-sm font-bold text-white">
          <KeyRound className="w-4 h-4 text-cherry" />
          <span>Authentication &amp; API Keys</span>
        </div>

        <div className="space-y-1.5">
          <label className="text-xs font-medium text-slate-300">
            Microsoft Azure App Client ID (Public Device Code Flow)
          </label>
          <input
            type="text"
            value={draft.ms_client_id}
            onChange={(e) =>
              setDraft({ ...draft, ms_client_id: e.target.value })
            }
            placeholder="00000000-0000-0000-0000-000000000000"
            className="w-full px-3.5 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
          />
          <p className="text-[11px] text-slate-400">
            Free 2-minute setup in Azure Portal → App Registrations (enable
            &ldquo;Allow public client flows&rdquo;). Can also be baked into CI
            builds via <code>VILLAGEMC_MS_CLIENT_ID</code>.
          </p>
        </div>

        <div className="space-y-1.5">
          <label className="text-xs font-medium text-slate-300">
            CurseForge API Key (Optional — for automatic .zip modpack downloads)
          </label>
          <input
            type="password"
            value={draft.curseforge_api_key}
            onChange={(e) =>
              setDraft({ ...draft, curseforge_api_key: e.target.value })
            }
            placeholder="Optional — leave blank to use manual fallback links"
            className="w-full px-3.5 py-2 rounded-xl bg-slate-950/80 border border-white/15 text-xs text-white font-mono"
          />
        </div>
      </div>

      {/* Updates */}
      <div className="glass-card rounded-3xl p-4 flex items-center justify-between">
        <div>
          <p className="text-xs font-bold text-white">
            VillageMC Launcher v0.2.1
          </p>
          <p className="text-[11px] text-slate-400">
            Checks GitHub Releases for Windows &amp; Linux updates.
          </p>
        </div>
        <button
          type="button"
          onClick={handleCheckUpdate}
          disabled={checkingUpdate}
          className="flex items-center gap-2 px-3.5 py-2 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-semibold text-white transition"
        >
          {checkingUpdate ? (
            <Loader2 className="w-4 h-4 animate-spin text-sky" />
          ) : (
            <RefreshCw className="w-4 h-4 text-sky" />
          )}
          Check for Updates
        </button>
      </div>
    </form>
  );
};
