import { useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { ArrowRight, CheckCircle2, Circle, FolderGit2, FolderOpen, ShieldCheck, X } from "lucide-react";
import { AlphaMark } from "../components/brand/AlphaMark";
import { Button, Input } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";

export function OnboardingModal() {
  const { onboardingOpen, setOnboardingOpen, overview, refreshAll, pushToast, openProject } =
    useAppStore();
  const reduced = useReducedMotion();
  const [step, setStep] = useState(0);
  const [repoPath, setRepoPath] = useState("");
  const [busy, setBusy] = useState(false);

  const checks = [
    {
      label: "Local workspace configuration",
      detail: overview?.alpha_home_exists ? `Found ${overview.alpha_home_path}` : "Will be created automatically",
      ok: Boolean(overview?.alpha_home_exists),
    },
    {
      label: "ALPHA CODE runtime binary",
      detail: overview?.alpha_binary_path ?? "Not found on PATH yet — build from source to run agents",
      ok: Boolean(overview?.alpha_binary_path),
    },
    {
      label: "Model provider configured",
      detail:
        (overview?.configured_providers_count ?? 0) > 0
          ? `${overview?.configured_providers_count} ready`
          : "Configure in Settings -> Models and providers (stored in OS credential vault; write-only)",
      ok: (overview?.configured_providers_count ?? 0) > 0,
    },
  ];

  const handleImport = async () => {
    if (!repoPath.trim()) return;
    setBusy(true);
    try {
      const p = await alphaIpc.importProject(repoPath.trim());
      await refreshAll();
      pushToast({ title: "Project added", description: p.name, tone: "success" });
      setOnboardingOpen(false);
      openProject(p.id);
    } catch (e) {
      pushToast({ title: "Could not add project", description: String(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  return (
    <AnimatePresence>
      {onboardingOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="ALPHA CODE setup guide"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
        >
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            className="fixed inset-0 bg-[var(--bg-overlay)]"
            onClick={() => setOnboardingOpen(false)}
          />
          <motion.div
            initial={reduced ? false : { opacity: 0, scale: 0.97, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, scale: 0.98 }}
            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
            className="relative z-10 w-full max-w-xl overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg-composer)]"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-6 py-4">
              <div className="flex items-center gap-2.5">
                <AlphaMark size={20} />
                <span className="text-[13px] font-medium tracking-[0.16em] text-[var(--text-primary)]" style={{ fontFamily: "var(--font-display)" }}>
                  WELCOME TO ALPHA CODE
                </span>
              </div>
              <button
                type="button"
                onClick={() => setOnboardingOpen(false)}
                aria-label="Close setup guide"
                className="rounded-[var(--radius-xs)] p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="p-6">
              {step === 0 && (
                <div>
                  <h2 className="text-[22px] font-medium text-[var(--text-primary)]">
                    Calm, transparent AI engineering on your desktop.
                  </h2>
                  <p className="mt-2 text-[13.5px] text-[var(--text-secondary)]">
                    Work with real local projects, monitor agents in plain language, and stay in physical control whenever desktop automation runs.
                  </p>
                  <div className="mt-5 space-y-2.5">
                    {checks.map((c) => (
                      <div
                        key={c.label}
                        className="flex items-start gap-3 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] px-3.5 py-2.5"
                      >
                        {c.ok ? (
                          <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--success)]" aria-hidden="true" />
                        ) : (
                          <Circle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                        )}
                        <div className="min-w-0">
                          <p className="text-[13px] font-medium text-[var(--text-primary)]">{c.label}</p>
                          <p className="text-[12px] text-[var(--text-secondary)]">{c.detail}</p>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {step === 1 && (
                <div>
                  <div className="mb-3 inline-flex h-9 w-9 items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)]">
                    <FolderGit2 className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
                  </div>
                  <h2 className="text-[20px] font-medium text-[var(--text-primary)]">
                    Open your first project
                  </h2>
                  <p className="mt-1.5 text-[13px] text-[var(--text-secondary)]">
                    Paste the folder path of any local repository. You can also skip this and add projects later from the Projects gallery.
                  </p>
                  <div className="mt-4 flex gap-2">
                    <Input
                      value={repoPath}
                      onChange={(e) => setRepoPath(e.target.value)}
                      placeholder="e.g. D:\alpha-code-main or /home/you/my-app"
                      aria-label="Project folder path"
                    />
                    {isTauriRuntime() && (
                      <Button
                        variant="secondary"
                        disabled={busy}
                        onClick={() => {
                          void openNativeDialog({ directory: true, multiple: false, title: "Select repository folder" })
                            .then((picked) => {
                              if (typeof picked === "string" && picked.trim()) setRepoPath(picked);
                            })
                            .catch((e) =>
                              pushToast({ title: "Could not open folder picker", description: String(e), tone: "error" })
                            );
                        }}
                      >
                        <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                        Browse
                      </Button>
                    )}
                    <Button variant="primary" disabled={busy || !repoPath.trim()} onClick={handleImport}>
                      {busy ? "Adding…" : "Import"}
                    </Button>
                  </div>
                </div>
              )}

              {step === 2 && (
                <div>
                  <div className="mb-3 inline-flex h-9 w-9 items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)]">
                    <ShieldCheck className="h-4 w-4 text-[var(--success)]" aria-hidden="true" />
                  </div>
                  <h2 className="text-[20px] font-medium text-[var(--text-primary)]">
                    You stay in control
                  </h2>
                  <ul className="mt-3 space-y-2 text-[13px] text-[var(--text-secondary)]">
                    <li>• Screen capture and microphone indicators stay visible whenever active.</li>
                    <li>• Sensitive desktop actions pause and ask for your approval.</li>
                    <li>• API keys are stored in your OS credential vault (write-only) and never echoed back.</li>
                    <li>• The CLI and terminal UI remain available whenever you want them.</li>
                  </ul>
                </div>
              )}

              <div className="mt-6 flex items-center justify-between border-t border-[var(--border-subtle)] pt-4">
                <div className="flex gap-1.5" aria-label={`Step ${step + 1} of 3`}>
                  {[0, 1, 2].map((i) => (
                    <span
                      key={i}
                      className={`h-1.5 rounded-full transition-all ${
                        i === step ? "w-5 bg-[var(--accent)]" : "w-1.5 bg-[var(--border-strong)]"
                      }`}
                    />
                  ))}
                </div>
                <div className="flex gap-2">
                  <Button variant="ghost" onClick={() => setOnboardingOpen(false)}>
                    Skip
                  </Button>
                  {step < 2 ? (
                    <Button variant="primary" onClick={() => setStep((s) => s + 1)}>
                      Continue
                      <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
                    </Button>
                  ) : (
                    <Button variant="primary" onClick={() => setOnboardingOpen(false)}>
                      Start building
                    </Button>
                  )}
                </div>
              </div>
            </div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
