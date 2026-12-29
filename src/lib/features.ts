import { useSyncExternalStore } from "react";
import { getPlatformFeatures } from "./backend";
import { featuresOf, isMac } from "./platform";
import type { PlatformFeatures } from "../types/game";

/** What this system can do. Asked once, at startup; until the answer, what its kind is known for. */
let current: PlatformFeatures = featuresOf(isMac ? "mac" : "windows");
const listeners = new Set<() => void>();

export function useFeatures(): PlatformFeatures {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current
  );
}

export async function loadFeatures(): Promise<void> {
  current = { ...current, ...(await getPlatformFeatures()) };
  listeners.forEach((listener) => listener());
}
