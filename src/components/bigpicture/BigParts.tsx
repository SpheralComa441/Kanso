import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Check,
  ChevronDown,
  Copy,
  EthernetPort,
  Gamepad2,
  Globe,
  Play,
  Search,
  TriangleAlert,
  Volume1,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import { useI18n, type MessageKey } from "../../i18n";
import type { BigCommand } from "../../lib/bigPicture";
import { PAD_LABELS, padLabel, type PadButton } from "../../lib/gamepad";
import { useBrokenCovers } from "../../lib/useBrokenCovers";
import type { DetectedGame, PcNetwork, PcVolume } from "../../types/game";
import { Cover } from "../Cover";
import { coverOf, useBigPicture, useFacts, type ConfirmSpec, type PickerSpec } from "./bigContext";
import { BigLayer, LAYER, useBigCommands, useBigInput } from "./bigInput";
import { usePcStatus } from "./pcStatus";

/* ------------------------------------------------------------ backgrounds */

/** The selection rests this long on a game before its picture is loaded: passing by costs nothing. */
const HERO_WAIT_MS = 140;
/** As long as the change of picture lasts in big-picture.css, and a little more. */
const HERO_FADE_MS = 520;

interface HeroPicture {
  key: number;
  url: string | null;
  isCover: boolean;
}

/**
 * The wide picture of a game, faded into the theme's background. Without one its cover fills
 * the place, blurred, and so does `picture` where there is no game. There are never more than two in the page: the one leaving and the one
 * arriving, which is shown once it is ready to be drawn.
 */
export function BigHero({ game, picture = null }: { game: DetectedGame | null; picture?: string | null }) {
  const { artOf, wantArt, still } = useBigPicture();
  const { usableCover, markBroken } = useBrokenCovers();
  const [pictures, setPictures] = useState<HeroPicture[]>([]);
  const nextKey = useRef(1);
  const gameId = game?.id ?? null;
  const art = gameId ? artOf(gameId) : null;
  const hero = usableCover(art?.hero ?? null);
  const cover = usableCover(game ? coverOf(game) : picture);
  const url = hero ?? cover;
  const isCover = hero === null;

  useEffect(() => {
    let gone = false;
    let fade = 0;
    const first = pictures.length === 0;
    const wait = window.setTimeout(
      () => {
        if (gameId) wantArt([gameId]);
        const show = () => {
          if (gone) return;
          const picture = { key: nextKey.current++, url, isCover };
          setPictures((shown) => (still ? [picture] : [...shown.slice(-1), picture]));
          fade = window.setTimeout(() => setPictures((shown) => shown.slice(-1)), HERO_FADE_MS);
        };
        if (!url) {
          show();
          return;
        }
        const image = new Image();
        image.src = url;
        image.decode().then(show, () => {
          // A picture that does not open gives way to the cover, a cover to nothing
          if (!gone) markBroken(url);
        });
      },
      first ? 0 : HERO_WAIT_MS
    );
    return () => {
      gone = true;
      window.clearTimeout(wait);
      window.clearTimeout(fade);
      setPictures((shown) => (shown.length > 1 ? shown.slice(-1) : shown));
    };
    // The pictures already shown are what this effect changes, not what it depends on
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gameId, url, isCover, still, wantArt, markBroken]);

  return (
    <div className="big-hero" aria-hidden="true">
      {pictures.map(
        (picture, index) =>
          picture.url && (
            <img
              key={picture.key}
              src={picture.url}
              data-leaving={index < pictures.length - 1 ? "" : undefined}
              alt=""
              draggable={false}
              className={picture.isCover ? "big-hero-cover" : "big-hero-art"}
            />
          )
      )}
    </div>
  );
}

/** The logo of a game, or its title in the letters of the theme. */
export function BigTitle({ game }: { game: DetectedGame }) {
  const { artOf } = useBigPicture();
  const { usableCover, markBroken } = useBrokenCovers();
  const logo = usableCover(artOf(game.id)?.logo ?? null);
  return (
    <h1 className="big-title" data-logo={logo ? "" : undefined}>
      {logo ? <img src={logo} alt={game.title} draggable={false} onError={() => markBroken(logo)} /> : game.title}
    </h1>
  );
}

/** `brief`: only what the game is and how it stands, where its figures are told elsewhere. */
export function BigFacts({ game, brief }: { game: DetectedGame; brief?: boolean }) {
  const { t } = useI18n();
  const { isRunning } = useBigPicture();
  const factsOf = useFacts();
  return (
    <p className="big-facts">
      {isRunning(game.id) && <span className="big-chip">{t("detail.running")}</span>}
      {factsOf(game, brief).map((fact) => (
        <span key={fact}>{fact}</span>
      ))}
    </p>
  );
}

/** The cover of a game, or its title on a plain card. */
export function BigCover({ game }: { game: DetectedGame }) {
  const { usableCover, markBroken } = useBrokenCovers();
  const cover = usableCover(coverOf(game));
  return (
    <span className="big-cover" data-absent={game.isInstalled ? undefined : ""}>
      {cover ? (
        <Cover url={cover} onError={() => markBroken(cover)} />
      ) : (
        <span className="big-cover-blank">{game.title}</span>
      )}
    </span>
  );
}

/** A choice over a list: what it is about, for who cannot see it, and what is chosen. */
export function BigFilter({ icon, label, value, text, isSet, onClick }: {
  icon: ReactNode;
  label: string;
  value: string;
  /** What is written on it, when it is not `value`. */
  text?: string;
  isSet: boolean;
  onClick: () => void;
}) {
  return (
    <button type="button" className="big-filter" data-set={isSet ? "" : undefined} aria-label={`${label}: ${value}`} onClick={onClick}>
      {icon}
      <span>{text ?? value}</span>
    </button>
  );
}

/* ------------------------------------------------------------------- lists */

/**
 * A list as tall as the screen: it goes on behind what is written over and under it on the page.
 * How much room that takes is measured, since it depends on the language and on the size of the
 * text: `--over` and `--under` keep the first and the last row, and whatever is selected, clear.
 */
export function BigScroll({ className, children }: { className: string; children: ReactNode }) {
  const scrollRef = useRef<HTMLDivElement>(null);
  /** What is left free between the two. */
  const clearRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const scroll = scrollRef.current;
    const clear = clearRef.current;
    if (!scroll || !clear) return;
    const measure = () => {
      const all = scroll.getBoundingClientRect();
      const free = clear.getBoundingClientRect();
      scroll.style.setProperty("--over", `${Math.max(0, free.top - all.top)}px`);
      scroll.style.setProperty("--under", `${Math.max(0, all.bottom - free.bottom)}px`);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(scroll);
    observer.observe(clear);
    return () => observer.disconnect();
  }, []);
  return (
    <>
      <div ref={scrollRef} className={`${className} scroll-area`}>
        {children}
      </div>
      <div ref={clearRef} className="big-clear" />
    </>
  );
}

/** What `BigScroll` keeps clear at the top and at the bottom of a list, in pixels. */
export function clearOf(scroller: HTMLElement): { over: number; under: number } {
  const { scrollPaddingTop, scrollPaddingBottom } = getComputedStyle(scroller);
  return { over: parseFloat(scrollPaddingTop) || 0, under: parseFloat(scrollPaddingBottom) || 0 };
}

/* ------------------------------------------------------------------ footer */

export type HintName = "confirm" | "back" | "search" | "details" | "filters" | "menu" | "before" | "after" | "jump";

const HINTS: Record<HintName, { command: BigCommand; buttons: readonly PadButton[]; keys: string }> = {
  confirm: { command: { type: "confirm" }, buttons: ["a"], keys: "↵" },
  back: { command: { type: "back" }, buttons: ["b"], keys: "Esc" },
  search: { command: { type: "search" }, buttons: ["x"], keys: "F" },
  details: { command: { type: "details" }, buttons: ["y"], keys: "I" },
  filters: { command: { type: "filters" }, buttons: ["view"], keys: "R" },
  menu: { command: { type: "menu" }, buttons: ["menu"], keys: "M" },
  before: { command: { type: "page", delta: -1 }, buttons: ["lb"], keys: "Q" },
  after: { command: { type: "page", delta: 1 }, buttons: ["rb"], keys: "E" },
  jump: { command: { type: "jump", delta: 1 }, buttons: ["lt", "rt"], keys: "Pg↑ Pg↓" },
};

export interface Hint {
  name: HintName;
  label: string;
  /** Other keys of the keyboard than the usual ones; empty when the keyboard has none. */
  keys?: string;
  /** There is something to see to there. */
  isWarning?: boolean;
}

/** The sign of a button on the controller in use, or the key that does the same. */
export function BigGlyph({ name, keys }: { name: HintName; keys?: string }) {
  const { device } = useBigInput();
  const hint = HINTS[name];
  const signs = device === "keyboard" ? [keys ?? hint.keys] : hint.buttons.map((button) => padLabel(device, button));
  return (
    <>
      {signs.filter(Boolean).map((sign) => (
        <kbd key={sign} className="big-glyph" data-round={device !== "keyboard" && sign.length === 1 ? "" : undefined}>
          {/* Few fonts have the two windows of Xbox's View button: they are drawn */}
          {sign === PAD_LABELS.xbox.view ? <Copy aria-hidden="true" /> : sign}
        </kbd>
      ))}
    </>
  );
}

/** What is further down, out of sight: the name of it, which can be clicked. */
export function BigNext({ label }: { label: string }) {
  const { perform } = useBigInput();
  return (
    <button
      type="button"
      tabIndex={-1}
      className="big-next"
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => perform({ type: "move", direction: "down", repeat: false })}
    >
      <ChevronDown aria-hidden="true" />
      <span>{label}</span>
    </button>
  );
}

/** What the buttons do here, each of which can be clicked too, and what is further down. */
export function BigFooter({ hints, next }: { hints: readonly Hint[]; next?: string }) {
  const { device, perform } = useBigInput();
  return (
    <footer className="big-footer">
      {next && <BigNext label={next} />}
      <div className="big-hints">
        {hints
          .filter((hint) => device !== "keyboard" || hint.keys !== "")
          .map((hint) => (
            <button
              key={hint.name}
              type="button"
              tabIndex={-1}
              // The click must find the focus where it was
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => perform(HINTS[hint.name].command)}
            >
              <BigGlyph name={hint.name} keys={hint.keys} />
              <span>{hint.label}</span>
              {hint.isWarning && <TriangleAlert aria-hidden="true" className="big-failed" />}
            </button>
          ))}
      </div>
    </footer>
  );
}

/* ----------------------------------------------------------- time and power */

interface BatteryState extends EventTarget {
  charging: boolean;
  level: number;
}

/**
 * The battery of a laptop or of a handheld PC; `null` where there is none to speak of, and on a
 * Mac, whose webview does not tell.
 */
function useBattery(): { charging: boolean; percent: number } | null {
  const [battery, setBattery] = useState<{ charging: boolean; percent: number } | null>(null);
  useEffect(() => {
    const source = navigator as Navigator & { getBattery?: () => Promise<BatteryState> };
    let state: BatteryState | null = null;
    let gone = false;
    const read = () => {
      if (!state) return;
      const percent = Math.round(state.level * 100);
      // A PC without a battery says it is charging and full, just like one that is
      setBattery(state.charging && percent === 100 ? null : { charging: state.charging, percent });
    };
    source
      .getBattery?.()
      .then((found) => {
        if (gone) return;
        state = found;
        read();
        found.addEventListener("levelchange", read);
        found.addEventListener("chargingchange", read);
      })
      .catch(() => {});
    return () => {
      gone = true;
      state?.removeEventListener("levelchange", read);
      state?.removeEventListener("chargingchange", read);
    };
  }, []);
  return battery;
}

/** The time as the language writes it, right at every minute. */
export function useClock(): string {
  const { lang } = useI18n();
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let timer = 0;
    const tick = () => {
      setNow(new Date());
      timer = window.setTimeout(tick, 60_000 - (Date.now() % 60_000) + 50);
    };
    tick();
    return () => window.clearTimeout(timer);
  }, []);
  return new Intl.DateTimeFormat(lang, { hour: "2-digit", minute: "2-digit" }).format(now);
}

/** The loudspeaker, with fewer waves the lower the volume is. */
export function VolumeIcon({ volume: { percent, muted } }: { volume: PcVolume }) {
  const Icon = muted || percent === 0 ? VolumeX : percent < 50 ? Volume1 : Volume2;
  return <Icon aria-hidden="true" />;
}

const NETWORKS: Record<PcNetwork, { icon: typeof Wifi; label: MessageKey }> = {
  wired: { icon: EthernetPort, label: "big.wired" },
  wireless: { icon: Wifi, label: "big.wireless" },
  other: { icon: Globe, label: "big.connected" },
  offline: { icon: WifiOff, label: "big.offline" },
};

/**
 * What stays at the top of every page: the search, with the words the page is searched for, the
 * volume, the network, the battery where there is one, the time. A sign each: what needs a word
 * is only that there is no network, since the Store and the news stay empty for that.
 */
export function BigStatus({ search, onVolume }: { search: string; onVolume: () => void }) {
  const { t } = useI18n();
  const { perform } = useBigInput();
  const { volume, network, battery: batteryOfMac } = usePcStatus();
  const battery = useBattery() ?? batteryOfMac;
  const clock = useClock();
  const Icon = battery?.charging
    ? BatteryCharging
    : (battery?.percent ?? 0) > 70
      ? BatteryFull
      : (battery?.percent ?? 0) > 25
        ? BatteryMedium
        : BatteryLow;
  return (
    <div className="big-status">
      <button
        type="button"
        aria-label={search ? `${t("common.search")}: ${search}` : t("common.search")}
        data-set={search ? "" : undefined}
        // With the mouse the focus stays on what was selected
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => perform({ type: "search" })}
      >
        <Search aria-hidden="true" />
        {search && <span>{search}</span>}
      </button>
      {volume && (
        <button
          type="button"
          aria-label={`${t("big.volume")}: ${volume.muted ? t("big.muted") : `${volume.percent}%`}`}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onVolume}
        >
          <VolumeIcon volume={volume} />
        </button>
      )}
      {network && <NetworkSign network={network} />}
      {battery && (
        <span>
          <Icon aria-hidden="true" />
          {battery.percent}%
        </span>
      )}
      <time>{clock}</time>
    </div>
  );
}

function NetworkSign({ network }: { network: PcNetwork }) {
  const { t } = useI18n();
  const { icon: Icon, label } = NETWORKS[network];
  return (
    <span className="big-network" data-offline={network === "offline" ? "" : undefined} title={t(label)}>
      <Icon role="img" aria-label={t(label)} />
      {network === "offline" && <span aria-hidden="true">{t(label)}</span>}
    </span>
  );
}

/* ----------------------------------------------------------------- dialogs */

export function BigPicker({ spec, onClose }: { spec: PickerSpec; onClose: () => void }) {
  useBigCommands(LAYER.dialog, (command) => {
    if (command.type === "back") {
      onClose();
      return true;
    }
    // Only going up and down and choosing: the rest would reach the menu this may be open over
    if (command.type === "move") return command.direction === "left" || command.direction === "right";
    return command.type !== "confirm";
  });
  const anyChosen = spec.options.some((option) => option.chosen);
  return (
    <BigLayer layer={LAYER.dialog} label={spec.title} className="big-veil">
      <div className="big-dialog">
        <h2>{spec.title}</h2>
        <div className="big-options scroll-area">
          {spec.options.map((option, index) => (
            <button
              key={option.id}
              type="button"
              className="big-option"
              aria-pressed={option.chosen ?? false}
              data-big-first={(anyChosen ? option.chosen : index === 0) ? "" : undefined}
              onClick={() => {
                onClose();
                spec.onPick(option.id);
              }}
            >
              <Check aria-hidden="true" data-shown={option.chosen ? "" : undefined} />
              <span>{option.label}</span>
              {option.note && <small>{option.note}</small>}
            </button>
          ))}
        </div>
      </div>
      <button type="button" tabIndex={-1} aria-hidden="true" className="big-veil-close" onClick={onClose} />
    </BigLayer>
  );
}

/** Asks before doing something. Where it cannot be taken back, saying no is the first choice. */
export function BigConfirm({ spec, onClose }: { spec: ConfirmSpec; onClose: () => void }) {
  const { t } = useI18n();
  useBigCommands(LAYER.confirm, (command) => {
    if (command.type !== "back") return false;
    onClose();
    return true;
  });
  return (
    <BigLayer layer={LAYER.confirm} label={spec.title} className="big-veil">
      <div className="big-dialog" data-confirm="">
        <h2>{spec.title}</h2>
        {spec.text && <p>{spec.text}</p>}
        {spec.note && <p className="big-note">{spec.note}</p>}
        <div className="big-actions" data-yes-first={spec.isHarmless ? "" : undefined}>
          <button type="button" className="big-button" data-big-first={spec.isHarmless ? undefined : ""} onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button
            type="button"
            className="big-button"
            data-primary={spec.isHarmless ? "" : undefined}
            data-big-first={spec.isHarmless ? "" : undefined}
            onClick={() => {
              onClose();
              spec.onConfirm();
            }}
          >
            {spec.confirmLabel}
          </button>
        </div>
      </div>
    </BigLayer>
  );
}

/** The button that starts a game, or leads to installing it; to the way back, when it is open. */
export function PlayButton({ game, first }: { game: DetectedGame; first?: boolean }) {
  const { t } = useI18n();
  const { play, isRunning } = useBigPicture();
  const isOpen = isRunning(game.id);
  return (
    <button
      type="button"
      className="big-button"
      data-primary=""
      data-big-play=""
      data-big-first={first ? "" : undefined}
      onClick={() => play(game)}
    >
      {isOpen ? <Gamepad2 aria-hidden="true" /> : <Play aria-hidden="true" className="fill-current" />}
      <span>{t(isOpen ? "big.nowPlaying" : "big.play")}</span>
    </button>
  );
}
