import { useEffect, useState } from "react";
import {
  Check,
  CheckCircle2,
  FolderOpen,
  ImagePlus,
  Loader2,
  Plus,
  Search,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import {
  applySteamGridDbMatch,
  isRunningInTauri,
  pickCoverImageFile,
  pickDirectoryPath,
  pickEmulatorExecutable,
  pickExecutableFile,
  resolveCoverUrl,
  searchSteamGridDbGames,
  setGameLocalCover,
  updateGameDetails,
} from "../lib/backend";
import { useI18n } from "../i18n";
import { platformLabel, sourceOf } from "../lib/platforms";
import type { DetectedGame, LaunchProfile, SgdbGameMatch } from "../types/game";

interface EditGameModalProps {
  game: DetectedGame | null;
  hasApiKey: boolean;
  isTopmost?: boolean;
  onClose: () => void;
  onGameUpdated: (updated: DetectedGame) => void;
  onOpenSettings: () => void;
}

const MAX_PROFILES = 8;
const MAX_ENV_VARS = 24;

const BLOCKED_ENV_KEYS = new Set([
  "GLIBC_TUNABLES",
  "GCONV_PATH",
  "HOME",
  "HOMEDRIVE",
  "HOMEPATH",
  "PATH",
  "PATHEXT",
  "COMSPEC",
  "SYSTEMROOT",
  "WINDIR",
  "IFS",
  "ENV",
  "BASH_ENV",
  "ZDOTDIR",
  "PROMPT_COMMAND",
  "SHELL",
  "NODE_OPTIONS",
  "PYTHONINSPECT",
  "PYTHONSTARTUP",
  "PYTHONPATH",
  "PYTHONHOME",
  "PERL5OPT",
  "PERL5LIB",
  "RUBYOPT",
  "RUBYLIB",
  "JAVA_TOOL_OPTIONS",
  "_JAVA_OPTIONS",
  "JDK_JAVA_OPTIONS",
  "COR_ENABLE_PROFILING",
  "COR_PROFILER",
  "COR_PROFILER_PATH",
  "CORECLR_ENABLE_PROFILING",
  "CORECLR_PROFILER",
  "CORECLR_PROFILER_PATH",
  "DOTNET_STARTUP_HOOKS",
  "USERPROFILE",
  "APPDATA",
  "LOCALAPPDATA",
  "PROGRAMFILES",
  "PROGRAMFILES(X86)",
  "PROGRAMW6432",
  "SYSTEMDRIVE",
  "TEMP",
  "TMP",
  "TMPDIR",
  "CFFIXED_USER_HOME",
]);
/** Whole families, as in the backend: the variables of the loaders of macOS and Linux, and of launchd. */
const BLOCKED_ENV_PREFIXES = /^(DYLD_|LD_|__XPC_)/;

interface ProfileDraft {
  id: string;
  name: string;
  executablePath: string;
  args: string;
  envText: string;
  workingDir: string;
}

function formatEnvMap(env: Record<string, string> | undefined): string {
  if (!env) return "";
  return Object.entries(env)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([k, v]) => `${k}=${v}`)
    .join("\n");
}

function parseEnvLines(raw: string): {
  env: Record<string, string>;
  invalidKeys: string[];
  tooMany: boolean;
} {
  const env: Record<string, string> = {};
  const seenUpper = new Map<string, string>();
  const invalidKeys: string[] = [];
  let tooMany = false;
  for (const line of raw.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const eq = trimmed.indexOf("=");
    if (eq <= 0) {
      invalidKeys.push(trimmed.slice(0, 32));
      continue;
    }
    const key = trimmed.slice(0, eq).trim();
    const val = trimmed.slice(eq + 1);
    if (
      !/^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(key) ||
      BLOCKED_ENV_KEYS.has(key.toUpperCase()) ||
      BLOCKED_ENV_PREFIXES.test(key.toUpperCase())
    ) {
      invalidKeys.push(key);
      continue;
    }
    const upper = key.toUpperCase();
    const existingKey = seenUpper.get(upper);
    if (existingKey) {
      delete env[existingKey];
    } else if (Object.keys(env).length >= MAX_ENV_VARS) {
      tooMany = true;
      continue;
    }
    seenUpper.set(upper, key);
    env[key] = val.slice(0, 1024);
  }
  return { env, invalidKeys, tooMany };
}

function toDrafts(profiles: LaunchProfile[] | undefined): ProfileDraft[] {
  return (profiles ?? []).slice(0, MAX_PROFILES).map((p) => ({
    id: p.id,
    name: p.name,
    executablePath: p.executablePath ?? "",
    args: p.args ?? "",
    envText: formatEnvMap(p.env),
    workingDir: p.workingDir ?? "",
  }));
}

function nextProfileId(name: string, usedIds: readonly string[]): string {
  const base =
    name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 36) || "profile";
  if (!usedIds.includes(base)) return base;
  let n = 2;
  while (usedIds.includes(`${base}-${n}`)) n += 1;
  return `${base}-${n}`;
}

/** Matches `launch_game_inner`: when Kanso runs `executablePath` instead of `launchUri`. */
function prefersExecutable(game: DetectedGame): boolean {
  return (
    !game.launchUri ||
    Boolean(game.customLaunch) ||
    Boolean(game.launchProfiles && game.launchProfiles.length > 0) ||
    Boolean(game.launchArgs?.trim()) ||
    ((game.platform === "xbox" ||
      game.platform === "Battle.net" ||
      game.platform === "amazon" ||
      game.platform === "rockstar" ||
      game.platform === "riot" ||
      game.platform === "hoyoplay") &&
      Boolean(game.executablePath))
  );
}

export function EditGameModal({
  game,
  hasApiKey,
  isTopmost = true,
  onClose,
  onGameUpdated,
  onOpenSettings,
}: EditGameModalProps) {
  const { t } = useI18n();
  const [title, setTitle] = useState("");
  const [exePath, setExePath] = useState(() =>
    game && prefersExecutable(game) ? (game.executablePath ?? "") : ""
  );
  const [exeDirty, setExeDirty] = useState(false);
  const [launchArgs, setLaunchArgs] = useState("");
  const [profileDrafts, setProfileDrafts] = useState<ProfileDraft[]>(() =>
    toDrafts(game?.launchProfiles)
  );
  const [defaultProfileId, setDefaultProfileId] = useState<string>(
    () => game?.activeLaunchProfile ?? ""
  );
  const [genresText, setGenresText] = useState("");
  const [description, setDescription] = useState("");
  const [notes, setNotes] = useState("");
  const [coverBroken, setCoverBroken] = useState(false);

  // "Cerca su SteamGridDB" state
  const [sgdbQuery, setSgdbQuery] = useState("");
  const [searchedQuery, setSearchedQuery] = useState("");
  const [sgdbResults, setSgdbResults] = useState<SgdbGameMatch[]>([]);
  const [isSearchingSgdb, setIsSearchingSgdb] = useState(false);
  const [applyingSgdbId, setApplyingSgdbId] = useState<number | null>(null);
  const [hasSearchedOnce, setHasSearchedOnce] = useState(false);

  const [isSaving, setIsSaving] = useState(false);
  const [feedbackMsg, setFeedbackMsg] = useState<{
    type: "success" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    if (game) {
      setTitle(game.title);
      setExePath(prefersExecutable(game) ? (game.executablePath ?? "") : "");
      setExeDirty(false);
      setLaunchArgs(game.launchArgs ?? "");
      setProfileDrafts(toDrafts(game.launchProfiles));
      setDefaultProfileId(game.activeLaunchProfile ?? "");
      setGenresText(game.genres.join(", "));
      setDescription(game.shortDescription ?? "");
      setNotes(game.notes ?? "");
      setSgdbQuery(game.cleanTitle || game.title);
      setSearchedQuery("");
      setSgdbResults([]);
      setHasSearchedOnce(false);
      setFeedbackMsg(null);
      setCoverBroken(false);
    }
  }, [game?.id]);

  useEffect(() => {
    setCoverBroken(false);
  }, [game?.coverPath, game?.updatedAt]);

  useEffect(() => {
    if (!game || !isTopmost) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [game, isTopmost, onClose]);

  if (!game) return null;

  const coverUrl = resolveCoverUrl(game.coverPath, game.updatedAt);

  const handleSearchSgdb = async () => {
    const q = sgdbQuery.trim();
    // One search at a time, as the button says: Enter in the field is no way around it
    if (!q || isSearchingSgdb) return;
    setIsSearchingSgdb(true);
    setFeedbackMsg(null);
    setSearchedQuery(q);
    setHasSearchedOnce(true);
    try {
      const matches = await searchSteamGridDbGames(q);
      setSgdbResults(matches);
    } catch (err) {
      setFeedbackMsg({
        type: "error",
        text:
          typeof err === "string" ? err : t("edit.sgdbSearchError"),
      });
    } finally {
      setIsSearchingSgdb(false);
    }
  };

  const handleSelectSgdbMatch = async (match: SgdbGameMatch) => {
    setApplyingSgdbId(match.id);
    setFeedbackMsg(null);
    try {
      const updated = await applySteamGridDbMatch(
        game.id,
        match.id,
        match.name
      );
      setTitle(updated.title);
      setGenresText(updated.genres.join(", "));
      setDescription(updated.shortDescription ?? "");
      onGameUpdated(updated);
      setFeedbackMsg({
        type: "success",
        text: t("edit.sgdbApplied", { name: match.name }),
      });
    } catch (err) {
      setFeedbackMsg({
        type: "error",
        text:
          typeof err === "string" ? err : t("edit.sgdbApplyError"),
      });
    } finally {
      setApplyingSgdbId(null);
    }
  };

  const handlePickLocalCover = async () => {
    setFeedbackMsg(null);
    try {
      const picked = await pickCoverImageFile();
      if (!picked) return;
      const updated = await setGameLocalCover(game.id, picked);
      onGameUpdated(updated);
      setFeedbackMsg({
        type: "success",
        text: t("edit.localCoverOk"),
      });
    } catch (err) {
      setFeedbackMsg({
        type: "error",
        text:
          typeof err === "string" ? err : t("edit.localCoverError"),
      });
    }
  };

  const handleBrowseExe = async () => {
    try {
      // The file of an emulated game is no app: on a Mac the other dialog could not pick it
      const picked = await (game.platform === "emulator" ? pickEmulatorExecutable() : pickExecutableFile());
      if (picked) {
        setExePath(picked);
        setExeDirty(true);
      }
    } catch (err) {
      setFeedbackMsg({
        type: "error",
        text:
          typeof err === "string" ? err : t("edit.exePickError"),
      });
    }
  };

  const handleSaveManual = async (e: React.FormEvent) => {
    e.preventDefault();
    setIsSaving(true);
    setFeedbackMsg(null);
    try {
      const cleanTopExe = exePath.trim();
      if (/^[\\/]{2}/.test(cleanTopExe)) {
        setFeedbackMsg({ type: "error", text: t("edit.profileUncError") });
        setIsSaving(false);
        return;
      }
      const parsedProfiles: LaunchProfile[] = [];
      for (let i = 0; i < profileDrafts.length && i < MAX_PROFILES; i += 1) {
        const draft = profileDrafts[i];
        const cleanName = draft.name.trim().slice(0, 48);
        if (!cleanName) continue;
        const cleanExe = draft.executablePath.trim();
        const cleanDir = draft.workingDir.trim();
        if (/^[\\/]{2}/.test(cleanExe)) {
          setFeedbackMsg({ type: "error", text: t("edit.profileUncError") });
          setIsSaving(false);
          return;
        }
        if (/^[\\/]{2}/.test(cleanDir)) {
          setFeedbackMsg({ type: "error", text: t("edit.profileUncError") });
          setIsSaving(false);
          return;
        }
        const { env, invalidKeys, tooMany } = parseEnvLines(draft.envText);
        if (invalidKeys.length > 0) {
          setFeedbackMsg({
            type: "error",
            text: t("edit.profileEnvError", { keys: invalidKeys.join(", ") }),
          });
          setIsSaving(false);
          return;
        }
        if (tooMany) {
          setFeedbackMsg({
            type: "error",
            text: t("edit.profileEnvLimitError", { max: MAX_ENV_VARS }),
          });
          setIsSaving(false);
          return;
        }
        parsedProfiles.push({
          id: draft.id,
          name: cleanName,
          executablePath: cleanExe ? cleanExe.slice(0, 520) : null,
          args: draft.args.trim() ? draft.args.trim().slice(0, 400) : null,
          env,
          workingDir: cleanDir ? cleanDir.slice(0, 520) : null,
        });
      }

      const validDefault =
        defaultProfileId && parsedProfiles.some((p) => p.id === defaultProfileId)
          ? defaultProfileId
          : "";

      const parsedGenres = genresText
        .split(",")
        .map((g) => g.trim())
        .filter(Boolean);

      // When the user never touched the executable field on a game without a custom override,
      // send `null` so the backend preserves its scanner-detected executable without flipping
      // `customLaunch` on.
      const submittedExe = !exeDirty && !game.customLaunch ? null : cleanTopExe || null;

      const updated = await updateGameDetails({
        id: game.id,
        title: title.trim() || game.title,
        executablePath: submittedExe,
        shortDescription: description.trim() || null,
        genres: parsedGenres,
        notes,
        launchArgs,
        launchProfiles: parsedProfiles,
        activeLaunchProfile: validDefault,
      });
      onGameUpdated(updated);
      onClose();
    } catch (err) {
      setFeedbackMsg({
        type: "error",
        text:
          typeof err === "string" ? err : t("edit.saveError"),
      });
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <div
      className="below-header fixed inset-x-0 bottom-0 z-[51] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm motion-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="edit-game-modal-title"
        className="motion-sheet flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-oled-border bg-oled-surface shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-oled-border px-6 py-4">
          <div className="min-w-0">
            <h2
              id="edit-game-modal-title"
              className="truncate text-base font-semibold text-zinc-100"
            >
              {t("edit.title", { title: game.title })}
            </h2>
            <p className="mt-0.5 text-xs text-zinc-400">
              {t("edit.platform")}:{" "}
              <strong className="text-zinc-300">
                {platformLabel(sourceOf(game), t)}
              </strong>
              {game.platformAppId ? ` · ID: ${game.platformAppId}` : ""}
            </p>
          </div>
          <button
            id="close-edit-game-button"
            type="button"
            onClick={onClose}
            aria-label={t("edit.close")}
            className="rounded-lg p-1.5 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex-1 scroll-area overflow-y-auto px-6 py-5 space-y-6">
          {feedbackMsg && (
            <div
              className={`rounded-lg border px-3.5 py-2.5 text-xs ${
                feedbackMsg.type === "success"
                  ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-200"
                  : "border-red-500/30 bg-red-500/10 text-red-200"
              }`}
            >
              {feedbackMsg.text}
            </div>
          )}

          {/* Top layout: 2:3 Cover Preview + "Cerca su SteamGridDB" */}
          <div className="flex flex-col gap-5 sm:flex-row">
            {/* Cover preview */}
            <div className="flex shrink-0 flex-col items-center gap-2 sm:w-36">
              <div className="relative aspect-[2/3] w-32 sm:w-36 overflow-hidden rounded-card border border-oled-border bg-oled-bg">
                {coverUrl && !coverBroken ? (
                  <img
                    src={coverUrl}
                    alt={game.title}
                    onError={() => setCoverBroken(true)}
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <div className="flex h-full w-full flex-col items-center justify-center p-3 text-center">
                    <span className="text-xs font-medium text-zinc-400 line-clamp-3">
                      {game.title}
                    </span>
                    <span className="mt-1 text-3xs text-zinc-500">
                      {t("detail.noCover")}
                    </span>
                  </div>
                )}
                {applyingSgdbId !== null && (
                  <div className="absolute inset-0 flex items-center justify-center bg-black/70">
                    <Loader2 className="h-5 w-5 animate-spin text-accent" />
                  </div>
                )}
              </div>

              {isRunningInTauri() && (
                <button
                  id="pick-local-cover-button"
                  type="button"
                  onClick={handlePickLocalCover}
                  className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg border border-oled-border bg-oled-elevated px-2.5 py-1.5 text-2xs font-medium text-zinc-200 transition-colors hover:border-zinc-600"
                >
                  <ImagePlus className="h-3.5 w-3.5 text-accent" />
                  <span>{t("edit.localFile")}</span>
                </button>
              )}
            </div>

            {/* "Cerca su SteamGridDB" live search & picker */}
            <div className="flex-1 space-y-2.5">
              <div className="flex items-center justify-between">
                <label
                  htmlFor="sgdb-manual-search-input"
                  className="flex items-center gap-1.5 text-xs font-semibold text-zinc-100"
                >
                  <Sparkles className="h-3.5 w-3.5 text-accent" />
                  <span>{t("edit.sgdbSearch")}</span>
                </label>
                {game.steamgriddbId && (
                  <span className="font-mono text-2xs text-zinc-500">
                    SGDB #{game.steamgriddbId}
                  </span>
                )}
              </div>

              {!hasApiKey && isRunningInTauri() ? (
                <div className="rounded-lg border border-oled-border bg-oled-bg p-3.5 text-xs text-zinc-400 space-y-2">
                  <p>{t("edit.sgdbNeedsKey")}</p>
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenSettings();
                    }}
                    className="rounded-md bg-accent/15 px-2.5 py-1 font-medium text-accent hover:bg-accent/25"
                  >
                    {t("edit.configureKey")}
                  </button>
                </div>
              ) : (
                <>
                  <div className="flex gap-2">
                    <div className="relative flex-1">
                      <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500" />
                      <input
                        id="sgdb-manual-search-input"
                        type="text"
                        value={sgdbQuery}
                        onChange={(e) => setSgdbQuery(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            void handleSearchSgdb();
                          }
                        }}
                        placeholder={t("edit.sgdbPlaceholder")}
                        className="w-full rounded-lg border border-oled-border bg-oled-bg py-1.5 pl-9 pr-3 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                      />
                    </div>
                    <button
                      id="sgdb-search-submit-button"
                      type="button"
                      onClick={() => void handleSearchSgdb()}
                      disabled={isSearchingSgdb || !sgdbQuery.trim()}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-oled-border bg-oled-elevated px-3 py-1.5 text-xs font-medium text-zinc-100 transition-colors hover:border-zinc-600 disabled:opacity-50"
                    >
                      {isSearchingSgdb ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin text-accent" />
                      ) : (
                        <Search className="h-3.5 w-3.5 text-accent" />
                      )}
                      <span>{t("common.search")}</span>
                    </button>
                  </div>

                  <p className="text-2xs text-zinc-500">
                    {t("edit.sgdbHint")}
                  </p>

                  {sgdbResults.length > 0 ? (
                    <ul className="max-h-44 divide-y divide-oled-border scroll-area overflow-y-auto rounded-lg border border-oled-border bg-oled-bg">
                      {sgdbResults.map((item) => {
                        const isApplyingThis = applyingSgdbId === item.id;
                        const isCurrent = game.steamgriddbId === item.id;

                        return (
                          <li key={item.id}>
                            <button
                              id={`sgdb-result-${item.id}`}
                              type="button"
                              disabled={applyingSgdbId !== null}
                              onClick={() => void handleSelectSgdbMatch(item)}
                              className="flex w-full items-center justify-between gap-3 px-3 py-2 text-left text-xs transition-colors hover:bg-oled-elevated disabled:opacity-60"
                            >
                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-1.5">
                                  <span className="truncate font-medium text-zinc-100">
                                    {item.name}
                                  </span>
                                  {item.releaseYear && (
                                    <span className="shrink-0 text-2xs text-zinc-500">
                                      ({item.releaseYear})
                                    </span>
                                  )}
                                  {item.verified && (
                                    <span
                                      title={t("edit.sgdbVerified")}
                                      className="inline-flex shrink-0"
                                    >
                                      <CheckCircle2 className="h-3 w-3 text-emerald-400" />
                                    </span>
                                  )}
                                </div>
                                <span className="font-mono text-3xs text-zinc-500">
                                  ID: {item.id}
                                </span>
                              </div>

                              <span className="shrink-0 rounded-md border border-oled-border bg-oled-surface px-2 py-1 text-2xs font-medium text-accent">
                                {isApplyingThis
                                  ? t("edit.sgdbDownloading")
                                  : isCurrent
                                    ? t("edit.sgdbCurrent")
                                    : t("edit.sgdbApply")}
                              </span>
                            </button>
                          </li>
                        );
                      })}
                    </ul>
                  ) : (
                    hasSearchedOnce &&
                    !isSearchingSgdb && (
                      <div className="rounded-lg border border-dashed border-oled-border bg-oled-bg/50 px-3 py-3 text-center text-xs text-zinc-500">
                        {t("edit.sgdbNoResults", { query: searchedQuery })}
                      </div>
                    )
                  )}
                </>
              )}
            </div>
          </div>

          {/* Manual metadata & executable editing */}
          <form
            id="edit-game-manual-form"
            onSubmit={handleSaveManual}
            className="space-y-4 border-t border-oled-border pt-5"
          >
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div className="space-y-1.5">
                <label
                  htmlFor="edit-game-title-input"
                  className="block text-xs font-medium text-zinc-300"
                >
                  {t("edit.displayTitle")}
                </label>
                <input
                  id="edit-game-title-input"
                  type="text"
                  value={title}
                  onChange={(e) => setTitle(e.target.value)}
                  className="w-full rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
                />
              </div>

              <div className="space-y-1.5">
                <label
                  htmlFor="edit-game-genres-input"
                  className="block text-xs font-medium text-zinc-300"
                >
                  {t("edit.genres")}
                </label>
                <input
                  id="edit-game-genres-input"
                  type="text"
                  value={genresText}
                  onChange={(e) => setGenresText(e.target.value)}
                  placeholder={t("edit.genresPlaceholder")}
                  className="w-full rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                />
              </div>
            </div>

            <div className="space-y-1.5">
              <label
                htmlFor="edit-game-exe-input"
                className="block text-xs font-medium text-zinc-300"
              >
                {t(game.platform === "emulator" ? "detail.gameFile" : "edit.exePath")}
              </label>
              <div className="flex gap-2">
                <input
                  id="edit-game-exe-input"
                  type="text"
                  value={exePath}
                  onChange={(e) => {
                    setExePath(e.target.value);
                    setExeDirty(true);
                  }}
                  placeholder={
                    game.launchUri &&
                    !prefersExecutable({
                      ...game,
                      launchArgs: launchArgs.trim() || null,
                    })
                      ? t("edit.exePlaceholderUri", { uri: game.launchUri })
                      : t("edit.exePlaceholder")
                  }
                  className="flex-1 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 font-mono text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                />
                {isRunningInTauri() && (
                  <button
                    id="browse-game-exe-button"
                    type="button"
                    onClick={() => void handleBrowseExe()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-oled-border bg-oled-elevated px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600"
                  >
                    <FolderOpen className="h-3.5 w-3.5 text-accent" />
                    <span>{t("common.browse")}</span>
                  </button>
                )}
              </div>
            </div>

            {game.platform !== "emulator" && (
              <div className="space-y-1.5">
                <label
                  htmlFor="edit-game-launch-args-input"
                  className="block text-xs font-medium text-zinc-300"
                >
                  {t("edit.launchArgs")}
                </label>
                <input
                  id="edit-game-launch-args-input"
                  type="text"
                  maxLength={400}
                  value={launchArgs}
                  onChange={(e) => setLaunchArgs(e.target.value)}
                  placeholder={t("edit.launchArgsPlaceholder")}
                  className="w-full rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 font-mono text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                />
                <p className="text-2xs text-zinc-500">{t("edit.launchArgsHelp")}</p>
              </div>
            )}

            <div className="space-y-1.5">
              <label
                htmlFor="edit-game-description-input"
                className="block text-xs font-medium text-zinc-300"
              >
                {t("edit.description")}
              </label>
              <textarea
                id="edit-game-description-input"
                rows={2}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder={t("edit.descriptionPlaceholder")}
                className="w-full resize-none rounded-lg border border-oled-border bg-oled-bg px-3 py-2 text-xs leading-relaxed text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
              />
            </div>

            <div className="space-y-1.5">
              <label
                htmlFor="edit-game-notes-input"
                className="block text-xs font-medium text-zinc-300"
              >
                {t("edit.notes")}
              </label>
              <textarea
                id="edit-game-notes-input"
                rows={3}
                maxLength={8000}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder={t("edit.notesPlaceholder")}
                className="w-full resize-y rounded-lg border border-oled-border bg-oled-bg px-3 py-2 text-xs leading-relaxed text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
              />
            </div>

            {/* Per-game Launch Profiles (up to 8) */}
            <div className="space-y-2.5 border-t border-oled-border/60 pt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <span className="block text-xs font-medium text-zinc-200">
                    {t("edit.launchProfiles")} ({profileDrafts.length}/{MAX_PROFILES})
                  </span>
                  <p className="text-2xs text-zinc-500">{t("edit.launchProfilesHelp")}</p>
                </div>
                <button
                  id="edit-add-launch-profile-button"
                  type="button"
                  disabled={profileDrafts.length >= MAX_PROFILES}
                  onClick={() => {
                    const defaultName = t("edit.profileDefaultName", {
                      index: profileDrafts.length + 1,
                    });
                    const id = nextProfileId(
                      defaultName,
                      profileDrafts.map((p) => p.id)
                    );
                    setProfileDrafts((prev) => [
                      ...prev,
                      {
                        id,
                        name: defaultName,
                        executablePath: "",
                        args: "",
                        envText: "",
                        workingDir: "",
                      },
                    ]);
                  }}
                  className="inline-flex items-center gap-1 rounded-lg border border-oled-border bg-oled-elevated px-2.5 py-1 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600 disabled:opacity-50"
                >
                  <Plus className="h-3.5 w-3.5 text-accent" />
                  <span>{t("edit.addLaunchProfile")}</span>
                </button>
              </div>

              {profileDrafts.length > 0 && (
                <div className="space-y-2.5">
                  <label className="flex items-center gap-2 text-2xs text-zinc-400">
                    <input
                      type="radio"
                      name="default-launch-profile"
                      checked={!defaultProfileId}
                      onChange={() => setDefaultProfileId("")}
                      className="accent-accent"
                    />
                    <span>{t("edit.profileDefaultStandard")}</span>
                  </label>

                  {profileDrafts.map((profile, idx) => (
                    <div
                      key={profile.id}
                      data-launch-profile={profile.id}
                      className="space-y-2 rounded-lg border border-oled-border bg-oled-bg/70 p-3"
                    >
                      <div className="flex items-center gap-2">
                        <input
                          type="radio"
                          name="default-launch-profile"
                          checked={defaultProfileId === profile.id}
                          onChange={() => setDefaultProfileId(profile.id)}
                          aria-label={t("edit.profileSetDefault")}
                          title={t("edit.profileSetDefault")}
                          className="shrink-0 accent-accent"
                        />
                        <input
                          type="text"
                          maxLength={48}
                          value={profile.name}
                          onChange={(e) =>
                            setProfileDrafts((prev) =>
                              prev.map((item, i) =>
                                i === idx ? { ...item, name: e.target.value } : item
                              )
                            )
                          }
                          placeholder={t("edit.profileNamePlaceholder")}
                          aria-label={t("edit.profileNamePlaceholder")}
                          className="min-w-0 flex-1 rounded-md border border-oled-border bg-oled-surface px-2.5 py-1 text-xs font-medium text-zinc-100 focus:border-accent/60 focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => {
                            if (defaultProfileId === profile.id) setDefaultProfileId("");
                            setProfileDrafts((prev) => prev.filter((_, i) => i !== idx));
                          }}
                          aria-label={t("common.delete")}
                          title={t("common.delete")}
                          className="rounded p-1 text-zinc-500 transition-colors hover:bg-red-500/10 hover:text-red-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>

                      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                        <div className="flex gap-1.5">
                          <input
                            type="text"
                            maxLength={520}
                            value={profile.executablePath}
                            onChange={(e) =>
                              setProfileDrafts((prev) =>
                                prev.map((item, i) =>
                                  i === idx ? { ...item, executablePath: e.target.value } : item
                                )
                              )
                            }
                            placeholder={t("edit.profileExePlaceholder")}
                            className="min-w-0 flex-1 rounded-md border border-oled-border bg-oled-surface px-2 py-1 font-mono text-2xs text-zinc-200 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                          />
                          {isRunningInTauri() && (
                            <button
                              type="button"
                              onClick={() =>
                                void pickExecutableFile()
                                  .then((picked) => {
                                    if (picked) {
                                      setProfileDrafts((prev) =>
                                        prev.map((item, i) =>
                                          i === idx ? { ...item, executablePath: picked } : item
                                        )
                                      );
                                    }
                                  })
                                  .catch((err) =>
                                    setFeedbackMsg({
                                      type: "error",
                                      text:
                                        typeof err === "string" ? err : t("edit.exePickError"),
                                    })
                                  )
                              }
                              title={t("common.browse")}
                              aria-label={t("common.browse")}
                              className="shrink-0 rounded-md border border-oled-border bg-oled-elevated px-2 py-1 text-zinc-300 hover:border-zinc-600"
                            >
                              <FolderOpen className="h-3 w-3" />
                            </button>
                          )}
                        </div>

                        <div className="flex gap-1.5">
                          <input
                            type="text"
                            maxLength={520}
                            value={profile.workingDir}
                            onChange={(e) =>
                              setProfileDrafts((prev) =>
                                prev.map((item, i) =>
                                  i === idx ? { ...item, workingDir: e.target.value } : item
                                )
                              )
                            }
                            placeholder={t("edit.profileWorkDirPlaceholder")}
                            className="min-w-0 flex-1 rounded-md border border-oled-border bg-oled-surface px-2 py-1 font-mono text-2xs text-zinc-200 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                          />
                          {isRunningInTauri() && (
                            <button
                              type="button"
                              onClick={() =>
                                void pickDirectoryPath(profile.workingDir || game.installDir)
                                  .then((picked) => {
                                    if (picked) {
                                      setProfileDrafts((prev) =>
                                        prev.map((item, i) =>
                                          i === idx ? { ...item, workingDir: picked } : item
                                        )
                                      );
                                    }
                                  })
                                  .catch((err) =>
                                    setFeedbackMsg({
                                      type: "error",
                                      text:
                                        typeof err === "string" ? err : t("edit.exePickError"),
                                    })
                                  )
                              }
                              title={t("common.browse")}
                              aria-label={t("common.browse")}
                              className="shrink-0 rounded-md border border-oled-border bg-oled-elevated px-2 py-1 text-zinc-300 hover:border-zinc-600"
                            >
                              <FolderOpen className="h-3 w-3" />
                            </button>
                          )}
                        </div>
                      </div>

                      <input
                        type="text"
                        maxLength={400}
                        value={profile.args}
                        onChange={(e) =>
                          setProfileDrafts((prev) =>
                            prev.map((item, i) =>
                              i === idx ? { ...item, args: e.target.value } : item
                            )
                          )
                        }
                        placeholder={t("edit.profileArgsPlaceholder")}
                        className="w-full rounded-md border border-oled-border bg-oled-surface px-2 py-1 font-mono text-2xs text-zinc-200 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                      />

                      <textarea
                        rows={2}
                        value={profile.envText}
                        onChange={(e) =>
                          setProfileDrafts((prev) =>
                            prev.map((item, i) =>
                              i === idx ? { ...item, envText: e.target.value } : item
                            )
                          )
                        }
                        placeholder={t("edit.profileEnvPlaceholder")}
                        className="w-full resize-y rounded-md border border-oled-border bg-oled-surface px-2 py-1 font-mono text-2xs text-zinc-200 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                      />
                    </div>
                  ))}
                </div>
              )}
            </div>
          </form>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 border-t border-oled-border px-6 py-4">
          <button
            id="cancel-edit-game-button"
            type="button"
            onClick={onClose}
            className="rounded-lg border border-oled-border bg-oled-bg px-3.5 py-1.5 text-xs font-medium text-zinc-300 transition-colors hover:bg-oled-elevated"
          >
            {t("common.close")}
          </button>
          <button
            id="save-edit-game-button"
            type="submit"
            form="edit-game-manual-form"
            disabled={isSaving}
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-4 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-60"
          >
            <Check className="h-3.5 w-3.5" />
            <span>{isSaving ? t("edit.saving") : t("edit.saveChanges")}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
