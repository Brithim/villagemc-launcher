import React, { useEffect, useRef, useState } from "react";
import { X, Trash2, Terminal, Copy, Check } from "lucide-react";
import type { GameLogEvent } from "../types/launcher";

interface LogDrawerProps {
  open: boolean;
  logs: GameLogEvent[];
  onClose: () => void;
  onClear: () => void;
}

export const LogDrawer: React.FC<LogDrawerProps> = ({
  open,
  logs,
  onClose,
  onClear,
}) => {
  const bottomRef = useRef<HTMLDivElement | null>(null);
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    const text = logs.map((l) => l.line).join("\n");
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  useEffect(() => {
    if (open) {
      bottomRef.current?.scrollIntoView({ behavior: "smooth" });
    }
  }, [logs, open]);

  if (!open) return null;

  return (
    <div className="fixed inset-x-0 bottom-0 z-40 h-72 bg-[#090d15]/95 backdrop-blur-xl border-t border-white/15 flex flex-col shadow-2xl">
      <div className="flex items-center justify-between px-4 py-2.5 border-b border-white/10">
        <div className="flex items-center gap-2 text-xs font-semibold text-slate-200">
          <Terminal className="w-4 h-4 text-sky" />
          <span>Live Minecraft Console</span>
          <span className="text-slate-500 font-mono">({logs.length} lines)</span>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={handleCopy}
            disabled={logs.length === 0}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-xs text-slate-300 hover:text-white hover:bg-white/10 transition disabled:opacity-40"
          >
            {copied ? (
              <Check className="w-3.5 h-3.5 text-emerald" />
            ) : (
              <Copy className="w-3.5 h-3.5 text-sky" />
            )}
            {copied ? "Copied!" : "Copy Logs"}
          </button>
          <button
            onClick={onClear}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-xs text-slate-400 hover:text-white hover:bg-white/10 transition"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Clear
          </button>
          <button
            onClick={onClose}
            className="p-1 rounded-lg text-slate-400 hover:text-white hover:bg-white/10 transition"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto p-3 font-mono text-[11px] leading-relaxed space-y-0.5">
        {logs.length === 0 ? (
          <p className="text-slate-500">
            No game output yet. Click Play VillageMC to stream live logs here.
          </p>
        ) : (
          logs.map((entry, idx) => (
            <div
              key={idx}
              className={
                entry.stream === "stderr"
                  ? "text-rose-400"
                  : entry.stream === "system"
                  ? "text-sky"
                  : "text-slate-300"
              }
            >
              {entry.line}
            </div>
          ))
        )}
        <div ref={bottomRef} />
      </div>
    </div>
  );
};
