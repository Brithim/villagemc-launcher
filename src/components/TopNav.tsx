import React from "react";
import {
  Play,
  Globe,
  Layers,
  Puzzle,
  Settings,
  Sparkles,
} from "lucide-react";
import type { AccountPublicView } from "../types/launcher";
import { AccountPill } from "./AccountPill";

export type NavTab = "play" | "network" | "profiles" | "mods" | "settings";

interface TopNavProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  account: AccountPublicView | null;
  onAccountChange: (account: AccountPublicView | null) => void;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

const NAV_ITEMS: { id: NavTab; label: string; icon: React.ReactNode }[] = [
  { id: "play", label: "Play", icon: <Play className="w-3.5 h-3.5" /> },
  { id: "network", label: "Network", icon: <Globe className="w-3.5 h-3.5" /> },
  { id: "profiles", label: "Profiles", icon: <Layers className="w-3.5 h-3.5" /> },
  { id: "mods", label: "Mods & Shaders", icon: <Puzzle className="w-3.5 h-3.5" /> },
  { id: "settings", label: "Settings", icon: <Settings className="w-3.5 h-3.5" /> },
];

export const TopNav: React.FC<TopNavProps> = ({
  activeTab,
  onSelectTab,
  account,
  onAccountChange,
  onNotify,
}) => {
  return (
    <header className="sticky top-0 z-30 h-16 shrink-0 px-5 flex items-center justify-between gap-4 border-b border-white/[0.07] bg-[#090c12]/80 backdrop-blur-xl">
      {/* Brand */}
      <button
        onClick={() => onSelectTab("play")}
        className="flex items-center gap-2.5 group shrink-0"
      >
        <div className="w-8 h-8 rounded-xl bg-gradient-to-br from-cherry/30 to-sky/20 border border-cherry/40 flex items-center justify-center shadow-cherry group-hover:scale-105 transition">
          <Sparkles className="w-4 h-4 text-cherry" />
        </div>
        <div className="text-left leading-tight">
          <span className="font-display text-sm font-bold tracking-tight text-white block">
            VillageMC
          </span>
          <span className="text-[10px] text-slate-400 font-medium block">
            Launcher
          </span>
        </div>
      </button>

      {/* Center Horizontal Navigation */}
      <nav className="flex items-center gap-1 p-1 rounded-2xl bg-white/[0.03] border border-white/[0.07]">
        {NAV_ITEMS.map((item) => {
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              onClick={() => onSelectTab(item.id)}
              className={`flex items-center gap-2 px-3.5 py-1.5 rounded-xl text-xs font-semibold transition-all ${
                active
                  ? "bg-cherry/15 text-cherry border border-cherry/30 shadow-sm"
                  : "text-slate-300 hover:text-white hover:bg-white/[0.05] border border-transparent"
              }`}
            >
              {item.icon}
              <span>{item.label}</span>
            </button>
          );
        })}
      </nav>

      {/* Right Account Pill */}
      <div className="shrink-0">
        <AccountPill
          account={account}
          onAccountChange={onAccountChange}
          onNotify={onNotify}
        />
      </div>
    </header>
  );
};
