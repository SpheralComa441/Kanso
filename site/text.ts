import type { ReactNode } from "react";
import type { BigPictureView } from "./games";

/** Everything the site says. Both languages have this shape, or `npm run site` does not compile. */
export type SiteText = {
  lang: "en" | "it";
  title: string;
  description: string;
  otherLanguage: { lang: "en" | "it"; label: string };
  skip: string;
  nav: Record<"label" | "deals" | "dlss" | "bigPicture" | "plugins" | "privacy" | "download" | "source", string>;
  hero: Record<"title" | "lede" | "windows" | "mac" | "needs" | "firstTime", string>;
  themes: { label: string; text: string; guide: ReactNode };
  mini: Record<
    "label" | "search" | "scan" | "library" | "all" | "platform" | "playTime" | "never" | "play" | "caption" | "captionFilter",
    string
  > & { tabs: [string, string, string, string, string] };
  stores: { title: string; text: ReactNode; both: string; windows: string; loose: string; looseItems: string[] };
  deals: { title: string; text: ReactNode; alt: string };
  dlss: { title: string; text: ReactNode; alt: string };
  bigPicture: {
    title: string;
    text: ReactNode;
    pick: string;
    views: Record<BigPictureView, { name: string; text: string }>;
    guide: ReactNode;
  };
  plugins: { title: string; text: ReactNode; items: string[]; guide: ReactNode; alt: string };
  more: { title: string; statsAlt: string; gameAlt: string; items: [string, string][] };
  privacy: { title: string; items: [string, ReactNode][] };
  download: {
    title: string;
    windows: DownloadText;
    mac: DownloadText;
    check: ReactNode;
    young: ReactNode;
  };
  footer: { links: [string, string][]; page: string; marks: string };
};

export type DownloadText = { name: string; needs: string; button: string; steps: ReactNode[]; why: string };
