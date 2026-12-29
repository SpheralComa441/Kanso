import { useEffect, useMemo, useState } from "react";
import { Bookmark, Check, X } from "lucide-react";
import { useI18n } from "../i18n";
import {
  GAME_STATUSES,
  LIBRARY_SORTS,
  canonicalGenreKey,
  countSmartCollection,
  genreKey,
  slugifyCollectionId,
} from "../lib/library";
import { PLATFORM_ORDER, platformLabel } from "../lib/platforms";
import type {
  CollectionMatchMode,
  CustomCollection,
  DetectedGame,
  GameSource,
  LibrarySort,
} from "../types/game";
import { STATUS_LABEL_KEYS } from "./StatusIcon";

export interface SmartCollectionModalProps {
  isOpen: boolean;
  initialCollection: CustomCollection | null;
  defaultSort: LibrarySort;
  games: DetectedGame[];
  emulatedGames: DetectedGame[];
  allGames: DetectedGame[];
  knownGenres: readonly { key: string; label: string }[];
  knownTags: readonly { key: string; label: string }[];
  existingIds: readonly string[];
  installedOnly: boolean;
  isTopmost?: boolean;
  zIndex?: number;
  onClose: () => void;
  onSave: (collection: CustomCollection, isEdit: boolean) => void;
}

const BASE_COLLECTIONS = ["all", "favorites", "recent", "notInstalled", "hidden"] as const;

const SORT_KEYS: Record<LibrarySort, "sort.title" | "sort.recent" | "sort.playtime" | "sort.launches" | "sort.achievements"> = {
  title: "sort.title",
  recent: "sort.recent",
  playtime: "sort.playtime",
  launches: "sort.launches",
  achievements: "sort.achievements",
};

export function SmartCollectionModal({
  isOpen,
  initialCollection,
  defaultSort,
  games,
  emulatedGames,
  allGames,
  knownGenres,
  knownTags,
  existingIds,
  installedOnly,
  isTopmost = true,
  zIndex = 53,
  onClose,
  onSave,
}: SmartCollectionModalProps) {
  const { t } = useI18n();
  const isEdit = initialCollection !== null;

  const [name, setName] = useState("");
  const [collection, setCollection] = useState<CustomCollection["collection"]>("all");
  const [matchMode, setMatchMode] = useState<CollectionMatchMode>("all");
  const [platforms, setPlatforms] = useState<string[]>([]);
  const [excludePlatforms, setExcludePlatforms] = useState<string[]>([]);
  const [genres, setGenres] = useState<string[]>([]);
  const [genresMode, setGenresMode] = useState<CollectionMatchMode>("any");
  const [tags, setTags] = useState<string[]>([]);
  const [tagsMode, setTagsMode] = useState<CollectionMatchMode>("any");
  const [tagFilterQuery, setTagFilterQuery] = useState("");
  const [status, setStatus] = useState<string | null>(null);
  const [excludeStatuses, setExcludeStatuses] = useState<string[]>([]);
  const [minHours, setMinHours] = useState("");
  const [maxHours, setMaxHours] = useState("");
  const [neverPlayed, setNeverPlayed] = useState<boolean | null>(null);
  const [installed, setInstalled] = useState<boolean | null>(null);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<LibrarySort | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    if (initialCollection) {
      setName(initialCollection.name);
      setCollection(initialCollection.collection);
      setMatchMode(initialCollection.matchMode ?? "all");
      setPlatforms(
        initialCollection.platforms && initialCollection.platforms.length > 0
          ? [...initialCollection.platforms]
          : initialCollection.platform
            ? [initialCollection.platform]
            : []
      );
      setExcludePlatforms([...(initialCollection.excludePlatforms ?? [])]);
      setGenres(
        initialCollection.genres && initialCollection.genres.length > 0
          ? [...initialCollection.genres]
          : initialCollection.genre
            ? [initialCollection.genre]
            : []
      );
      setGenresMode(initialCollection.genresMode ?? "any");
      setTags(
        initialCollection.tags && initialCollection.tags.length > 0
          ? [...initialCollection.tags]
          : initialCollection.tag
            ? [initialCollection.tag]
            : []
      );
      setTagsMode(initialCollection.tagsMode ?? "any");
      setStatus(initialCollection.status);
      setExcludeStatuses([...(initialCollection.excludeStatuses ?? [])]);
      setMinHours(
        initialCollection.minPlaytimeMinutes != null
          ? String(Math.round((initialCollection.minPlaytimeMinutes / 60) * 10) / 10)
          : ""
      );
      setMaxHours(
        initialCollection.maxPlaytimeMinutes != null
          ? String(Math.round((initialCollection.maxPlaytimeMinutes / 60) * 10) / 10)
          : ""
      );
      setNeverPlayed(initialCollection.neverPlayed ?? null);
      setInstalled(initialCollection.installed ?? null);
      setQuery(initialCollection.query);
      setSort(initialCollection.sort);
    } else {
      setName("");
      setCollection("all");
      setMatchMode("all");
      setPlatforms([]);
      setExcludePlatforms([]);
      setGenres([]);
      setGenresMode("any");
      setTags([]);
      setTagsMode("any");
      setStatus(null);
      setExcludeStatuses([]);
      setMinHours("");
      setMaxHours("");
      setNeverPlayed(null);
      setInstalled(null);
      setQuery("");
      setSort(null);
    }
    setTagFilterQuery("");
  }, [isOpen, initialCollection]);

  useEffect(() => {
    if (!isOpen || !isTopmost) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, isTopmost, onClose]);

  const parsedMinMinutes = useMemo(() => {
    const n = Number(minHours);
    return minHours.trim() && Number.isFinite(n) && n >= 0 ? Math.round(n * 60) : null;
  }, [minHours]);

  const parsedMaxMinutes = useMemo(() => {
    const n = Number(maxHours);
    return maxHours.trim() && Number.isFinite(n) && n >= 0 ? Math.round(n * 60) : null;
  }, [maxHours]);

  const hasReversedRange =
    parsedMinMinutes !== null &&
    parsedMaxMinutes !== null &&
    parsedMinMinutes > parsedMaxMinutes;

  const draftCollection = useMemo<CustomCollection>(() => {
    const cleanName = name.trim().slice(0, 60) || "Preview";
    const id =
      initialCollection?.id ??
      slugifyCollectionId(cleanName, existingIds);
    const [minPlaytimeMinutes, maxPlaytimeMinutes] = hasReversedRange
      ? [parsedMaxMinutes, parsedMinMinutes]
      : [parsedMinMinutes, parsedMaxMinutes];
    return {
      id,
      name: cleanName,
      collection,
      platform: platforms.length === 1 ? platforms[0] : null,
      genre: genres.length === 1 ? genres[0] : null,
      tag: tags.length === 1 ? tags[0] : null,
      status,
      query: query.trim().slice(0, 80),
      sort,
      matchMode,
      platforms,
      excludePlatforms,
      genres,
      genresMode,
      tags,
      tagsMode,
      excludeStatuses,
      minPlaytimeMinutes,
      maxPlaytimeMinutes,
      neverPlayed,
      installed,
    };
  }, [
    name,
    initialCollection?.id,
    existingIds,
    collection,
    platforms,
    genres,
    tags,
    status,
    query,
    sort,
    matchMode,
    excludePlatforms,
    genresMode,
    tagsMode,
    excludeStatuses,
    parsedMinMinutes,
    parsedMaxMinutes,
    neverPlayed,
    installed,
  ]);

  const liveMatchCount = useMemo(
    () =>
      isOpen
        ? countSmartCollection(games, emulatedGames, allGames, draftCollection, installedOnly)
        : 0,
    [isOpen, games, emulatedGames, allGames, draftCollection, installedOnly]
  );

  const visibleTags = useMemo(() => {
    const q = tagFilterQuery.trim().toLowerCase();
    const list = q
      ? knownTags.filter((tag) => tag.label.toLowerCase().includes(q))
      : knownTags;
    return list.slice(0, 36);
  }, [knownTags, tagFilterQuery]);

  const pluginPlatformChoices = useMemo<GameSource[]>(() => {
    const ids = new Set<string>();
    for (const g of allGames) {
      if (g.platform === "plugin" && g.platformAppId) {
        ids.add(`plugin:${g.platformAppId}`);
      }
    }
    for (const p of [...platforms, ...excludePlatforms]) {
      if (p.toLowerCase().startsWith("plugin:")) {
        const pluginId = p.slice(7).trim();
        if (pluginId) ids.add(`plugin:${pluginId}`);
      }
    }
    return Array.from(ids)
      .sort((a, b) => platformLabel(a as GameSource, t).localeCompare(platformLabel(b as GameSource, t)))
      .map((s) => s as GameSource);
  }, [allGames, platforms, excludePlatforms, t]);

  if (!isOpen) return null;

  const platformChoices: GameSource[] = [...PLATFORM_ORDER, "emulator", ...pluginPlatformChoices];

  const hasItem = (list: readonly string[], value: string) => {
    const key = value.toLowerCase();
    return list.some((item) => item.toLowerCase() === key);
  };

  const toggleItem = (list: string[], value: string, setter: (next: string[]) => void) => {
    const key = value.toLowerCase();
    setter(
      list.some((item) => item.toLowerCase() === key)
        ? list.filter((item) => item.toLowerCase() !== key)
        : [...list, value]
    );
  };

  const toggleGenreItem = (genreItem: { key: string; label: string }) => {
    const canon = canonicalGenreKey(genreItem.label);
    setGenres((prev) => {
      const exists = prev.some(
        (x) => genreKey(x) === genreItem.key || canonicalGenreKey(x) === canon
      );
      if (exists) {
        return prev.filter(
          (x) => genreKey(x) !== genreItem.key && canonicalGenreKey(x) !== canon
        );
      }
      return [...prev, genreItem.label];
    });
  };

  const toggleTagItem = (tagItem: { key: string; label: string }) => {
    const labelLower = tagItem.label.toLowerCase();
    const keyLower = tagItem.key.toLowerCase();
    setTags((prev) => {
      const exists = prev.some((x) => {
        const xl = x.toLowerCase();
        return xl === labelLower || xl === keyLower;
      });
      if (exists) {
        return prev.filter((x) => {
          const xl = x.toLowerCase();
          return xl !== labelLower && xl !== keyLower;
        });
      }
      return [...prev, tagItem.label];
    });
  };

  const pillClass = (active: boolean) =>
    `rounded-full border px-2.5 py-1 text-2xs transition-colors ${
      active
        ? "border-accent/60 bg-accent/15 font-medium text-accent"
        : "border-oled-border bg-oled-bg text-zinc-400 hover:border-zinc-600 hover:text-zinc-200"
    }`;

  const excludePillClass = (active: boolean) =>
    `rounded-full border px-2.5 py-1 text-2xs transition-colors ${
      active
        ? "border-red-400/50 bg-red-500/15 font-medium text-red-200"
        : "border-oled-border bg-oled-bg text-zinc-400 hover:border-zinc-600 hover:text-zinc-200"
    }`;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    onSave(draftCollection, isEdit);
    onClose();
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
        aria-labelledby="smart-collection-modal-title"
        className="motion-sheet flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-oled-border bg-oled-surface shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-oled-border px-6 py-4">
          <div className="flex items-center gap-2.5">
            <Bookmark className="h-4 w-4 text-accent" />
            <h2 id="smart-collection-modal-title" className="text-base font-semibold text-zinc-100">
              {t(isEdit ? "collections.modalEditTitle" : "collections.modalNewTitle")}
            </h2>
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

        <form
          id="smart-collection-form"
          onSubmit={handleSubmit}
          className="scroll-area min-h-0 flex-1 space-y-5 overflow-y-auto px-6 py-5"
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div className="space-y-1 sm:col-span-2">
              <label htmlFor="smart-col-name" className="block text-xs font-medium text-zinc-300">
                {t("collections.fieldName")}
              </label>
              <input
                id="smart-col-name"
                type="text"
                required
                maxLength={60}
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t("collections.namePlaceholder")}
                autoFocus
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
              />
            </div>

            <div className="space-y-1">
              <label htmlFor="smart-col-sort" className="block text-xs font-medium text-zinc-300">
                {t("sort.label")}
              </label>
              <select
                id="smart-col-sort"
                value={sort ?? ""}
                onChange={(e) => setSort((e.target.value || null) as LibrarySort | null)}
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
              >
                <option value="">{t(SORT_KEYS[defaultSort])}</option>
                {LIBRARY_SORTS.map((s) => (
                  <option key={s} value={s}>
                    {t(SORT_KEYS[s])}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <label htmlFor="smart-col-base" className="block text-xs font-medium text-zinc-300">
                {t("collections.baseScope")}
              </label>
              <select
                id="smart-col-base"
                value={collection}
                onChange={(e) => setCollection(e.target.value as CustomCollection["collection"])}
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
              >
                {BASE_COLLECTIONS.map((base) => (
                  <option key={base} value={base}>
                    {t(`collection.${base}`)}
                  </option>
                ))}
              </select>
            </div>

            <div className="space-y-1">
              <span className="block text-xs font-medium text-zinc-300">
                {t("collections.matchModeLabel")}
              </span>
              <div className="grid grid-cols-2 gap-1.5 rounded-lg border border-oled-border bg-oled-bg p-1 text-2xs">
                {(["all", "any"] as const).map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => setMatchMode(mode)}
                    className={`rounded-md py-1 font-medium transition-colors ${
                      matchMode === mode
                        ? "bg-accent text-zinc-950"
                        : "text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    {t(mode === "all" ? "collections.matchAll" : "collections.matchAny")}
                  </button>
                ))}
              </div>
            </div>
          </div>

          <div className="space-y-2 border-t border-oled-border/60 pt-4">
            <span className="block text-xs font-medium text-zinc-200">
              {t("collections.includePlatforms")}
            </span>
            <div className="flex flex-wrap gap-1.5">
              {platformChoices.map((p) => (
                <button
                  key={p}
                  type="button"
                  onClick={() => toggleItem(platforms, p, setPlatforms)}
                  className={pillClass(hasItem(platforms, p))}
                >
                  {platformLabel(p, t)}
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-2">
            <span className="block text-xs font-medium text-zinc-200">
              {t("collections.excludePlatforms")}
            </span>
            <div className="flex flex-wrap gap-1.5">
              {platformChoices.map((p) => (
                <button
                  key={p}
                  type="button"
                  onClick={() => toggleItem(excludePlatforms, p, setExcludePlatforms)}
                  className={excludePillClass(hasItem(excludePlatforms, p))}
                >
                  {platformLabel(p, t)}
                </button>
              ))}
            </div>
          </div>

          {knownGenres.length > 0 && (
            <div className="space-y-2 border-t border-oled-border/60 pt-4">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-medium text-zinc-200">{t("collections.genresRule")}</span>
                <select
                  aria-label={t("collections.genresRule")}
                  value={genresMode}
                  onChange={(e) => setGenresMode(e.target.value as CollectionMatchMode)}
                  className="rounded-md border border-oled-border bg-oled-bg px-2 py-0.5 text-2xs text-zinc-200"
                >
                  <option value="any">{t("collections.listAny")}</option>
                  <option value="all">{t("collections.listAll")}</option>
                </select>
              </div>
              <div className="flex max-h-28 flex-wrap gap-1.5 overflow-y-auto scroll-area pr-1">
                {knownGenres.map((g) => {
                  const active = genres.some(
                    (x) =>
                      genreKey(x) === g.key ||
                      canonicalGenreKey(x) === canonicalGenreKey(g.label)
                  );
                  return (
                    <button
                      key={g.key}
                      type="button"
                      onClick={() => toggleGenreItem(g)}
                      className={pillClass(active)}
                    >
                      {g.label}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {knownTags.length > 0 && (
            <div className="space-y-2 border-t border-oled-border/60 pt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-medium text-zinc-200">{t("collections.tagsRule")}</span>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={tagFilterQuery}
                    onChange={(e) => setTagFilterQuery(e.target.value)}
                    // The box only narrows the tags listed: Enter here never saves the collection
                    onKeyDown={(e) => {
                      if (e.key === "Enter") e.preventDefault();
                    }}
                    placeholder={t("common.search")}
                    className="w-32 rounded-md border border-oled-border bg-oled-bg px-2 py-0.5 text-2xs text-zinc-200 placeholder-zinc-500"
                  />
                  <select
                    aria-label={t("collections.tagsRule")}
                    value={tagsMode}
                    onChange={(e) => setTagsMode(e.target.value as CollectionMatchMode)}
                    className="rounded-md border border-oled-border bg-oled-bg px-2 py-0.5 text-2xs text-zinc-200"
                  >
                    <option value="any">{t("collections.listAny")}</option>
                    <option value="all">{t("collections.listAll")}</option>
                  </select>
                </div>
              </div>
              <div className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto scroll-area pr-1">
                {visibleTags.map((tag) => {
                  const labelLower = tag.label.toLowerCase();
                  const keyLower = tag.key.toLowerCase();
                  const active = tags.some((x) => {
                    const xl = x.toLowerCase();
                    return xl === labelLower || xl === keyLower;
                  });
                  return (
                    <button
                      key={tag.key}
                      type="button"
                      onClick={() => toggleTagItem(tag)}
                      className={pillClass(active)}
                    >
                      {tag.label}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="grid grid-cols-1 gap-3 border-t border-oled-border/60 pt-4 sm:grid-cols-2">
            <div className="space-y-1.5">
              <label htmlFor="smart-col-status" className="block text-xs font-medium text-zinc-300">
                {t("collections.statusInclude")}
              </label>
              <select
                id="smart-col-status"
                value={status ?? ""}
                onChange={(e) => setStatus(e.target.value || null)}
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 text-xs text-zinc-100"
              >
                <option value="">{t("collections.anyValue")}</option>
                {GAME_STATUSES.map((st) => (
                  <option key={st} value={st}>
                    {t(STATUS_LABEL_KEYS[st])}
                  </option>
                ))}
                <option value="none">{t("stats.noStatus")}</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <span className="block text-xs font-medium text-zinc-300">
                {t("collections.statusExclude")}
              </span>
              <div className="flex flex-wrap gap-1.5">
                {[...GAME_STATUSES, "none" as const].map((st) => (
                  <button
                    key={st}
                    type="button"
                    onClick={() => toggleItem(excludeStatuses, st, setExcludeStatuses)}
                    className={excludePillClass(hasItem(excludeStatuses, st))}
                  >
                    {st === "none" ? t("stats.noStatus") : t(STATUS_LABEL_KEYS[st])}
                  </button>
                ))}
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 border-t border-oled-border/60 pt-4 sm:grid-cols-4">
            <div className="space-y-1">
              <label htmlFor="smart-col-min-h" className="block text-2xs font-medium text-zinc-300">
                {t("collections.minHours")}
              </label>
              <input
                id="smart-col-min-h"
                type="number"
                min={0}
                step="0.5"
                value={minHours}
                onChange={(e) => setMinHours(e.target.value)}
                placeholder="0"
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 font-mono text-xs text-zinc-100"
              />
            </div>
            <div className="space-y-1">
              <label htmlFor="smart-col-max-h" className="block text-2xs font-medium text-zinc-300">
                {t("collections.maxHours")}
              </label>
              <input
                id="smart-col-max-h"
                type="number"
                min={0}
                step="0.5"
                value={maxHours}
                onChange={(e) => setMaxHours(e.target.value)}
                placeholder="∞"
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 font-mono text-xs text-zinc-100"
              />
            </div>
            <div className="space-y-1">
              <label htmlFor="smart-col-never" className="block text-2xs font-medium text-zinc-300">
                {t("collections.playedRule")}
              </label>
              <select
                id="smart-col-never"
                value={neverPlayed === null ? "" : neverPlayed ? "never" : "played"}
                onChange={(e) =>
                  setNeverPlayed(
                    e.target.value === "never" ? true : e.target.value === "played" ? false : null
                  )
                }
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2 py-1.5 text-xs text-zinc-100"
              >
                <option value="">{t("collections.anyValue")}</option>
                <option value="never">{t("collections.neverPlayedOnly")}</option>
                <option value="played">{t("collections.playedOnly")}</option>
              </select>
            </div>
            <div className="space-y-1">
              <label htmlFor="smart-col-installed" className="block text-2xs font-medium text-zinc-300">
                {t("collections.installedRule")}
              </label>
              <select
                id="smart-col-installed"
                value={installed === null ? "" : installed ? "yes" : "no"}
                onChange={(e) =>
                  setInstalled(
                    e.target.value === "yes" ? true : e.target.value === "no" ? false : null
                  )
                }
                className="w-full rounded-lg border border-oled-border bg-oled-bg px-2 py-1.5 text-xs text-zinc-100"
              >
                <option value="">{t("collections.anyValue")}</option>
                <option value="yes">{t("collections.installedYes")}</option>
                <option value="no">{t("collections.installedNo")}</option>
              </select>
            </div>
          </div>

          {hasReversedRange && (
            <p role="status" className="text-2xs text-amber-300">
              {t("collections.rangeInvalid")}
            </p>
          )}

          <div className="space-y-1">
            <label htmlFor="smart-col-query" className="block text-xs font-medium text-zinc-300">
              {t("collections.queryRule")}
            </label>
            <input
              id="smart-col-query"
              type="text"
              maxLength={80}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("collections.queryPlaceholder")}
              className="w-full rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs text-zinc-100 placeholder-zinc-500"
            />
          </div>
        </form>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-oled-border px-6 py-4">
          <span id="smart-col-live-count" className="text-xs font-medium text-accent tabular-nums">
            {t("collections.liveCount", { count: liveMatchCount })}
          </span>
          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-oled-border bg-oled-bg px-3.5 py-1.5 text-xs font-medium text-zinc-300 transition-colors hover:bg-oled-elevated"
            >
              {t("common.cancel")}
            </button>
            <button
              id="smart-col-save-button"
              type="submit"
              form="smart-collection-form"
              disabled={!name.trim()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-4 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-50"
            >
              <Check className="h-3.5 w-3.5" />
              <span>{t("settings.save")}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
