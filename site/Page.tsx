import {
  ArrowRight,
  ChartColumn,
  Download,
  House,
  Joystick,
  LibraryBig,
  Newspaper,
  PanelLeftClose,
  Play,
  RefreshCw,
  Search,
  Settings,
  Tag,
  Tv,
  type LucideIcon,
} from "lucide-react";
import type { ReactNode } from "react";
import { KansoMark } from "../src/components/KansoMark";
import type { Theme } from "../src/types/game";
import { BIG_PICTURE_VIEWS, GAMES, STORES } from "./games";
import { RELEASES, REPO, SITE } from "./links";
import type { DownloadText, SiteText } from "./text";

type PageProps = {
  text: SiteText;
  themes: Theme[];
  /** From this page to the root of the site: "" or "../". */
  root: string;
  /** Width and height of each screenshot, by file name. */
  sizes: Record<string, [number, number]>;
};

const slug = (theme: Theme) => theme.id.split(":")[1];
const TAB_ICONS: LucideIcon[] = [House, Tag, Newspaper, ChartColumn, Joystick];

export function Page({ text: t, themes, root, sizes }: PageProps) {
  const address = (lang: string) => (lang === "en" ? SITE : `${SITE}${lang}/`);
  const other = root + (t.otherLanguage.lang === "en" ? "" : `${t.otherLanguage.lang}/`) || "./";
  const shot = (name: string, alt: string, className?: string, lazy = true) => (
    <img
      src={`${root}screenshots/${name}.webp`}
      width={sizes[name][0]}
      height={sizes[name][1]}
      alt={alt}
      className={className}
      loading={lazy ? "lazy" : undefined}
      decoding="async"
    />
  );

  return (
    <html lang={t.lang} data-theme={slug(themes[0])}>
      <head>
        <meta charSet="utf-8" />
        {/* Nothing on this page comes from another site, and nothing is asked of one but GitHub's list of releases */}
        <meta
          httpEquiv="Content-Security-Policy"
          content="default-src 'self'; connect-src https://api.github.com; object-src 'none'; base-uri 'none'; form-action 'none'"
        />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>{t.title}</title>
        <meta name="description" content={t.description} />
        <link rel="canonical" href={address(t.lang)} />
        <link rel="alternate" hrefLang="en" href={address("en")} />
        <link rel="alternate" hrefLang="it" href={address("it")} />
        <link rel="alternate" hrefLang="x-default" href={address("en")} />
        <meta property="og:type" content="website" />
        <meta property="og:site_name" content="Kanso" />
        <meta property="og:title" content={t.title} />
        <meta property="og:description" content={t.description} />
        <meta property="og:url" content={address(t.lang)} />
        <meta property="og:image" content={`${SITE}social-${t.lang}.jpg`} />
        <meta property="og:image:width" content="1200" />
        <meta property="og:image:height" content="630" />
        <meta name="twitter:card" content="summary_large_image" />
        <link rel="icon" href={`${root}icon-32.png`} type="image/png" sizes="32x32" />
        <link rel="icon" href={`${root}icon-256.png`} type="image/png" sizes="256x256" />
        <link rel="apple-touch-icon" href={`${root}icon-256.png`} />
        <link rel="stylesheet" href={`${root}themes.css`} />
        <link rel="stylesheet" href={`${root}style.css`} />
        <script src={`${root}theme.js`} />
        <script type="module" src={`${root}main.js`} />
      </head>
      <body>
        <a className="skip" href="#content">
          {t.skip}
        </a>

        <header className="top wrap">
          <a className="brand" href="#content" aria-label="Kanso">
            <KansoMark decorative />
            <span>Kanso</span>
          </a>
          <nav aria-label={t.nav.label}>
            <a href="#deals">{t.nav.deals}</a>
            <a href="#dlss">{t.nav.dlss}</a>
            <a href="#big-picture">{t.nav.bigPicture}</a>
            <a href="#plugins">{t.nav.plugins}</a>
            <a href="#privacy">{t.nav.privacy}</a>
          </nav>
          <div className="aside">
            <a href={other} hrefLang={t.otherLanguage.lang} lang={t.otherLanguage.lang} data-language>
              {t.otherLanguage.label}
            </a>
            <a href={REPO} className="wide-only">
              {t.nav.source}
            </a>
            <a className="small-button" href="#download">
              {t.nav.download}
            </a>
          </div>
        </header>

        <main id="content">
          <section className="hero wrap">
            <div className="hero-words">
              <h1>{t.hero.title}</h1>
              <p className="lede">{t.hero.lede}</p>
              <div className="buttons">
                <a className="button" data-download="windows" data-then="#download-windows" href={`${RELEASES}/latest`}>
                  <Download aria-hidden />
                  {t.hero.windows}
                </a>
                <a className="button" data-download="mac" data-then="#download-mac" href={`${RELEASES}/latest`}>
                  <Download aria-hidden />
                  {t.hero.mac}
                </a>
              </div>
              <p className="quiet">
                {t.hero.needs} <a href="#download">{t.hero.firstTime}</a>
              </p>
            </div>
            <Miniature t={t} root={root} />
            <div className="under-window">
              <form className="themes needs-js" autoComplete="off">
                <fieldset>
                  <legend className="hidden">{t.themes.label}</legend>
                  {themes.map((theme, i) => (
                    <label key={theme.id} title={theme.name} data-swatch={slug(theme)}>
                      <input type="radio" name="theme" value={slug(theme)} defaultChecked={i === 0} aria-label={theme.name} />
                      <KansoMark decorative />
                    </label>
                  ))}
                </fieldset>
                <p>
                  <output className="theme-name">{themes[0].name}</output> {t.themes.text} {t.themes.guide}.
                </p>
              </form>
            </div>
          </section>

          <section className="stores wrap" id="stores">
            <div className="two">
              <h2>{t.stores.title}</h2>
              <div className="prose">{t.stores.text}</div>
            </div>
            <dl className="store-names">
              <div>
                <dt>{t.stores.both}</dt>
                {["Steam", "Epic Games", "GOG", "EA app", "Battle.net", "Riot Client"].map((name) => (
                  <dd key={name}>{name}</dd>
                ))}
              </div>
              <div>
                <dt>{t.stores.windows}</dt>
                {["Ubisoft Connect", "Xbox app", "Amazon Games", "Rockstar Games Launcher", "HoYoPlay"].map((name) => (
                  <dd key={name}>{name}</dd>
                ))}
              </div>
              <div className="loose">
                <dt>{t.stores.loose}</dt>
                {t.stores.looseItems.map((name) => (
                  <dd key={name}>{name}</dd>
                ))}
              </div>
            </dl>
          </section>

          <section className="deals wrap" id="deals">
            <figure className="from-left">{shot("store", t.deals.alt, "window")}</figure>
            <div className="prose">
              <h2>{t.deals.title}</h2>
              {t.deals.text}
            </div>
          </section>

          <section className="dlss wrap" id="dlss">
            <div className="prose">
              <h2>{t.dlss.title}</h2>
              {t.dlss.text}
            </div>
            <figure className="dialog">{shot("dlss", t.dlss.alt)}</figure>
          </section>

          <section className="big-picture" id="big-picture">
            <div className="wrap">
              <div className="two">
                <h2>{t.bigPicture.title}</h2>
                <div className="prose">
                  {t.bigPicture.text}
                  <p>
                    {t.bigPicture.guide}
                    <ArrowRight aria-hidden className="arrow" />
                  </p>
                </div>
              </div>
              <div className="screens">
                <div className="stage">
                  {BIG_PICTURE_VIEWS.map(([view, file]) => (
                    <figure key={view} data-view={view}>
                      {shot(file, t.bigPicture.views[view].text)}
                      <figcaption>{t.bigPicture.views[view].text}</figcaption>
                    </figure>
                  ))}
                </div>
                <fieldset>
                  <legend className="hidden">{t.bigPicture.pick}</legend>
                  {BIG_PICTURE_VIEWS.map(([view, file], i) => (
                    <label key={view}>
                      <input type="radio" name="big-picture" id={`bp-${view}`} defaultChecked={i === 0} />
                      {shot(file, "")}
                      <span>{t.bigPicture.views[view].name}</span>
                    </label>
                  ))}
                </fieldset>
              </div>
            </div>
          </section>

          <section className="plugins wrap" id="plugins">
            <figure className="dialog">{shot("plugins", t.plugins.alt)}</figure>
            <div className="prose">
              <h2>{t.plugins.title}</h2>
              {t.plugins.text}
              <ul className="chips">
                {t.plugins.items.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
              <p>
                {t.plugins.guide}
                <ArrowRight aria-hidden className="arrow" />
              </p>
            </div>
          </section>

          <section className="more wrap" id="more">
            <h2>{t.more.title}</h2>
            <div className="pair">
              {shot("statistics", t.more.statsAlt, "window")}
              {shot("game", t.more.gameAlt, "window")}
            </div>
            <dl>
              {t.more.items.map(([name, what]) => (
                <div key={name}>
                  <dt>{name}</dt>
                  <dd>{what}</dd>
                </div>
              ))}
            </dl>
          </section>

          <section className="privacy wrap" id="privacy">
            <h2>{t.privacy.title}</h2>
            <dl>
              {t.privacy.items.map(([name, what]) => (
                <div key={name}>
                  <dt>{name}</dt>
                  <dd>{what}</dd>
                </div>
              ))}
            </dl>
          </section>

          <section className="download" id="download">
            <div className="wrap">
              <KansoMark decorative className="giant" accent="currentColor" />
              <h2>{t.download.title}</h2>
              <div className="systems">
                <System id="windows" text={t.download.windows} />
                <System id="mac" text={t.download.mac} />
              </div>
              <div className="notes">
                <p>{t.download.check}</p>
                <p>{t.download.young}</p>
              </div>
            </div>
          </section>
        </main>

        <footer className="wrap">
          <ul>
            {t.footer.links.map(([name, href]) => (
              <li key={name}>
                <a href={href}>{name}</a>
              </li>
            ))}
          </ul>
          <div className="small-print">
            <p>{t.footer.page}</p>
            <p>{t.footer.marks}</p>
          </div>
        </footer>
      </body>
    </html>
  );
}

function System({ id, text }: { id: "windows" | "mac"; text: DownloadText }) {
  return (
    <article id={`download-${id}`}>
      <h3>{text.name}</h3>
      <p>
        {text.needs}
        <span data-release={id} />
      </p>
      <a className="button" data-download={id} href={`${RELEASES}/latest`}>
        <Download aria-hidden />
        {text.button}
      </a>
      <ol>
        {text.steps.map((step: ReactNode, i) => (
          <li key={i}>{step}</li>
        ))}
      </ol>
      <p>{text.why}</p>
    </article>
  );
}

/** Kanso's library, drawn with the colours, the fonts and the shapes of the theme in use. */
function Miniature({ t, root }: { t: SiteText; root: string }) {
  const count = (store: string) => GAMES.filter((game) => game.store === store).length;
  return (
    <figure className="miniature">
      <div className="kanso" role="group" aria-label={t.mini.label}>
        <div className="kanso-top" aria-hidden>
          <PanelLeftClose />
          <KansoMark decorative />
          <b>Kanso</b>
          <span className="kanso-search">
            <Search />
            {t.mini.search}
          </span>
          <span className="kanso-chip">
            <RefreshCw />
            {t.mini.scan}
          </span>
          <span className="kanso-chip">
            <Tv />
          </span>
          <span className="kanso-chip">
            <Settings />
          </span>
        </div>
        <div className="kanso-tabs" aria-hidden>
          {t.mini.tabs.map((tab, i) => {
            const Icon = TAB_ICONS[i];
            return (
              <span key={tab}>
                <Icon />
                {tab}
              </span>
            );
          })}
        </div>
        <div className="kanso-body">
          <div className="kanso-side">
            <p aria-hidden>{t.mini.library}</p>
            <button type="button" data-store="" aria-pressed="true">
              <LibraryBig aria-hidden />
              {t.mini.all}
              <i>{GAMES.length}</i>
            </button>
            <p aria-hidden>{t.mini.platform}</p>
            {STORES.map((store) => (
              <button type="button" key={store} data-store={store} aria-pressed="false">
                {store}
                <i>{count(store)}</i>
              </button>
            ))}
          </div>
          <ul className="kanso-grid">
            {GAMES.map((game) => (
              <li key={game.slug} data-store={game.store}>
                <img src={`${root}covers/${game.slug}.webp`} alt={game.title} width="300" height="400" decoding="async" />
                <span className="kanso-badge">{game.store}</span>
                <span className="kanso-info" aria-hidden>
                  <b>{game.title}</b>
                  <span>
                    {t.mini.playTime} <i>{game.hours ? `${game.hours} h` : t.mini.never}</i>
                  </span>
                  <em>
                    <Play />
                    {t.mini.play}
                  </em>
                </span>
              </li>
            ))}
          </ul>
        </div>
      </div>
      <figcaption>
        {t.mini.caption} <span className="needs-js wide-only">{t.mini.captionFilter}</span>
      </figcaption>
    </figure>
  );
}
