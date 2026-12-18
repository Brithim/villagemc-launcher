import React from "react";
import type { ProgressEvent } from "../types/launcher";

interface LaunchProgressProps {
  progress: ProgressEvent | null;
}

export const LaunchProgress: React.FC<LaunchProgressProps> = ({ progress }) => {
  if (!progress) return null;

  return (
    <div className="glass-card rounded-2xl p-3.5 space-y-2 border border-sky/25">
      <div className="flex items-center justify-between text-xs">
        <span className="font-medium text-slate-200">{progress.message}</span>
        <span className="font-mono text-sky font-semibold">
          {progress.percent}%
        </span>
      </div>
      <div className="w-full h-2 rounded-full bg-slate-900 overflow-hidden">
        <div
          className="h-full rounded-full bg-gradient-to-r from-cherry via-sky to-emerald transition-all duration-300"
          style={{ width: `${Math.min(100, Math.max(4, progress.percent))}%` }}
        />
      </div>
    </div>
  );
};
