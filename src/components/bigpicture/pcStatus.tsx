import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { getPcStatus, setPcVolume } from "../../lib/backend";
import type { PcStatus, PcVolume } from "../../types/game";

/** Between two looks: the remote of the TV, a keyboard and Windows itself change the volume too. */
const LOOK_MS = 2000;

const UNKNOWN: PcStatus = { volume: null, network: null };

interface PcStatusValue extends PcStatus {
  setVolume: (volume: PcVolume) => void;
}

const PcStatusContext = createContext<PcStatusValue>({ ...UNKNOWN, setVolume: () => {} });

const isSame = (a: PcStatus, b: PcStatus) =>
  a.network === b.network &&
  a.volume?.percent === b.volume?.percent &&
  a.volume?.muted === b.volume?.muted &&
  a.battery?.percent === b.battery?.percent &&
  a.battery?.charging === b.battery?.charging;

/**
 * How loud the PC is, how it is connected and how charged a Mac is, for the parts that show it:
 * only those are drawn again when it changes. Windows is asked while `watching`, never behind a game.
 */
export function PcStatusProvider({ watching, onVolumeError, children }: {
  watching: boolean;
  onVolumeError: () => void;
  children: ReactNode;
}) {
  const [status, setStatus] = useState(UNKNOWN);
  /** The last volume chosen that Windows was not told yet. */
  const wanted = useRef<PcVolume | null>(null);
  const isTelling = useRef(false);
  /** Grows with every choice: what was read before the last one is old. */
  const choices = useRef(0);
  const failed = useRef(onVolumeError);
  failed.current = onVolumeError;

  const look = useCallback(async () => {
    const before = choices.current;
    const found = await getPcStatus();
    setStatus((now) => {
      const isOld = isTelling.current || choices.current !== before;
      const next = isOld ? { ...found, volume: now.volume } : found;
      return isSame(now, next) ? now : next;
    });
  }, []);

  useEffect(() => {
    if (!watching) return;
    let timer = 0;
    let gone = false;
    const again = async () => {
      await look().catch(() => {});
      if (!gone) timer = window.setTimeout(again, LOOK_MS);
    };
    void again();
    return () => {
      gone = true;
      window.clearTimeout(timer);
    };
  }, [watching, look]);

  const setVolume = useCallback(
    (volume: PcVolume) => {
      choices.current += 1;
      wanted.current = volume;
      setStatus((now) => ({ ...now, volume }));
      if (isTelling.current) return;
      isTelling.current = true;
      // One at a time, and always the last: with the stick held they come faster than Windows answers
      const tell = async () => {
        while (wanted.current) {
          const next = wanted.current;
          wanted.current = null;
          const became = await setPcVolume(next);
          if (!wanted.current) setStatus((now) => ({ ...now, volume: became }));
        }
      };
      tell()
        .catch(() => {
          wanted.current = null;
          failed.current();
        })
        .finally(() => {
          isTelling.current = false;
          void look().catch(() => {});
        });
    },
    [look]
  );

  const value = useMemo(() => ({ ...status, setVolume }), [status, setVolume]);
  return <PcStatusContext.Provider value={value}>{children}</PcStatusContext.Provider>;
}

export function usePcStatus(): PcStatusValue {
  return useContext(PcStatusContext);
}
