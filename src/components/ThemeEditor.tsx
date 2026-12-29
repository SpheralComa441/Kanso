import { useEffect, useState } from "react";
import { Check, ChevronDown, RotateCcw, Upload, X } from "lucide-react";
import { useI18n, type MessageKey } from "../i18n";
import { exportThemeToFile } from "../lib/backend";
import { isMac } from "../lib/platform";
import {
  BUNDLED_FONTS,
  THEME_COLOR_TOKENS,
  fontStackNames,
  isBuiltinTheme,
  toColorInputValue,
} from "../lib/themes";
import type {
  AmbientLight,
  LibrarySort,
  PagesAlign,
  PagesPosition,
  TabAnimation,
  TabBarBackground,
  TabStyle,
  TabTransition,
  Theme,
  ThemeCards,
  ThemeColors,
  ThemeDetail,
  ThemeEffects,
  ThemeLayout,
  ThemeNav,
} from "../types/game";

interface ThemeEditorProps {
  /** Theme to start from; `null` keeps the editor closed. */
  baseTheme: Theme | null;
  /** `false` while another modal is stacked on top. */
  isTopmost?: boolean;
  /** Called on every change so the app behind the panel shows the draft live. */
  onPreview: (draft: Theme) => void;
  /** Persists the draft. `replaceId` overwrites that installed theme, `null` creates one. */
  onSave: (draft: Theme, replaceId: string | null) => Promise<void>;
  onClose: () => void;
}

type EditorTab = "colors" | "fonts" | "nav" | "layout";

interface FontPickerProps {
  id: string;
  label: string;
  /** The theme's font stack; `null` is the default. */
  value: string | null;
  defaultLabel: string;
  /** Fonts the theme carries inside its file. */
  themeFonts: string[];
  onChange: (value: string | null) => void;
}

/**
 * Chooses a font among the ones bundled with Kanso (so the theme looks the same on every
 * PC), the ones embedded in the theme, or any font installed on this PC by name.
 */
function FontPicker({ id, label, value, defaultLabel, themeFonts, onChange }: FontPickerProps) {
  const { t } = useI18n();
  const [isOpen, setIsOpen] = useState(false);

  const names = fontStackNames(value);
  const current = names[0] ?? null;
  const bundled = BUNDLED_FONTS.map((font) => font.family);
  const listed = [...new Set([...themeFonts, ...bundled])];
  const isListed =
    names.length === 1 && current !== null && listed.some((name) => name === current);
  const externalCustom = current !== null && !isListed ? (value ?? "") : "";
  const [customDraft, setCustomDraft] = useState(externalCustom);
  const [editingCustom, setEditingCustom] = useState(false);

  useEffect(() => {
    if (!editingCustom) {
      setCustomDraft(externalCustom);
    }
  }, [externalCustom, editingCustom]);

  const optionClass = (selected: boolean) =>
    `flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left text-sm transition-colors ${
      selected
        ? "bg-oled-elevated text-zinc-100"
        : "text-zinc-300 hover:bg-oled-elevated/60"
    }`;

  return (
    <div
      className="space-y-1 focus:outline-none"
      // On a Mac a clicked button does not take the focus: it goes to this, or Escape, meant
      // for the open list, would close the whole editor
      tabIndex={isMac ? -1 : undefined}
      onKeyDown={(e) => {
        if (isOpen && e.key === "Escape") {
          e.preventDefault();
          e.nativeEvent.stopPropagation();
          setIsOpen(false);
        }
      }}
    >
      <span id={`${id}-label`} className="block text-2xs font-medium text-zinc-300">
        {label}
      </span>
      <button
        id={id}
        type="button"
        aria-expanded={isOpen}
        aria-labelledby={`${id}-label ${id}`}
        onClick={() => setIsOpen((open) => !open)}
        className="flex w-full items-center justify-between gap-2 rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 text-left text-sm text-zinc-100 transition-colors hover:border-zinc-600"
      >
        <span
          className="min-w-0 truncate"
          style={current ? { fontFamily: `"${current}"` } : undefined}
        >
          {current ?? defaultLabel}
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-zinc-500 transition-transform ${
            isOpen ? "rotate-180" : ""
          }`}
        />
      </button>

      {isOpen && (
        <div className="space-y-1.5 rounded-lg border border-oled-border bg-oled-bg p-1.5">
          <ul className="scroll-area max-h-56 space-y-0.5 overflow-y-auto">
            <li>
              <button
                id={`${id}-option-default`}
                type="button"
                aria-pressed={current === null}
                onClick={() => {
                  setEditingCustom(false);
                  setCustomDraft("");
                  onChange(null);
                }}
                className={optionClass(current === null)}
              >
                <span>{defaultLabel}</span>
                {current === null && <Check className="h-3.5 w-3.5 text-accent" />}
              </button>
            </li>
            {listed.map((family) => {
              const selected = isListed && current === family;
              return (
                <li key={family}>
                  <button
                    id={`${id}-option-${family.toLowerCase().replace(/\s+/g, "-")}`}
                    type="button"
                    aria-pressed={selected}
                    onClick={() => {
                      setEditingCustom(false);
                      setCustomDraft("");
                      onChange(family);
                    }}
                    className={optionClass(selected)}
                  >
                    <span className="min-w-0 truncate" style={{ fontFamily: `"${family}"` }}>
                      {family}
                    </span>
                    <span className="flex shrink-0 items-center gap-1.5">
                      {themeFonts.includes(family) && (
                        <span className="rounded-full border border-oled-border px-1.5 text-3xs text-zinc-500">
                          {t("theme.fontFromTheme")}
                        </span>
                      )}
                      {selected && <Check className="h-3.5 w-3.5 text-accent" />}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
          <label className="block space-y-1 px-1 pb-1">
            <span className="block text-2xs text-zinc-500">{t("theme.fontCustom")}</span>
            <input
              id={`${id}-custom`}
              type="text"
              maxLength={200}
              value={customDraft}
              placeholder={t("theme.fontCustomPlaceholder")}
              onFocus={() => setEditingCustom(true)}
              onBlur={() => {
                setEditingCustom(false);
                setCustomDraft(externalCustom);
              }}
              onChange={(e) => {
                const cleaned = e.target.value.replace(/[^\p{L}\p{N} ,'"_-]/gu, "");
                setCustomDraft(cleaned);
                onChange(cleaned.trim() ? cleaned : null);
              }}
              className="w-full rounded-md border border-oled-border bg-oled-surface px-2 py-1 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
            />
          </label>
        </div>
      )}
    </div>
  );
}

function OptionalColorField({
  id,
  label,
  value,
  fallbackHex,
  resetLabel,
  onChange,
}: {
  id: string;
  label: string;
  value: string | null;
  fallbackHex: string;
  resetLabel: string;
  onChange: (next: string | null) => void;
}) {
  const shown = toColorInputValue(value ?? fallbackHex);
  return (
    <div className="flex items-center justify-between gap-2 text-xs text-zinc-300">
      <label htmlFor={id} className="min-w-0 truncate">
        {label}
      </label>
      <span className="flex shrink-0 items-center gap-1.5">
        {value !== null ? (
          <button
            type="button"
            onClick={() => onChange(null)}
            title={resetLabel}
            className="inline-flex items-center gap-1 rounded border border-oled-border bg-oled-bg px-1.5 py-0.5 text-3xs text-zinc-400 hover:text-zinc-100"
          >
            <RotateCcw className="h-2.5 w-2.5" />
            <span>{resetLabel}</span>
          </button>
        ) : (
          <span className="font-mono text-3xs text-zinc-500">{resetLabel}</span>
        )}
        <input
          id={id}
          type="color"
          value={shown}
          onChange={(e) => onChange(e.target.value)}
          className="h-6 w-9 cursor-pointer rounded border border-oled-border bg-transparent p-0"
        />
      </span>
    </div>
  );
}

/**
 * Live visual side-panel editor for colors, fonts, navigation tabs, cards and layout.
 * Every adjustment updates the running launcher behind the panel in real time, and can be
 * saved to the themes folder or exported directly as a `.kanso-theme.json` file.
 */
export function ThemeEditor({
  baseTheme,
  isTopmost = true,
  onPreview,
  onSave,
  onClose,
}: ThemeEditorProps) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<Theme | null>(baseTheme);
  const [activeTab, setActiveTab] = useState<EditorTab>("colors");
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [exportNotice, setExportNotice] = useState<string | null>(null);
  /**
   * A duration being typed that is not a whole number yet (a fraction, a lone point or minus):
   * shown as typed until its field is left.
   */
  const [transitionText, setTransitionText] = useState<string | null>(null);

  const baseId = baseTheme?.id ?? null;
  useEffect(() => {
    if (!baseTheme) {
      setDraft(null);
      return;
    }
    setDraft(
      isBuiltinTheme(baseTheme)
        ? { ...baseTheme, name: t("theme.copyOf", { name: baseTheme.name }), author: "" }
        : baseTheme
    );
    setError(null);
    setExportNotice(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [baseId]);

  useEffect(() => {
    if (!baseId || !isTopmost) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [baseId, isTopmost, onClose]);

  if (!baseTheme || !draft) return null;

  const update = (next: Theme) => {
    setDraft(next);
    setExportNotice(null);
    onPreview(next);
  };
  const setColor = (key: keyof ThemeColors, value: string) =>
    update({ ...draft, colors: { ...draft.colors, [key]: value } });
  const setNav = (patch: Partial<ThemeNav>) => {
    const nextNav = { ...draft.nav, ...patch };
    if (!nextNav.tabIcons && !nextNav.tabLabels) {
      nextNav.tabLabels = true;
    }
    update({ ...draft, nav: nextNav });
  };
  const setCards = (patch: Partial<ThemeCards>) =>
    update({ ...draft, cards: { ...draft.cards, ...patch } });
  const setLayout = (patch: Partial<ThemeLayout>) =>
    update({ ...draft, layout: { ...draft.layout, ...patch } });
  const setDetail = (patch: Partial<ThemeDetail>) =>
    update({ ...draft, detail: { ...draft.detail, ...patch } });
  const setEffects = (patch: Partial<ThemeEffects>) =>
    update({ ...draft, effects: { ...draft.effects, ...patch } });

  const canOverwrite = !isBuiltinTheme(baseTheme);
  const themeFonts = [...new Set(draft.fontFiles.map((file) => file.family))];

  const save = async (replaceId: string | null) => {
    if (!draft.name.trim()) {
      setError(t("theme.nameRequired"));
      return;
    }
    setIsSaving(true);
    setError(null);
    try {
      await onSave({ ...draft, name: draft.name.trim() }, replaceId);
    } catch (err) {
      setError(typeof err === "string" ? err : t("theme.error"));
    } finally {
      setIsSaving(false);
    }
  };

  const handleExportJson = async () => {
    setError(null);
    try {
      const ok = await exportThemeToFile({
        ...draft,
        name: draft.name.trim() || baseTheme.name,
      });
      if (ok) setExportNotice(t("theme.exported"));
    } catch (err) {
      setError(typeof err === "string" ? err : t("theme.error"));
    }
  };

  const fieldClass =
    "w-full rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none";
  const labelClass = "block text-2xs font-medium text-zinc-300";
  const legendClass =
    "pb-1 text-3xs font-semibold uppercase tracking-[0.12em] text-zinc-500";

  const editorTabs: [EditorTab, MessageKey][] = [
    ["colors", "theme.ed.tabColors"],
    ["fonts", "theme.ed.tabFonts"],
    ["nav", "theme.ed.tabNav"],
    ["layout", "theme.ed.tabLayout"],
  ];

  return (
    <aside
      role="dialog"
      aria-labelledby="theme-editor-title"
      className="below-header fixed bottom-0 right-0 z-[53] flex w-[23rem] max-w-full flex-col border-l border-oled-border bg-oled-surface shadow-2xl"
    >
      <div className="flex shrink-0 items-start justify-between gap-3 border-b border-oled-border px-5 py-3.5">
        <div>
          <h2 id="theme-editor-title" className="text-sm font-semibold text-zinc-100">
            {t("theme.editorTitle")}
          </h2>
          <p className="mt-0.5 text-2xs leading-snug text-zinc-400">
            {t("theme.editorHint")}
          </p>
        </div>
        <button
          id="close-theme-editor-button"
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-lg p-1.5 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-100"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      {/* Section tabs */}
      <div
        role="tablist"
        className="grid shrink-0 grid-cols-4 gap-1 border-b border-oled-border bg-oled-bg/50 px-3 py-2"
      >
        {editorTabs.map(([id, key]) => {
          const selected = activeTab === id;
          return (
            <button
              key={id}
              id={`theme-editor-tab-${id}`}
              type="button"
              role="tab"
              aria-selected={selected}
              onClick={() => setActiveTab(id)}
              className={`truncate rounded-md px-2 py-1 text-2xs font-medium transition-colors ${
                selected
                  ? "bg-oled-elevated text-zinc-100"
                  : "text-zinc-400 hover:text-zinc-200"
              }`}
            >
              {t(key)}
            </button>
          );
        })}
      </div>

      <div className="scroll-area min-h-0 flex-1 space-y-5 overflow-y-auto px-5 py-4">
        {error && (
          <div
            role="alert"
            className="select-text rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-200"
          >
            {error}
          </div>
        )}
        {exportNotice && (
          <div
            role="status"
            className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-200"
          >
            {exportNotice}
          </div>
        )}

        {/* Always-accessible theme identity on Colors tab */}
        {activeTab === "colors" && (
          <>
            <div className="space-y-3">
              <div className="space-y-1">
                <label htmlFor="theme-name-input" className={labelClass}>
                  {t("theme.name")}
                </label>
                <input
                  id="theme-name-input"
                  type="text"
                  maxLength={60}
                  value={draft.name}
                  onChange={(e) => update({ ...draft, name: e.target.value })}
                  className={fieldClass}
                />
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div className="space-y-1">
                  <label htmlFor="theme-author-input" className={labelClass}>
                    {t("theme.author")}
                  </label>
                  <input
                    id="theme-author-input"
                    type="text"
                    maxLength={60}
                    value={draft.author}
                    onChange={(e) => update({ ...draft, author: e.target.value })}
                    className={fieldClass}
                  />
                </div>
                <div className="space-y-1">
                  <span className={labelClass}>{t("theme.scheme")}</span>
                  <div
                    role="group"
                    aria-label={t("theme.scheme")}
                    className="flex rounded-lg border border-oled-border bg-oled-bg p-0.5"
                  >
                    {(["dark", "light"] as const).map((scheme) => (
                      <button
                        key={scheme}
                        id={`theme-scheme-${scheme}`}
                        type="button"
                        onClick={() => update({ ...draft, colorScheme: scheme })}
                        aria-pressed={draft.colorScheme === scheme}
                        className={`flex-1 rounded-md px-2 py-1 text-xs font-medium transition-colors ${
                          draft.colorScheme === scheme
                            ? "bg-oled-elevated text-zinc-100"
                            : "text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        {t(scheme === "dark" ? "theme.schemeDark" : "theme.schemeLight")}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
              <div className="space-y-1">
                <label htmlFor="theme-description-input" className={labelClass}>
                  {t("theme.description")}
                </label>
                <input
                  id="theme-description-input"
                  type="text"
                  maxLength={240}
                  value={draft.description}
                  onChange={(e) => update({ ...draft, description: e.target.value })}
                  className={fieldClass}
                />
              </div>
            </div>

            <fieldset className="space-y-2">
              <legend className={legendClass}>{t("theme.colors")}</legend>
              {THEME_COLOR_TOKENS.map(([key]) => (
                <label
                  key={key}
                  className="flex items-center justify-between gap-3 text-xs text-zinc-300"
                >
                  <span className="min-w-0 truncate">
                    {t(`theme.color.${key}` as MessageKey)}
                  </span>
                  <span className="flex shrink-0 items-center gap-2">
                    <span className="font-mono text-3xs text-zinc-500">
                      {toColorInputValue(draft.colors[key])}
                    </span>
                    <input
                      id={`theme-color-${key}`}
                      type="color"
                      value={toColorInputValue(draft.colors[key])}
                      onChange={(e) => setColor(key, e.target.value)}
                      className="h-6 w-9 cursor-pointer rounded border border-oled-border bg-transparent p-0"
                    />
                  </span>
                </label>
              ))}
            </fieldset>
          </>
        )}

        {activeTab === "fonts" && (
          <fieldset className="space-y-3">
            <legend className={legendClass}>{t("theme.fonts")}</legend>
            <FontPicker
              id="theme-font-body"
              label={t("theme.fontBody")}
              value={draft.fontFamily}
              defaultLabel={t("theme.fontDefault")}
              themeFonts={themeFonts}
              onChange={(fontFamily) => update({ ...draft, fontFamily })}
            />
            <FontPicker
              id="theme-font-heading"
              label={t("theme.fontHeading")}
              value={draft.typography.headingFont}
              defaultLabel={t("theme.fontSameAsBody")}
              themeFonts={themeFonts}
              onChange={(headingFont) =>
                update({ ...draft, typography: { ...draft.typography, headingFont } })
              }
            />
          </fieldset>
        )}

        {activeTab === "nav" && (
          <div className="space-y-4">
            <div className="space-y-1">
              <label htmlFor="theme-nav-position" className={labelClass}>
                {t("theme.ed.pagesPosition")}
              </label>
              <select
                id="theme-nav-position"
                value={draft.nav.pagesPosition}
                onChange={(e) => setNav({ pagesPosition: e.target.value as PagesPosition })}
                className={fieldClass}
              >
                <option value="top">{t("theme.ed.posTop")}</option>
                <option value="bottom">{t("theme.ed.posBottom")}</option>
                <option value="sidebarTop">{t("theme.ed.posSidebarTop")}</option>
                <option value="sidebarBottom">{t("theme.ed.posSidebarBottom")}</option>
              </select>
            </div>

            {(draft.nav.pagesPosition === "top" || draft.nav.pagesPosition === "bottom") && (
              <div className="grid grid-cols-2 gap-2.5">
                <div className="space-y-1">
                  <label htmlFor="theme-nav-align" className={labelClass}>
                    {t("theme.ed.pagesAlign")}
                  </label>
                  <select
                    id="theme-nav-align"
                    value={draft.nav.pagesAlign}
                    onChange={(e) => setNav({ pagesAlign: e.target.value as PagesAlign })}
                    className={fieldClass}
                  >
                    <option value="left">{t("theme.ed.alignLeft")}</option>
                    <option value="center">{t("theme.ed.alignCenter")}</option>
                    <option value="right">{t("theme.ed.alignRight")}</option>
                  </select>
                </div>

                <div className="space-y-1">
                  <label htmlFor="theme-nav-bar-bg" className={labelClass}>
                    {t("theme.ed.tabBarBg")}
                  </label>
                  <select
                    id="theme-nav-bar-bg"
                    value={draft.nav.tabBarBackground}
                    onChange={(e) =>
                      setNav({ tabBarBackground: e.target.value as TabBarBackground })
                    }
                    className={fieldClass}
                  >
                    <option value="none">{t("theme.ed.bgNone")}</option>
                    <option value="surface">{t("theme.ed.bgSurface")}</option>
                    <option value="glass">{t("theme.ed.bgGlass")}</option>
                    <option value="pill">{t("theme.ed.bgFloating")}</option>
                  </select>
                </div>
              </div>
            )}

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label htmlFor="theme-nav-style" className={labelClass}>
                  {t("theme.ed.tabStyle")}
                </label>
                <select
                  id="theme-nav-style"
                  value={draft.nav.tabStyle}
                  onChange={(e) => setNav({ tabStyle: e.target.value as TabStyle })}
                  className={fieldClass}
                >
                  <option value="frame">{t("theme.ed.styleFrame")}</option>
                  <option value="pill">{t("theme.ed.stylePill")}</option>
                  <option value="underline">{t("theme.ed.styleUnderline")}</option>
                  <option value="filled">{t("theme.ed.styleSolid")}</option>
                  <option value="minimal">{t("theme.ed.styleMinimal")}</option>
                </select>
              </div>

              <div className="space-y-1">
                <label htmlFor="theme-nav-anim" className={labelClass}>
                  {t("theme.ed.tabAnimation")}
                </label>
                <select
                  id="theme-nav-anim"
                  value={draft.nav.tabAnimation}
                  onChange={(e) => setNav({ tabAnimation: e.target.value as TabAnimation })}
                  className={fieldClass}
                >
                  <option value="wave">{t("theme.ed.animWave")}</option>
                  <option value="pulse">{t("theme.ed.animPulse")}</option>
                  <option value="shimmer">{t("theme.ed.animShimmer")}</option>
                  <option value="none">{t("theme.ed.animNone")}</option>
                </select>
              </div>
            </div>

            <div className="space-y-2.5 rounded-lg border border-oled-border bg-oled-bg/50 p-3">
              <div className="space-y-1">
                <div className="flex justify-between text-2xs text-zinc-300">
                  <label htmlFor="theme-nav-rest-opacity">{t("theme.ed.tabRestOpacity")}</label>
                  <span className="font-mono text-zinc-500">
                    {Math.round(draft.nav.tabRestOpacity * 100)}%
                  </span>
                </div>
                <input
                  id="theme-nav-rest-opacity"
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={draft.nav.tabRestOpacity}
                  onChange={(e) => setNav({ tabRestOpacity: Number(e.target.value) })}
                  className="w-full accent-accent"
                />
              </div>

              <div className="space-y-1">
                <div className="flex justify-between text-2xs text-zinc-300">
                  <label htmlFor="theme-nav-glow">{t("theme.ed.tabGlow")}</label>
                  <span className="font-mono text-zinc-500">
                    {Math.round(draft.nav.tabGlow * 100)}%
                  </span>
                </div>
                <input
                  id="theme-nav-glow"
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={draft.nav.tabGlow}
                  onChange={(e) => setNav({ tabGlow: Number(e.target.value) })}
                  className="w-full accent-accent"
                />
              </div>

              {draft.nav.tabAnimation !== "none" && (
                <div className="space-y-1">
                  <div className="flex justify-between text-2xs text-zinc-300">
                    <label htmlFor="theme-nav-speed">{t("theme.ed.tabAnimSpeed")}</label>
                    <span className="font-mono text-zinc-500">{draft.nav.tabAnimationSpeed}s</span>
                  </div>
                  <input
                    id="theme-nav-speed"
                    type="range"
                    min={1.5}
                    max={15}
                    step={0.5}
                    value={draft.nav.tabAnimationSpeed}
                    onChange={(e) => setNav({ tabAnimationSpeed: Number(e.target.value) })}
                    className="w-full accent-accent"
                  />
                </div>
              )}
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label htmlFor="theme-nav-transition" className={labelClass}>
                  {t("theme.ed.tabTransition")}
                </label>
                <select
                  id="theme-nav-transition"
                  value={draft.nav.tabTransition}
                  onChange={(e) => setNav({ tabTransition: e.target.value as TabTransition })}
                  className={fieldClass}
                >
                  <option value="fade">{t("theme.ed.transFade")}</option>
                  <option value="slide">{t("theme.ed.transSlide")}</option>
                  <option value="none">{t("theme.ed.transNone")}</option>
                </select>
              </div>
              <div className="space-y-1">
                <label htmlFor="theme-nav-transition-ms" className={labelClass}>
                  {t("theme.ed.tabTransitionMs")}
                </label>
                <input
                  id="theme-nav-transition-ms"
                  type="number"
                  min={0}
                  max={1000}
                  step={20}
                  value={transitionText ?? draft.nav.tabTransitionMs}
                  onChange={(e) => {
                    const held = Math.max(0, Math.min(1000, Number(e.target.value) || 0));
                    setTransitionText(Number.isInteger(held) && e.target.value !== "" ? null : e.target.value);
                    // A whole number: what the backend takes for this field
                    setNav({ tabTransitionMs: Math.round(held) });
                  }}
                  onBlur={() => setTransitionText(null)}
                  className={fieldClass}
                />
              </div>
            </div>

            {(() => {
              const autoNavPagesHex =
                draft.layout.navPages === "accent"
                  ? draft.colors.accent
                  : draft.layout.navPages === "text"
                    ? draft.colors.text
                    : draft.layout.navPages === "muted"
                      ? draft.colors.textFaint
                      : draft.colors.accentSecondary;
              return (
                <div className="space-y-2 rounded-lg border border-oled-border bg-oled-bg/50 p-3">
                  <OptionalColorField
                    id="theme-nav-frame-color"
                    label={t("theme.ed.tabFrameColor")}
                    value={draft.nav.tabFrameColor}
                    fallbackHex={autoNavPagesHex}
                    resetLabel={t("theme.ed.resetAuto")}
                    onChange={(tabFrameColor) => setNav({ tabFrameColor })}
                  />
                  <OptionalColorField
                    id="theme-nav-frame-accent"
                    label={t("theme.ed.tabFrameAccent")}
                    value={draft.nav.tabFrameAccent}
                    fallbackHex={draft.colors.accent}
                    resetLabel={t("theme.ed.resetAuto")}
                    onChange={(tabFrameAccent) => setNav({ tabFrameAccent })}
                  />
                  <OptionalColorField
                    id="theme-nav-hover-color"
                    label={t("theme.ed.tabHoverColor")}
                    value={draft.nav.tabHoverColor}
                    fallbackHex={autoNavPagesHex}
                    resetLabel={t("theme.ed.resetAuto")}
                    onChange={(tabHoverColor) => setNav({ tabHoverColor })}
                  />
                </div>
              );
            })()}

            <div className="space-y-1.5">
              {(
                [
                  ["tabIcons", "theme.ed.tabIcons"],
                  ["tabLabels", "theme.ed.tabLabels"],
                  ["tabCounts", "theme.ed.tabCounts"],
                ] as const
              ).map(([key, labelKey]) => (
                <label
                  key={key}
                  className="flex items-center justify-between rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs text-zinc-300"
                >
                  <span>{t(labelKey)}</span>
                  <input
                    type="checkbox"
                    checked={draft.nav[key]}
                    onChange={(e) => setNav({ [key]: e.target.checked })}
                    className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </label>
              ))}
            </div>
          </div>
        )}

        {activeTab === "layout" && (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label htmlFor="theme-card-shape" className={labelClass}>
                  {t("theme.ed.cardShape")}
                </label>
                <select
                  id="theme-card-shape"
                  value={draft.cards.shape}
                  onChange={(e) =>
                    setCards({ shape: e.target.value as ThemeCards["shape"] })
                  }
                  className={fieldClass}
                >
                  <option value="rounded">{t("theme.ed.shapeRounded")}</option>
                  <option value="cut">{t("theme.ed.shapeCut")}</option>
                  <option value="slant">{t("theme.ed.shapeSharp")}</option>
                </select>
              </div>

              <div className="space-y-1">
                <label htmlFor="theme-card-aspect" className={labelClass}>
                  {t("theme.ed.cardAspect")}
                </label>
                <select
                  id="theme-card-aspect"
                  value={draft.cards.aspect}
                  onChange={(e) =>
                    setCards({ aspect: e.target.value as ThemeCards["aspect"] })
                  }
                  className={fieldClass}
                >
                  <option value="2:3">2:3</option>
                  <option value="3:4">3:4</option>
                  <option value="4:5">4:5</option>
                  <option value="1:1">1:1</option>
                </select>
              </div>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label htmlFor="theme-card-caption" className={labelClass}>
                  {t("theme.ed.cardCaption")}
                </label>
                <select
                  id="theme-card-caption"
                  value={draft.cards.caption}
                  onChange={(e) =>
                    setCards({ caption: e.target.value as ThemeCards["caption"] })
                  }
                  className={fieldClass}
                >
                  <option value="below">{t("theme.ed.captionBelow")}</option>
                  <option value="overlay">{t("theme.ed.captionOverlay")}</option>
                  <option value="hover">{t("theme.ed.captionHover")}</option>
                  <option value="none">{t("theme.ed.hoverNone")}</option>
                </select>
              </div>

              <div className="space-y-1">
                <label htmlFor="theme-card-hover" className={labelClass}>
                  {t("theme.ed.cardHover")}
                </label>
                <select
                  id="theme-card-hover"
                  value={draft.cards.hover}
                  onChange={(e) =>
                    setCards({ hover: e.target.value as ThemeCards["hover"] })
                  }
                  className={fieldClass}
                >
                  <option value="lift">{t("theme.ed.hoverLift")}</option>
                  <option value="glow">{t("theme.ed.hoverGlow")}</option>
                  <option value="zoom">{t("theme.ed.hoverZoom")}</option>
                  <option value="none">{t("theme.ed.hoverNone")}</option>
                </select>
              </div>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label htmlFor="theme-card-shadow" className={labelClass}>
                  {t("theme.ed.cardShadow")}
                </label>
                <select
                  id="theme-card-shadow"
                  value={draft.cards.shadow}
                  onChange={(e) =>
                    setCards({ shadow: e.target.value as ThemeCards["shadow"] })
                  }
                  className={fieldClass}
                >
                  <option value="none">{t("theme.ed.shadowNone")}</option>
                  <option value="soft">{t("theme.ed.shadowSoft")}</option>
                  <option value="strong">{t("theme.ed.shadowDeep")}</option>
                  <option value="glow">{t("theme.ed.hoverGlow")}</option>
                </select>
              </div>

              <div className="space-y-1">
                <label htmlFor="theme-sidebar-side" className={labelClass}>
                  {t("theme.ed.sidebarSide")}
                </label>
                <select
                  id="theme-sidebar-side"
                  value={draft.layout.sidebarSide}
                  onChange={(e) =>
                    setLayout({ sidebarSide: e.target.value as ThemeLayout["sidebarSide"] })
                  }
                  className={fieldClass}
                >
                  <option value="left">{t("theme.ed.sideLeft")}</option>
                  <option value="right">{t("theme.ed.sideRight")}</option>
                </select>
              </div>
            </div>

            <div className="space-y-2.5 rounded-lg border border-oled-border bg-oled-bg/50 p-3">
              <div className="space-y-1">
                <div className="flex justify-between text-2xs text-zinc-300">
                  <label htmlFor="theme-card-min-width">{t("theme.ed.cardMinWidth")}</label>
                  <span className="font-mono text-zinc-500">{draft.layout.cardMinWidth}px</span>
                </div>
                <input
                  id="theme-card-min-width"
                  type="range"
                  min={130}
                  max={280}
                  step={5}
                  value={draft.layout.cardMinWidth}
                  onChange={(e) => setLayout({ cardMinWidth: Number(e.target.value) })}
                  className="w-full accent-accent"
                />
              </div>

              <div className="space-y-1">
                <div className="flex justify-between text-2xs text-zinc-300">
                  <label htmlFor="theme-card-radius">{t("theme.ed.cardRadius")}</label>
                  <span className="font-mono text-zinc-500">{draft.layout.cardRadius}px</span>
                </div>
                <input
                  id="theme-card-radius"
                  type="range"
                  min={0}
                  max={28}
                  step={1}
                  value={draft.layout.cardRadius}
                  onChange={(e) => setLayout({ cardRadius: Number(e.target.value) })}
                  className="w-full accent-accent"
                />
              </div>

              <div className="space-y-1">
                <div className="flex justify-between text-2xs text-zinc-300">
                  <label htmlFor="theme-grid-gap">{t("theme.ed.gridGap")}</label>
                  <span className="font-mono text-zinc-500">{draft.layout.gridGap}px</span>
                </div>
                <input
                  id="theme-grid-gap"
                  type="range"
                  min={8}
                  max={32}
                  step={2}
                  value={draft.layout.gridGap}
                  onChange={(e) => setLayout({ gridGap: Number(e.target.value) })}
                  className="w-full accent-accent"
                />
              </div>
            </div>

            <div className="space-y-2.5 rounded-lg border border-oled-border bg-oled-bg/50 p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-zinc-400">
                {t("theme.ed.lightSection")}
              </p>

              <div className="space-y-1">
                <label htmlFor="theme-ambient-light" className={labelClass}>
                  {t("theme.ed.ambientLight")}
                </label>
                <select
                  id="theme-ambient-light"
                  value={draft.effects.ambientLight}
                  onChange={(e) =>
                    setEffects({ ambientLight: e.target.value as AmbientLight })
                  }
                  className={fieldClass}
                >
                  <option value="none">{t("theme.ed.lightNone")}</option>
                  <option value="prism">{t("theme.ed.lightPrism")}</option>
                  <option value="aurora">{t("theme.ed.lightAurora")}</option>
                  <option value="halo">{t("theme.ed.lightHalo")}</option>
                </select>
              </div>

              {draft.effects.ambientLight !== "none" && (
                <div className="space-y-1">
                  <div className="flex justify-between text-2xs text-zinc-300">
                    <label htmlFor="theme-light-intensity">{t("theme.ed.lightIntensity")}</label>
                    <span className="font-mono text-zinc-500">
                      {Math.round(draft.effects.lightIntensity * 100)}%
                    </span>
                  </div>
                  <input
                    id="theme-light-intensity"
                    type="range"
                    min={0}
                    max={1}
                    step={0.02}
                    value={draft.effects.lightIntensity}
                    onChange={(e) => setEffects({ lightIntensity: Number(e.target.value) })}
                    className="w-full accent-accent"
                  />
                </div>
              )}

              <div className="space-y-1">
                <div className="flex justify-between text-2xs text-zinc-300">
                  <label htmlFor="theme-surface-glow">{t("theme.ed.surfaceGlow")}</label>
                  <span className="font-mono text-zinc-500">
                    {Math.round(draft.effects.surfaceGlow * 100)}%
                  </span>
                </div>
                <input
                  id="theme-surface-glow"
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={draft.effects.surfaceGlow}
                  onChange={(e) => setEffects({ surfaceGlow: Number(e.target.value) })}
                  className="w-full accent-accent"
                />
              </div>

              <label className="flex items-center justify-between pt-0.5 text-xs text-zinc-300">
                <span>{t("theme.ed.cardSheen")}</span>
                <input
                  id="theme-card-sheen"
                  type="checkbox"
                  checked={draft.effects.cardSheen}
                  onChange={(e) => setEffects({ cardSheen: e.target.checked })}
                  className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                />
              </label>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label htmlFor="theme-detail-layout" className={labelClass}>
                  {t("theme.ed.detailLayout")}
                </label>
                <select
                  id="theme-detail-layout"
                  value={draft.detail.layout}
                  onChange={(e) =>
                    setDetail({ layout: e.target.value as ThemeDetail["layout"] })
                  }
                  className={fieldClass}
                >
                  <option value="bento">{t("theme.ed.detailBento")}</option>
                  <option value="sheet">{t("theme.ed.detailSheet")}</option>
                </select>
              </div>

              <div className="space-y-1">
                <label htmlFor="theme-detail-tiles" className={labelClass}>
                  {t("theme.ed.detailTiles")}
                </label>
                <select
                  id="theme-detail-tiles"
                  value={draft.detail.tiles}
                  onChange={(e) =>
                    setDetail({ tiles: e.target.value as ThemeDetail["tiles"] })
                  }
                  className={fieldClass}
                >
                  <option value="filled">{t("theme.ed.tilesFilled")}</option>
                  <option value="glass">{t("theme.ed.tilesGlass")}</option>
                  <option value="outlined">{t("theme.ed.tilesOutlined")}</option>
                </select>
              </div>
            </div>

            <div className="space-y-2 rounded-lg border border-oled-border bg-oled-bg/50 p-3">
              <div className="space-y-1">
                <label htmlFor="theme-library-sort" className={labelClass}>
                  {t("theme.ed.librarySort")}
                </label>
                <select
                  id="theme-library-sort"
                  value={draft.library.defaultSort}
                  onChange={(e) =>
                    update({
                      ...draft,
                      library: {
                        ...draft.library,
                        defaultSort: e.target.value as LibrarySort,
                      },
                    })
                  }
                  className={fieldClass}
                >
                  <option value="title">{t("sort.title")}</option>
                  <option value="recent">{t("sort.recent")}</option>
                  <option value="playtime">{t("sort.playtime")}</option>
                  <option value="launches">{t("sort.launches")}</option>
                  <option value="achievements">{t("sort.achievements")}</option>
                </select>
              </div>

              <label className="flex items-center justify-between pt-1 text-xs text-zinc-300">
                <span>{t("theme.ed.libraryShowSort")}</span>
                <input
                  type="checkbox"
                  checked={draft.library.showSort}
                  onChange={(e) =>
                    update({
                      ...draft,
                      library: { ...draft.library, showSort: e.target.checked },
                    })
                  }
                  className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                />
              </label>

              <label className="flex items-center justify-between pt-1 text-xs text-zinc-300">
                <span>{t("theme.ed.libraryShowExport")}</span>
                <input
                  type="checkbox"
                  checked={draft.library.showExport}
                  onChange={(e) =>
                    update({
                      ...draft,
                      library: { ...draft.library, showExport: e.target.checked },
                    })
                  }
                  className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                />
              </label>

              <label className="flex items-center justify-between pt-1 text-xs text-zinc-300">
                <span>{t("theme.ed.libraryShowAddGame")}</span>
                <input
                  type="checkbox"
                  checked={draft.library.showAddGame}
                  onChange={(e) =>
                    update({
                      ...draft,
                      library: { ...draft.library, showAddGame: e.target.checked },
                    })
                  }
                  className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                />
              </label>

              <div className="mt-2 space-y-2 border-t border-oled-border pt-2.5">
                <p className="text-[11px] font-medium uppercase tracking-wide text-zinc-400">
                  {t("theme.ed.statsSection")}
                </p>
                <div className="space-y-1">
                  <label htmlFor="theme-stats-default-range" className={labelClass}>
                    {t("theme.ed.statsDefaultRange")}
                  </label>
                  <select
                    id="theme-stats-default-range"
                    value={draft.stats.defaultRange}
                    onChange={(e) =>
                      update({
                        ...draft,
                        stats: {
                          ...draft.stats,
                          defaultRange: e.target.value as "weeks" | "year",
                        },
                      })
                    }
                    className={fieldClass}
                  >
                    <option value="weeks">{t("stats.rangeWeeks")}</option>
                    <option value="year">{t("stats.rangeYear")}</option>
                  </select>
                </div>

                <label className="flex items-center justify-between text-xs text-zinc-300">
                  <span>{t("theme.ed.statsShowHeatmap")}</span>
                  <input
                    type="checkbox"
                    checked={draft.stats.showHeatmap}
                    onChange={(e) =>
                      update({
                        ...draft,
                        stats: { ...draft.stats, showHeatmap: e.target.checked },
                      })
                    }
                    className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </label>

                <label className="flex items-center justify-between text-xs text-zinc-300">
                  <span>{t("theme.ed.statsShowStreaks")}</span>
                  <input
                    type="checkbox"
                    checked={draft.stats.showStreaks}
                    onChange={(e) =>
                      update({
                        ...draft,
                        stats: { ...draft.stats, showStreaks: e.target.checked },
                      })
                    }
                    className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </label>

                <div className="flex items-center justify-between gap-2 text-xs text-zinc-300">
                  <label htmlFor="theme-stats-heatmap-color">{t("theme.ed.statsHeatmapColor")}</label>
                  <div className="flex items-center gap-1.5">
                    <input
                      id="theme-stats-heatmap-color"
                      type="color"
                      value={toColorInputValue(draft.stats.heatmapColor ?? draft.colors.accent)}
                      onChange={(e) =>
                        update({
                          ...draft,
                          stats: { ...draft.stats, heatmapColor: e.target.value },
                        })
                      }
                      className="h-6 w-8 cursor-pointer rounded border border-oled-border bg-transparent p-0"
                    />
                    {draft.stats.heatmapColor && (
                      <button
                        type="button"
                        onClick={() =>
                          update({
                            ...draft,
                            stats: { ...draft.stats, heatmapColor: null },
                          })
                        }
                        className="rounded border border-oled-border px-1.5 py-0.5 text-[11px] text-zinc-400 hover:text-zinc-200"
                      >
                        {t("theme.ed.resetColor")}
                      </button>
                    )}
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}

        <p className="text-2xs leading-relaxed text-zinc-500">{t("theme.editorScope")}</p>
      </div>

      <div className="flex shrink-0 flex-col gap-2 border-t border-oled-border px-5 py-3.5">
        {canOverwrite && (
          <button
            id="theme-save-changes-button"
            type="button"
            disabled={isSaving}
            onClick={() => void save(baseTheme.id)}
            className="inline-flex items-center justify-center gap-1.5 rounded-lg bg-accent px-4 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-60"
          >
            <Check className="h-3.5 w-3.5" />
            <span>{t("theme.saveChanges")}</span>
          </button>
        )}
        <div className="flex gap-2">
          <button
            id="theme-save-new-button"
            type="button"
            disabled={isSaving}
            onClick={() => void save(null)}
            className={`flex-1 ${
              canOverwrite
                ? "rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600 disabled:opacity-60"
                : "inline-flex items-center justify-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-60"
            }`}
          >
            {t("theme.saveAsNew")}
          </button>
          <button
            id="theme-export-draft-button"
            type="button"
            onClick={() => void handleExportJson()}
            className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600"
          >
            <Upload className="h-3.5 w-3.5 text-accent" />
            <span>{t("theme.ed.exportJson")}</span>
          </button>
        </div>
      </div>
    </aside>
  );
}
