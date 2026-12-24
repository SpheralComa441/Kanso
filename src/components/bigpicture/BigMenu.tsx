import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowDownToLine, FolderSync, Monitor, Power, Settings } from "lucide-react";
import { useI18n } from "../../i18n";
import type { AppUpdateInfo, BigPictureConfig } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { BigLayer, focusFirst, LAYER, useBigCommands } from "./bigInput";

interface BigMenuProps {
  update: AppUpdateInfo | null;
  isScanning: boolean;
  onScan: () => void;
  onOpenUpdate: () => void;
  onExit: () => void;
  onQuit: () => void;
  onChange: (patch: Partial<BigPictureConfig>) => void;
  onClose: () => void;
}

function Item({ icon, label, note, isOn, first, disabled, onClick }: {
  icon?: ReactNode;
  label: string;
  note?: string;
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
      {isOn !== undefined && <i className="big-switch" aria-hidden="true" />}
    </button>
  );
}

/** What is about Kanso and not about a game: leaving, looking for games, the choices. */
export function BigMenu(props: BigMenuProps) {
  const { update, isScanning, onScan, onOpenUpdate, onExit, onQuit, onChange, onClose } = props;
  const { t } = useI18n();
  const { config, confirm } = useBigPicture();
  const [inSettings, setInSettings] = useState(false);
  const listRef = useRef<HTMLDivElement>(null);
  const wasInSettings = useRef(false);

  useBigCommands(LAYER.dialog, (command) => {
    if (command.type === "back" && inSettings) setInSettings(false);
    else if (command.type === "back" || command.type === "menu") onClose();
    else return command.type === "move" && (command.direction === "left" || command.direction === "right");
    return true;
  });

  // One list takes the place of the other: the focus goes to what replaced what it was on
  useEffect(() => {
    if (inSettings !== wasInSettings.current) focusFirst(listRef.current);
    wasInSettings.current = inSettings;
  }, [inSettings]);

  const settings = config.bigPicture;
  return (
    <BigLayer layer={LAYER.dialog} label={t("big.menu")} className="big-veil" >
      <div ref={listRef} className="big-menu scroll-area">
        <h2>{inSettings ? t("big.settings") : t("big.menu")}</h2>
        {inSettings ? (
          <Item
            first
            label={t("big.startIn")}
            note={t("big.startInNote")}
            isOn={settings.startIn}
            onClick={() => onChange({ startIn: !settings.startIn })}
          />
        ) : (
          <>
            <Item
              icon={<Monitor aria-hidden="true" />}
              label={t("big.exit")}
              first={!wasInSettings.current}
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
              first={wasInSettings.current}
              onClick={() => setInSettings(true)}
            />
            <Item
              icon={<Power aria-hidden="true" />}
              label={t("big.quit")}
              onClick={() =>
                confirm({ title: t("big.quitAsk"), confirmLabel: t("big.quit"), onConfirm: onQuit })
              }
            />
          </>
        )}
      </div>
      <button type="button" tabIndex={-1} aria-hidden="true" className="big-veil-close" onClick={onClose} />
    </BigLayer>
  );
}
