import React from "react";
import {
  Play,
  Globe,
  Layers,
  Puzzle,
  Settings,
  Terminal,
  Sparkles,
} from "lucide-react";
import type { AccountPublicView } from "../types/launcher";
import { AccountPill } from "./AccountPill";

export type NavTab = "play" | "network" | "profiles" | "mods" | "settings";

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  account: AccountPublicView | null;
  onAccountChange: (account: AccountPublicView | null) => void;
  onOpenLogs: () => void;
  logCount: number;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

const NAV_ITEMS: { id: NavTab; label: string; icon: React.ReactNode }[] = [
  { id: "play", label: "Play", icon: <Play className="w-4 h-4" /> },
  {
    id: "network",
    label: "VillageMC Network",
    icon: <Globe className="w-4 h-4" />,
  },
  {
    id: "profiles",
    label: "Profiles & Packs",
    icon: <Layers className="w-4 h-4" />,
  },
  { id: "mods", label: "Mods & Shaders", icon: <Puzzle className="w-4 h-4" /> },
  { id: "settings", label: "Settings", icon: <Settings className="w-4 h-4" /> },
];

export const Sidebar: React.FC<SidebarProps> = ({
  activeTab,
  onSelectTab,
  account,
  onAccountChange,
  onOpenLogs,
  logCount,
  onNotify,
}) => {
  return (
    <aside className="w-64 shrink-0 h-full flex flex-col justify-between p-4 border-r border-white/10 bg-[#0d1320]/85 backdrop-blur-xl">
      <div className="space-y-6">
        {/* Brand Header */}
        <div className="flex items-center gap-3 px-2 pt-1">
          <div className="w-10 h-10 rounded-2xl bg-gradient-to-br from-cherry/30 to-sky/20 border border-cherry/40 flex items-center justify-center shadow-cherry">
            <Sparkles className="w-5 h-5 text-cherry" />
          </div>
          <div>
            <h1 className="text-base font-bold tracking-tight text-white">
              VillageMC
            </h1>
            <p className="text-[11px] text-slate-400 font-medium">
              Cozy Midnight Launcher
            </p>
          </div>
        </div>

        {/* Navigation */}
        <nav className="space-y-1.5">
          {NAV_ITEMS.map((item) => {
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => onSelectTab(item.id)}
                className={`w-full flex items-center gap-3 px-3.5 py-2.5 rounded-xl text-sm font-medium transition-all ${
                  active
                    ? "bg-cherry/15 text-cherry border border-cherry/30 shadow-sm"
                    : "text-slate-300 hover:text-white hover:bg-white/5 border border-transparent"
                }`}
              >
                {item.icon}
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      {/* Bottom section: Logs button + Account Pill */}
      <div className="space-y-3">
        <button
          onClick={onOpenLogs}
          className="w-full flex items-center justify-between px-3.5 py-2 rounded-xl text-xs font-medium text-slate-300 hover:text-white bg-white/5 hover:bg-white/10 border border-white/10 transition"
        >
          <span className="flex items-center gap-2">
            <Terminal className="w-3.5 h-3.5 text-sky" />
            Live Game Logs
          </span>
          {logCount > 0 && (
            <span className="px-1.5 py-0.5 rounded-full text-[10px] bg-sky/20 text-sky font-mono">
              {logCount}
            </span>
          )}
        </button>

        <AccountPill
          account={account}
          onAccountChange={onAccountChange}
          onNotify={onNotify}
        />
      </div>
    </aside>
  );
};
