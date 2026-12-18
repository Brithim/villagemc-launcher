import React, { useEffect, useRef, useState } from "react";
import {
  LogIn,
  LogOut,
  Copy,
  ExternalLink,
  Check,
  Loader2,
  X,
} from "lucide-react";
import type { AccountPublicView, DeviceCodePrompt } from "../types/launcher";
import { api } from "../lib/tauri";

interface AccountPillProps {
  account: AccountPublicView | null;
  onAccountChange: (account: AccountPublicView | null) => void;
  onNotify: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const AccountPill: React.FC<AccountPillProps> = ({
  account,
  onAccountChange,
  onNotify,
}) => {
  const [prompt, setPrompt] = useState<DeviceCodePrompt | null>(null);
  const [starting, setStarting] = useState(false);
  const [copied, setCopied] = useState(false);
  const pollTimer = useRef<number | null>(null);

  const stopPolling = () => {
    if (pollTimer.current !== null) {
      window.clearInterval(pollTimer.current);
      pollTimer.current = null;
    }
  };

  useEffect(() => {
    return () => stopPolling();
  }, []);

  const beginLogin = async () => {
    setStarting(true);
    try {
      const codePrompt = await api.startMsLogin();
      setPrompt(codePrompt);

      const intervalMs = Math.max((codePrompt.interval || 5) * 1000, 4000);
      stopPolling();
      pollTimer.current = window.setInterval(async () => {
        try {
          const signedIn = await api.pollMsLogin(codePrompt.device_code);
          if (signedIn) {
            stopPolling();
            setPrompt(null);
            onAccountChange(signedIn);
            onNotify(`Signed in as ${signedIn.username}!`, "success");
          }
        } catch (err) {
          stopPolling();
          setPrompt(null);
          onNotify(String(err), "error");
        }
      }, intervalMs);
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setStarting(false);
    }
  };

  const handleSignOut = async () => {
    await api.signOut();
    onAccountChange(null);
    onNotify("Signed out of Microsoft account.", "info");
  };

  const copyCode = async () => {
    if (!prompt) return;
    await navigator.clipboard.writeText(prompt.user_code);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <>
      {account ? (
        <div className="glass-card rounded-2xl p-2.5 flex items-center justify-between gap-2">
          <div className="flex items-center gap-2.5 min-w-0">
            <img
              src={`https://mc-heads.net/avatar/${account.uuid}/48`}
              alt={account.username}
              className="w-9 h-9 rounded-xl border border-white/15 bg-slate-800 shrink-0"
            />
            <div className="min-w-0">
              <p className="text-xs font-semibold text-white truncate">
                {account.username}
              </p>
              <p className="text-[10px] text-emerald flex items-center gap-1">
                <span className="w-1.5 h-1.5 rounded-full bg-emerald" />
                Microsoft Verified
              </p>
            </div>
          </div>
          <button
            onClick={handleSignOut}
            title="Sign out"
            className="p-2 rounded-lg text-slate-400 hover:text-rose-400 hover:bg-rose-500/10 transition"
          >
            <LogOut className="w-4 h-4" />
          </button>
        </div>
      ) : (
        <button
          onClick={beginLogin}
          disabled={starting}
          className="w-full glass-card rounded-2xl p-3 flex items-center justify-center gap-2 text-sm font-semibold text-white hover:border-cherry/40 hover:bg-cherry/10 transition disabled:opacity-60"
        >
          {starting ? (
            <Loader2 className="w-4 h-4 animate-spin text-cherry" />
          ) : (
            <LogIn className="w-4 h-4 text-cherry" />
          )}
          <span>Sign in with Microsoft</span>
        </button>
      )}

      {/* Microsoft Device Code Modal */}
      {prompt && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
          <div className="glass-card rounded-3xl max-w-md w-full p-6 space-y-5 border border-cherry/30">
            <div className="flex items-start justify-between">
              <div>
                <h2 className="text-lg font-bold text-white">
                  Sign in to Minecraft
                </h2>
                <p className="text-xs text-slate-400 mt-0.5">
                  Official Microsoft Device Code login
                </p>
              </div>
              <button
                onClick={() => {
                  stopPolling();
                  setPrompt(null);
                }}
                className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-white/10"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="rounded-2xl bg-slate-950/70 border border-white/10 p-4 text-center space-y-2">
              <p className="text-xs uppercase tracking-wider text-slate-400">
                Enter this code at Microsoft
              </p>
              <div className="flex items-center justify-center gap-3">
                <span className="font-mono text-2xl font-bold tracking-widest text-cherry">
                  {prompt.user_code}
                </span>
                <button
                  onClick={copyCode}
                  className="p-2 rounded-xl bg-white/5 hover:bg-white/10 text-slate-200 transition"
                  title="Copy code"
                >
                  {copied ? (
                    <Check className="w-4 h-4 text-emerald" />
                  ) : (
                    <Copy className="w-4 h-4" />
                  )}
                </button>
              </div>
            </div>

            <div className="flex gap-2.5">
              <button
                onClick={() => api.openExternalUrl(prompt.verification_uri)}
                className="flex-1 flex items-center justify-center gap-2 py-2.5 px-4 rounded-xl bg-cherry text-slate-950 font-semibold text-sm hover:brightness-110 transition"
              >
                <ExternalLink className="w-4 h-4" />
                Open Microsoft Login
              </button>
            </div>

            <div className="flex items-center justify-center gap-2 text-xs text-slate-400">
              <Loader2 className="w-3.5 h-3.5 animate-spin text-sky" />
              <span>Waiting for you to finish signing in...</span>
            </div>
          </div>
        </div>
      )}
    </>
  );
};
