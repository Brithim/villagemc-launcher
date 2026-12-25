import React from "react";
import { Terminal, Loader2, CheckCircle2 } from "lucide-react";
import type { ProgressEvent } from "../types/launcher";

interface ActivityPillProps {
  progress: ProgressEvent | null;
  logCount: number;
  onToggleLogs: () => void;
}

export const ActivityPill: React.FC<ActivityPillProps> = ({
  progress,
  logCount,
  onToggleLogs,
}) => {
  const isBusy = Boolean(progress && progress.percent < 100);
  const isDone = Boolean(progress && progress.percent >= 100);

  return (
    <div className="fixed bottom-4 right-5 z-30 flex items-center gap-2">
      {progress && (
        <div className="glass-pill rounded-2xl px-3.5 py-2 flex items-center gap-3 shadow-studio max-w-sm border border-sky/25">
          {isBusy ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin text-sky shrink-0" />
          ) : isDone ? (
            <CheckCircle2 className="w-3.5 h-3.5 text-emerald shrink-0" />
          ) : null}
          <div className="min-w-[140px] max-w-[220px]">
            <div className="flex items-center justify-between gap-2 text-[11px]">
              <span className="text-slate-200 font-medium truncate">
                {progress.message}
              </span>
              <span className="font-mono text-sky font-semibold tabular-nums shrink-0">
                {progress.percent}%
              </span>
            </div>
            <div className="w-full h-1 rounded-full bg-slate-800 mt-1 overflow-hidden">
              <div
                className="h-full rounded-full bg-gradient-to-r from-cherry via-sky to-emerald transition-all duration-300"
                style={{
                  width: `${Math.min(100, Math.max(4, progress.percent))}%`,
                }}
              />
            </div>
          </div>
        </div>
      )}

      <button
        onClick={onToggleLogs}
        className="glass-pill rounded-2xl px-3.5 py-2 flex items-center gap-2 text-xs font-semibold text-slate-200 hover:text-white hover:border-sky/40 transition shadow-studio"
      >
        <Terminal className="w-3.5 h-3.5 text-sky" />
        <span>Console</span>
        {logCount > 0 && (
          <span className="px-1.5 py-0.5 rounded-full text-[10px] bg-sky/20 text-sky font-mono tabular-nums">
            {logCount}
          </span>
        )}
      </button>
    </div>
  );
};
