import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, Download, FileSpreadsheet, FileText, FileCode, X } from "lucide-react";
import { useI18n } from "../i18n";
import {
  DEFAULT_EXPORT_COLUMNS,
  EXPORT_COLUMNS,
  exportLibraryToFile,
  previewLibraryExport,
} from "../lib/backend";
import type {
  ExportDefaultsConfig,
  ExportFormat,
  ExportLibraryOptions,
} from "../types/game";

export interface ExportLibraryModalProps {
  isOpen: boolean;
  activeCollectionName: string | null;
  activeCollectionInstalled?: boolean | null;
  filteredGameIds: string[];
  totalGamesCount: number;
  installedOnly: boolean;
  isNarrowed?: boolean;
  baseCollection?: string;
  exportDefaults: ExportDefaultsConfig;
  isTopmost?: boolean;
  zIndex?: number;
  onClose: () => void;
  onError: (message: string) => void;
}

const FORMATS: { id: ExportFormat; icon: typeof FileText; labelKey: "export.fmtMarkdown" | "export.fmtCsv" | "export.fmtJson" }[] = [
  { id: "markdown", icon: FileText, labelKey: "export.fmtMarkdown" },
  { id: "csv", icon: FileSpreadsheet, labelKey: "export.fmtCsv" },
  { id: "json", icon: FileCode, labelKey: "export.fmtJson" },
];

export function ExportLibraryModal({
  isOpen,
  activeCollectionName,
  activeCollectionInstalled,
  filteredGameIds,
  totalGamesCount,
  installedOnly: globalInstalledOnly,
  isNarrowed,
  baseCollection,
  exportDefaults,
  isTopmost = true,
  zIndex = 53,
  onClose,
  onError,
}: ExportLibraryModalProps) {
  const { t, plural } = useI18n();
  const [format, setFormat] = useState<ExportFormat>(exportDefaults.format);
  const [columns, setColumns] = useState<string[]>(
    exportDefaults.columns.length > 0 ? exportDefaults.columns : [...DEFAULT_EXPORT_COLUMNS]
  );
  const [sliceOnly, setSliceOnly] = useState(true);
  const [installedOnly, setInstalledOnly] = useState(globalInstalledOnly);
  const [includeHidden, setIncludeHidden] = useState(false);
  const [preview, setPreview] = useState<{ content: string; count: number }>({
    content: "",
    count: 0,
  });
  const [copied, setCopied] = useState(false);
  const [isExporting, setIsExporting] = useState(false);
  const wasOpenRef = useRef(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    const wasOpen = wasOpenRef.current;
    wasOpenRef.current = isOpen;
    if (!isOpen || wasOpen) return;
    setFormat(exportDefaults.format);
    setColumns(
      exportDefaults.columns.length > 0 ? [...exportDefaults.columns] : [...DEFAULT_EXPORT_COLUMNS]
    );
    setSliceOnly(
      isNarrowed ?? (filteredGameIds.length > 0 && filteredGameIds.length < totalGamesCount)
    );
    setInstalledOnly(
      activeCollectionInstalled !== undefined && activeCollectionInstalled !== null
        ? activeCollectionInstalled
        : baseCollection === "notInstalled" || baseCollection === "hidden"
          ? false
          : globalInstalledOnly
    );
    setIncludeHidden(baseCollection === "hidden");
    setCopied(false);
  }, [
    isOpen,
    exportDefaults,
    filteredGameIds.length,
    totalGamesCount,
    globalInstalledOnly,
    activeCollectionInstalled,
    isNarrowed,
    baseCollection,
  ]);

  useEffect(() => {
    if (!isOpen || !isTopmost) return;
    const handleKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [isOpen, isTopmost, onClose]);

  const options = useMemo<ExportLibraryOptions>(
    () => ({
      format,
      columns: columns.length > 0 ? columns : [...DEFAULT_EXPORT_COLUMNS],
      installedOnly,
      includeHidden,
      collectionName: sliceOnly ? activeCollectionName : null,
    }),
    [format, columns, installedOnly, includeHidden, sliceOnly, activeCollectionName]
  );

  const selectedIds = sliceOnly ? filteredGameIds : null;

  useEffect(() => {
    if (!isOpen) return;
    let alive = true;
    void previewLibraryExport(options, selectedIds)
      .then((res) => {
        if (alive) setPreview(res);
      })
      .catch((err) => {
        if (alive) onError(typeof err === "string" ? err : t("export.error"));
      });
    return () => {
      alive = false;
    };
  }, [isOpen, options, selectedIds, onError, t]);

  if (!isOpen) return null;

  const toggleColumn = (col: string) => {
    setColumns((prev) => {
      if (prev.includes(col)) {
        return prev.length > 1 ? prev.filter((c) => c !== col) : prev;
      }
      return EXPORT_COLUMNS.filter((known) => known === col || prev.includes(known));
    });
  };

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(preview.content);
      setCopied(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopied(false);
        copyTimerRef.current = null;
      }, 1800);
    } catch {
      onError(t("export.error"));
    }
  };

  const handleSaveFile = async () => {
    setIsExporting(true);
    try {
      const savedCount = await exportLibraryToFile(options, selectedIds);
      if (savedCount !== null) onClose();
    } catch (err) {
      onError(typeof err === "string" ? err : t("export.error"));
    } finally {
      setIsExporting(false);
    }
  };

  return (
    <div
      style={{ zIndex }}
      className="below-header fixed inset-x-0 bottom-0 flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm motion-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-library-modal-title"
        className="motion-sheet flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-oled-border bg-oled-surface shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-oled-border px-6 py-4">
          <div>
            <h2 id="export-library-modal-title" className="text-base font-semibold text-zinc-100">
              {t("export.title")}
            </h2>
            <p className="mt-0.5 text-2xs text-zinc-500">{t("export.subtitle")}</p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="rounded-lg p-1.5 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="scroll-area min-h-0 flex-1 space-y-4 overflow-y-auto px-6 py-5">
          {/* Format tabs */}
          <div className="grid grid-cols-3 gap-2">
            {FORMATS.map(({ id, icon: Icon, labelKey }) => {
              const active = format === id;
              return (
                <button
                  key={id}
                  id={`export-format-${id}`}
                  type="button"
                  onClick={() => setFormat(id)}
                  aria-pressed={active}
                  className={`flex items-center justify-center gap-2 rounded-lg border px-3 py-2 text-xs font-medium transition-colors ${
                    active
                      ? "border-accent/60 bg-accent/15 text-accent"
                      : "border-oled-border bg-oled-bg text-zinc-300 hover:border-zinc-600"
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                  <span>{t(labelKey)}</span>
                </button>
              );
            })}
          </div>

          {/* Scope & toggles */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1.5 rounded-lg border border-oled-border bg-oled-bg p-3">
              <span className="text-2xs font-medium text-zinc-400">{t("export.scopeLabel")}</span>
              <label className="flex items-center gap-2 text-xs text-zinc-200">
                <input
                  type="radio"
                  name="export-scope"
                  checked={sliceOnly}
                  onChange={() => setSliceOnly(true)}
                  className="accent-accent"
                />
                <span>{t("export.scopeCurrent", { count: filteredGameIds.length })}</span>
              </label>
              <label className="flex items-center gap-2 text-xs text-zinc-200">
                <input
                  type="radio"
                  name="export-scope"
                  checked={!sliceOnly}
                  onChange={() => setSliceOnly(false)}
                  className="accent-accent"
                />
                <span>{t("export.scopeAll", { count: totalGamesCount })}</span>
              </label>
            </div>

            <div className="flex flex-col justify-center gap-2 rounded-lg border border-oled-border bg-oled-bg p-3">
              <label className="flex items-center justify-between gap-3 text-xs text-zinc-200">
                <span>{t("export.installedOnly")}</span>
                <input
                  type="checkbox"
                  checked={installedOnly}
                  onChange={(e) => setInstalledOnly(e.target.checked)}
                  className="h-4 w-4 rounded border-zinc-600 bg-oled-surface accent-accent"
                />
              </label>
              <label className="flex items-center justify-between gap-3 text-xs text-zinc-200">
                <span>{t("export.includeHidden")}</span>
                <input
                  type="checkbox"
                  checked={includeHidden}
                  onChange={(e) => setIncludeHidden(e.target.checked)}
                  className="h-4 w-4 rounded border-zinc-600 bg-oled-surface accent-accent"
                />
              </label>
            </div>
          </div>

          {/* Columns */}
          <div className="space-y-2">
            <span className="block text-xs font-medium text-zinc-300">{t("export.columnsLabel")}</span>
            <div className="flex flex-wrap gap-1.5">
              {EXPORT_COLUMNS.map((col) => {
                const active = columns.includes(col);
                return (
                  <button
                    key={col}
                    type="button"
                    onClick={() => toggleColumn(col)}
                    className={`rounded-full border px-2.5 py-1 text-2xs transition-colors ${
                      active
                        ? "border-accent/60 bg-accent/15 font-medium text-accent"
                        : "border-oled-border bg-oled-bg text-zinc-400 hover:border-zinc-600 hover:text-zinc-200"
                    }`}
                  >
                    {t(`export.col.${col}`)}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Live preview */}
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-2xs text-zinc-400">
              <span>{t("export.preview")}</span>
              <span className="tabular-nums text-accent">
                {plural("export.gamesCount", preview.count)}
              </span>
            </div>
            <pre
              id="export-live-preview"
              className="scroll-area max-h-48 overflow-auto rounded-lg border border-oled-border bg-oled-bg p-3 font-mono text-2xs leading-relaxed text-zinc-300"
            >
              {preview.content}
            </pre>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-end gap-2.5 border-t border-oled-border px-6 py-4">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-oled-border bg-oled-bg px-3.5 py-1.5 text-xs font-medium text-zinc-300 transition-colors hover:bg-oled-elevated"
          >
            {t("common.close")}
          </button>
          <button
            id="export-copy-button"
            type="button"
            onClick={() => void handleCopy()}
            disabled={!preview.content}
            className="inline-flex items-center gap-1.5 rounded-lg border border-oled-border bg-oled-elevated px-3.5 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600 disabled:opacity-50"
          >
            {copied ? (
              <Check className="h-3.5 w-3.5 text-emerald-400" />
            ) : (
              <Copy className="h-3.5 w-3.5 text-accent" />
            )}
            <span>{copied ? t("export.copied") : t("export.copy")}</span>
          </button>
          <button
            id="export-save-file-button"
            type="button"
            onClick={() => void handleSaveFile()}
            disabled={isExporting}
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-4 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-60"
          >
            <Download className="h-3.5 w-3.5" />
            <span>{t("export.saveFile")}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
