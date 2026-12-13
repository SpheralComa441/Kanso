import { useEffect, useRef, useState } from "react";
import { FilePlus2, FolderOpen, Sparkles, X } from "lucide-react";
import { useI18n } from "../i18n";
import {
  addCustomExecutable,
  isAbsoluteLocalPath,
  isRunningInTauri,
  pickExecutableFile,
  suggestTitleFromExePath,
} from "../lib/backend";
import type { AddCustomExecutableResult } from "../types/game";

export interface AddLocalGameModalProps {
  onClose: () => void;
  onAdded: (result: AddCustomExecutableResult) => void;
  isTopmost?: boolean;
  zIndex?: number;
}

function isValidLocalExeInput(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 520 || !isAbsoluteLocalPath(trimmed)) {
    return false;
  }
  const fileName = trimmed.split(/[\\/]/).pop() ?? "";
  return /\.exe$/i.test(fileName) && fileName.slice(0, -4).trim().length > 0;
}

export function AddLocalGameModal({
  onClose,
  onAdded,
  isTopmost = true,
  zIndex = 54,
}: AddLocalGameModalProps) {
  const { t } = useI18n();
  const [exePath, setExePath] = useState("");
  const [titleInput, setTitleInput] = useState("");
  const [titleTouched, setTitleTouched] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const pathInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    pathInputRef.current?.focus();
  }, []);

  useEffect(() => {
    if (!isTopmost) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented && !isSubmitting) {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isTopmost, isSubmitting, onClose]);

  const applyExePath = (raw: string) => {
    setExePath(raw);
    setErrorMsg(null);
    if (!titleTouched) {
      setTitleInput(suggestTitleFromExePath(raw));
    }
  };

  const handleBrowse = async () => {
    setErrorMsg(null);
    try {
      const picked = await pickExecutableFile();
      if (picked) {
        applyExePath(picked);
      }
    } catch (err) {
      setErrorMsg(
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : t("settings.exePickerError")
      );
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = exePath.trim();
    if (trimmed.startsWith("\\\\") || trimmed.startsWith("//")) {
      setErrorMsg(t("addExe.uncError"));
      return;
    }
    if (!isValidLocalExeInput(trimmed)) {
      setErrorMsg(t("addExe.invalidPath"));
      return;
    }

    setIsSubmitting(true);
    setErrorMsg(null);
    try {
      const result = await addCustomExecutable(
        trimmed,
        titleInput.trim() || undefined
      );
      onAdded(result);
      onClose();
    } catch (err) {
      setErrorMsg(
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : t("addExe.error")
      );
    } finally {
      setIsSubmitting(false);
    }
  };

  return (
    <div
      id="add-local-game-backdrop"
      style={{ zIndex }}
      className="below-header fixed inset-x-0 bottom-0 flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm motion-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !isSubmitting) onClose();
      }}
    >
      <div
        id="add-local-game-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-local-game-title"
        className="motion-sheet flex max-h-full w-full max-w-lg flex-col overflow-hidden rounded-xl border border-oled-border bg-oled-surface shadow-2xl"
      >
        <div className="flex shrink-0 items-start justify-between gap-3 border-b border-oled-border px-5 py-4">
          <div className="flex items-start gap-2.5">
            <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-accent/15 text-accent">
              <FilePlus2 className="h-4 w-4" aria-hidden="true" />
            </div>
            <div>
              <h2
                id="add-local-game-title"
                className="text-base font-semibold text-zinc-100"
              >
                {t("addExe.title")}
              </h2>
              <p className="mt-0.5 text-xs text-zinc-400">
                {t("addExe.subtitle")}
              </p>
            </div>
          </div>
          <button
            id="add-exe-close-button"
            type="button"
            disabled={isSubmitting}
            onClick={onClose}
            aria-label={t("common.close")}
            className="rounded-lg p-1.5 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-100 disabled:opacity-50"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={(e) => void handleSubmit(e)} className="flex min-h-0 flex-1 flex-col">
          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto scroll-area px-5 py-4">
            {errorMsg && (
              <div
                role="alert"
                className="rounded-lg border border-red-500/40 bg-red-500/10 px-3 py-2 text-xs text-red-200"
              >
                {errorMsg}
              </div>
            )}

            <div className="space-y-1.5">
              <label
                htmlFor="add-exe-path-input"
                className="block text-xs font-medium text-zinc-200"
              >
                {t("addExe.exeLabel")}
              </label>
              <div className="flex gap-2">
                <input
                  ref={pathInputRef}
                  id="add-exe-path-input"
                  type="text"
                  value={exePath}
                  disabled={isSubmitting}
                  onChange={(e) => applyExePath(e.target.value)}
                  placeholder={t("addExe.exePlaceholder")}
                  className="min-w-0 flex-1 rounded-lg border border-oled-border bg-oled-bg px-3 py-2 font-mono text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none disabled:opacity-60"
                />
                {isRunningInTauri() && (
                  <button
                    id="add-exe-browse-button"
                    type="button"
                    disabled={isSubmitting}
                    onClick={() => void handleBrowse()}
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-oled-border bg-oled-elevated px-3 py-2 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600 hover:bg-zinc-800 disabled:opacity-50"
                  >
                    <FolderOpen className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
                    <span>{t("common.browse")}...</span>
                  </button>
                )}
              </div>
            </div>

            <div className="space-y-1.5">
              <label
                htmlFor="add-exe-title-input"
                className="block text-xs font-medium text-zinc-200"
              >
                {t("addExe.titleLabel")}
              </label>
              <input
                id="add-exe-title-input"
                type="text"
                value={titleInput}
                disabled={isSubmitting}
                maxLength={160}
                onChange={(e) => {
                  const next = e.target.value;
                  setTitleInput(next);
                  setTitleTouched(next.trim().length > 0);
                }}
                placeholder={t("addExe.titlePlaceholder")}
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-3 py-2 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none disabled:opacity-60"
              />
            </div>

            <p className="flex items-start gap-2 rounded-lg border border-oled-border/70 bg-oled-bg/50 px-3 py-2 text-2xs leading-relaxed text-zinc-400">
              <Sparkles className="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent" aria-hidden="true" />
              <span>{t("addExe.hint")}</span>
            </p>
          </div>

          <div className="flex shrink-0 items-center justify-end gap-2 border-t border-oled-border px-5 py-3.5">
            <button
              id="add-exe-cancel-button"
              type="button"
              disabled={isSubmitting}
              onClick={onClose}
              className="rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2 text-xs font-medium text-zinc-300 transition-colors hover:border-zinc-600 hover:text-zinc-100 disabled:opacity-50"
            >
              {t("common.cancel")}
            </button>
            <button
              id="add-exe-submit-button"
              type="submit"
              disabled={isSubmitting || !exePath.trim()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-4 py-2 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:cursor-not-allowed disabled:opacity-50"
            >
              <FilePlus2 className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{isSubmitting ? t("addExe.adding") : t("addExe.submit")}</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
