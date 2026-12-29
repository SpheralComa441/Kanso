// Builds the site of Kanso, https://spheralcoma441.github.io/Kanso/, into dist-site/.
//
//   npm run site
//
// The pages are React components turned into plain HTML: what reaches the browser is that, two
// small scripts and no React. What the site shows of Kanso is Kanso's own: the themes come from
// src/lib/themes.ts, the logo from src/components/, the fonts from src/fonts.css, the pictures
// from docs/screenshots/.
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "dist-site");
const from = (...path) => join(ROOT, ...path);
const to = (...path) => join(OUT, ...path);

/** Width and height of a WebP file (lossy, lossless or extended). */
function webpSize(file) {
  const bytes = readFileSync(file);
  const kind = bytes.toString("latin1", 12, 16);
  if (kind === "VP8X") return [bytes.readUIntLE(24, 3) + 1, bytes.readUIntLE(27, 3) + 1];
  if (kind === "VP8 ") return [bytes.readUInt16LE(26) & 0x3fff, bytes.readUInt16LE(28) & 0x3fff];
  if (kind === "VP8L") {
    const bits = bytes.readUInt32LE(21);
    return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
  }
  throw new Error(`${file} is not a WebP picture`);
}

const fontStack = (name) => (name ? `"${name}", system-ui, sans-serif` : null);
/** The corners of the "cut" cards, on covers of 3:4 (`.game-card` in src/index.css). */
const CUT_CORNERS = "polygon(8% 0, 92% 0, 100% 6%, 100% 94%, 92% 100%, 8% 100%, 0 94%, 0 6%)";

/** What a theme of Kanso says, as the variables that style.css reads. */
function themeVariables({ colors: c, colorScheme, fontFamily, typography: type, layout, cards, shapes, effects, icons }) {
  const body = fontStack(fontFamily) ?? "system-ui, sans-serif";
  const gradient = effects.backgroundGradient;
  return {
    "color-scheme": colorScheme,
    "--bg": c.background,
    "--backdrop": gradient.length ? `linear-gradient(${effects.backgroundAngle}deg, ${gradient.join(", ")})` : "none",
    "--surface": c.surface,
    "--elevated": c.elevated,
    "--border": c.border,
    "--border-strong": c.borderStrong,
    "--text": c.text,
    "--text-2": c.textSecondary,
    "--muted": c.textMuted,
    "--faint": c.textFaint,
    "--accent-color": c.accent,
    "--accent-hover": c.accentHover,
    "--on-accent": c.onAccent,
    "--accent-2": c.accentSecondary,
    "--nav-heading": layout.navHeadings === "secondary" ? c.accentSecondary : c.accent,
    "--nav-page": layout.navPages === "accent" ? c.accent : c.accentSecondary,
    "--font-body": body,
    "--font-heading": fontStack(type.headingFont) ?? body,
    "--font-label": fontStack(type.labelFont) ?? body,
    "--heading-weight": type.headingWeight ?? 600,
    "--heading-case": type.headingUppercase ? "uppercase" : "none",
    "--heading-spacing": `${type.headingSpacing}em`,
    "--radius-control": `${shapes.controlRadius}px`,
    "--radius-panel": `${shapes.panelRadius}px`,
    "--radius-chip": `${shapes.chipRadius}px`,
    "--radius-card": cards.shape === "rounded" ? `${layout.cardRadius}px` : "0px",
    "--card-clip": cards.shape === "cut" ? CUT_CORNERS : "none",
    "--icon-stroke": icons.strokeWidth,
  };
}

/** The @font-face rules of src/fonts.css that `families` need, for the languages of the site. */
function siteFonts(families) {
  const rules = readFileSync(from("src/fonts.css"), "utf8").match(/@font-face \{[^}]+\}/g);
  const wanted = rules.filter((rule) => {
    const family = rule.match(/font-family: "([^"]+)"/)[1];
    return families.has(family) && /-latin(-ext)?-wght/.test(rule);
  });
  return wanted.map((rule) =>
    rule.replace(/url\("([^"]+)"\)/, (_, path) => {
      const file = path.split("/").pop();
      cpSync(from("node_modules", path), to("fonts", file));
      return `url("fonts/${file}")`;
    })
  );
}

rmSync(OUT, { recursive: true, force: true });
mkdirSync(to("it"), { recursive: true });

const vite = await createServer({
  root: ROOT,
  configFile: false,
  logLevel: "warn",
  appType: "custom",
  server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
try {
  const { BUILTIN_THEMES } = await vite.ssrLoadModule("/src/lib/themes.ts");
  const { Page } = await vite.ssrLoadModule("/site/Page.tsx");
  const { en } = await vite.ssrLoadModule("/site/text.en.tsx");
  const { it } = await vite.ssrLoadModule("/site/text.it.tsx");

  const shots = readdirSync(from("docs/screenshots")).filter((name) => name.endsWith(".webp"));
  const sizes = Object.fromEntries(
    shots.map((name) => [name.replace(".webp", ""), webpSize(from("docs/screenshots", name))])
  );

  const used = new Set();
  for (const [text, file, root] of [
    [en, "index.html", ""],
    [it, "it/index.html", "../"],
  ]) {
    const html = renderToStaticMarkup(createElement(Page, { text, themes: BUILTIN_THEMES, root, sizes }));
    for (const [, name] of html.matchAll(/screenshots\/([\w-]+\.webp)/g)) used.add(name);
    writeFileSync(to(file), `<!doctype html>\n${html}\n`);
  }
  for (const name of used) cpSync(from("docs/screenshots", name), to("screenshots", name));

  const families = new Set(
    BUILTIN_THEMES.flatMap((theme) => [theme.fontFamily, theme.typography.headingFont, theme.typography.labelFont])
  );
  const rules = BUILTIN_THEMES.map((theme) => {
    const slug = theme.id.split(":")[1];
    const body = Object.entries(themeVariables(theme)).map(([name, value]) => `  ${name}: ${value};`);
    return `[data-theme="${slug}"],\n[data-swatch="${slug}"] {\n${body.join("\n")}\n}`;
  });
  writeFileSync(to("themes.css"), [...siteFonts(families), ...rules].join("\n\n") + "\n");
} finally {
  await vite.close();
}

cpSync(from("site/covers"), to("covers"), { recursive: true });
for (const name of ["style.css", "theme.js", "main.js", "social-en.jpg", "social-it.jpg"]) cpSync(from("site", name), to(name));
cpSync(from("src-tauri/icons/32x32.png"), to("icon-32.png"));
cpSync(from("src-tauri/icons/128x128@2x.png"), to("icon-256.png"));
cpSync(from("public/font-licenses.txt"), to("font-licenses.txt"));

console.log("The site is in dist-site/. To see it: npx vite preview --outDir dist-site");
