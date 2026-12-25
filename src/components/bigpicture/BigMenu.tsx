import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowDownToLine, FolderSync, LogOut, Monitor, Moon, Power, RotateCcw, Settings } from "lucide-react";
import { useI18n, type MessageKey } from "../../i18n";
import { getPowerActions } from "../../lib/backend";
import { SCREENSAVER_CHOICES } from "../../lib/bigPicture";
import type { AppUpdateInfo, BigPictureConfig, DetectedGame, PowerAction } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { BigLayer, focusFirst, LAYER, useBigCommands } from "./bigInput";

const POWER: Record<PowerAction, { icon: typeof Power; label: MessageKey; ask: MessageKey }> = {
  sleep: { icon: Moon, label: "big.sleep", ask: "big.sleepAsk" },
  restart: { icon: RotateCcw, label: "big.restart", ask: "big.restartAsk" },
  shutDown: { icon: Power, label: "big.shutDown", ask: "big.shutDownAsk" },
};

/** The menu itself, and the two lists it leads to. */
type List = "menu" | "settings" | "power";
const TITLES: Record<List, MessageKey> = { menu: "big.menu", settings: "big.settings", power: "big.power" };

interface BigMenuProps {
  update: AppUpdateInfo | null;
  isScanning: boolean;
  /** A game that is open now, if any: turning the PC off would close it. */
  openGame: DetectedGame | null;
  onScan: () => void;
  onOpenUpdate: () => void;
  onPower: (action: PowerAction) => void;
  onExit: () => void;
  onQuit: () => void;
  onChange: (patch: Partial<BigPictureConfig>) => void;
  onClose: () => void;
}

function Item({ icon, label, note, value, isOn, first, disabled, onClick }: {
  icon?: ReactNode;
  label: string;
  note?: string;
  /** What is chosen now, on the right. */
  value?: string;
  /** For what can be switched: whether it is on. */
  isOn?: boolean;
  first?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className="big-menu-item"
      role={isOn === undefined ? undefined : "switch"}
      aria-checked={isOn}
      aria-disabled={disabled}
      data-big-first={first ? "" : undefined}
      onClick={() => !disabled && onClick()}
    >
      {icon}
      <span>
        {label}
        {note && <small>{note}</small>}
      </span>
      {value && <em>{value}</em>}
      {isOn !== undefined && <i className="big-switch" aria-hidden="true" />}
    </button>
  );
}

/** What is about Kanso and the PC, and not about a game: leaving, looking for games, the choices. */
export function BigMenu(props: BigMenuProps) {
  const { update, isScanning, openGame, onScan, onOpenUpdate, onPower, onExit, onQuit, onChange, onClose } = props;
  const { t } = useI18n();
  const { config, confirm, pick } = useBigPicture();
  const [list, setList] = useState<List>("menu");
  const [powerActions, setPowerActions] = useState<PowerAction[]>([]);
  const listRef = useRef<HTMLDivElement>(null);
  const before = useRef<List>("menu");

  useEffect(() => {
    let gone = false;
    getPowerActions()
      .then((actions) => {
        if (!gone) setPowerActions(actions);
      })
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, []);

  useBigCommands(LAYER.dialog, (command) => {
    if (command.type === "back" && list !== "menu") setList("menu");
    else if (command.type === "back" || command.type === "menu") onClose();
    else return command.type === "move" && (command.direction === "left" || command.direction === "right");
    return true;
  });

  // One list takes the place of the other: the focus goes to what replaced what it was on
  useEffect(() => {
    if (list !== before.current) focusFirst(listRef.current);
    before.current = list;
  }, [list]);

  const settings = config.bigPicture;
  const minutesLabel = (minutes: number) =>
    minutes === 0 ? t("big.screensaverNever") : t("big.screensaverAfter", { minutes });
  const askPower = (action: PowerAction) =>
    confirm({
      title: t(POWER[action].ask),
      text: openGame
        ? t(action === "sleep" ? "big.gameOpen" : "big.gameOpenUnsaved", { title: openGame.title })
        : undefined,
      confirmLabel: t(POWER[action].label),
      onConfirm: () => onPower(action),
    });

  return (
    <BigLayer layer={LAYER.dialog} label={t("big.menu")} className="big-veil">
      <div ref={listRef} className="big-menu scroll-area">
        <h2>{t(TITLES[list])}</h2>
        {list === "settings" && (
          <>
            <Item
              first
              label={t("big.startIn")}
              note={t("big.startInNote")}
              isOn={settings.startIn}
              onClick={() => onChange({ startIn: !settings.startIn })}
            />
            <Item label={t("big.sounds")} isOn={settings.sounds} onClick={() => onChange({ sounds: !settings.sounds })} />
            <Item
              label={t("big.compactLibrary")}
              note={t("big.compactLibraryNote")}
              isOn={settings.compactLibrary}
              onClick={() => onChange({ compactLibrary: !settings.compactLibrary })}
            />
            <Item
              label={t("big.screensaver")}
              note={t("big.screensaverNote")}
              value={minutesLabel(settings.screensaverMinutes)}
              onClick={() =>
                pick({
                  title: t("big.screensaver"),
                  options: SCREENSAVER_CHOICES.map((minutes) => ({
                    id: String(minutes),
                    label: minutesLabel(minutes),
                    chosen: settings.screensaverMinutes === minutes,
                  })),
                  onPick: (id) => onChange({ screensaverMinutes: Number(id) }),
                })
              }
            />
          </>
        )}
        {list === "power" &&
          powerActions.map((action, index) => {
            const { icon: Icon, label } = POWER[action];
            return (
              <Item
                key={action}
                first={index === 0}
                icon={<Icon aria-hidden="true" />}
                label={t(label)}
                onClick={() => askPower(action)}
              />
            );
          })}
        {list === "menu" && (
          <>
            <Item
              icon={<Monitor aria-hidden="true" />}
              label={t("big.exit")}
              first={before.current === "menu"}
              onClick={onExit}
            />
            <Item
              icon={<FolderSync aria-hidden="true" />}
              label={isScanning ? t("header.scanning") : t("big.scan")}
              disabled={isScanning}
              onClick={onScan}
            />
            {update && (
              <Item
                icon={<ArrowDownToLine aria-hidden="true" />}
                label={t("header.updateAvailable", { version: update.version })}
                note={t("big.updateNote")}
                onClick={onOpenUpdate}
              />
            )}
            <Item
              icon={<Settings aria-hidden="true" />}
              label={t("big.settings")}
              first={before.current === "settings"}
              onClick={() => setList("settings")}
            />
            {powerActions.length > 0 && (
              <Item
                icon={<Power aria-hidden="true" />}
                label={t("big.power")}
                first={before.current === "power"}
                onClick={() => setList("power")}
              />
            )}
            <Item
              icon={<LogOut aria-hidden="true" />}
              label={t("big.quit")}
              onClick={() => confirm({ title: t("big.quitAsk"), confirmLabel: t("big.quit"), onConfirm: onQuit })}
            />
          </>
        )}
      </div>
      <button type="button" tabIndex={-1} aria-hidden="true" className="big-veil-close" onClick={onClose} />
    </BigLayer>
  );
}
