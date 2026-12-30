/** The screens of Big Picture that the site shows, and their pictures in `docs/screenshots/`. */
export const BIG_PICTURE_VIEWS = [
  ["home", "big-picture"],
  ["library", "big-picture-library"],
  ["store", "big-picture-store"],
  ["tonight", "big-picture-tonight"],
  ["now", "big-picture-now"],
  ["stats", "big-picture-stats"],
  ["search", "big-picture-search"],
] as const;

export type BigPictureView = (typeof BIG_PICTURE_VIEWS)[number][0];
