/**
 * The system Kanso runs on, known before anything is drawn: the words, the keys and the layout
 * depend on it. What that system can do is the backend's to say (src/lib/features.ts); until it
 * answers, and in the browser preview, `featuresOf` stands in for it.
 */
import { isTauri } from "@tauri-apps/api/core";
import type { PlatformFeatures } from "../types/game";

export type Platform = "mac" | "windows";

/**
 * The system of a page, from `navigator.platform`. The browser preview can show the other one
 * with `?platform=mac` or `?platform=windows`: `previewSearch` is its query, `null` in the app.
 * Linux, where Kanso is only built, follows Windows.
 */
export function platformOf(navigatorPlatform: string, previewSearch: string | null): Platform {
  const asked = previewSearch === null ? null : new URLSearchParams(previewSearch).get("platform");
  if (asked === "mac" || asked === "windows") return asked;
  return /^mac/i.test(navigatorPlatform) ? "mac" : "windows";
}

/** Always false outside a page: the tests ask for each system by name. */
export const isMac =
  typeof window !== "undefined" && platformOf(navigator.platform, isTauri() ? null : window.location.search) === "mac";

/** The stores whose client was never made for the Mac (`WITHOUT_A_MAC_CLIENT` in the backend). */
const WITHOUT_A_MAC_CLIENT: readonly string[] = ["ubisoft", "xbox", "amazon", "rockstar", "hoyoplay"];

/** The stores and folders Kanso can scan, in the order they are shown. */
export const SCANNABLE_PLATFORMS = [
  "steam",
  "epic",
  "gog",
  "ubisoft",
  "ea",
  "Battle.net",
  "xbox",
  "amazon",
  "rockstar",
  "riot",
  "hoyoplay",
  "emulators",
  "customFolders",
  "customExecutables",
] as const;

/** What the backend of `platform` answers. */
export function featuresOf(platform: Platform): PlatformFeatures {
  const mac = platform === "mac";
  return {
    os: mac ? "macos" : "windows",
    scanners: SCANNABLE_PLATFORMS.filter((id) => !mac || !WITHOUT_A_MAC_CLIENT.includes(id)),
    dlss: !mac,
    guideButton: !mac,
    gamePass: !mac,
    region: null,
  };
}
