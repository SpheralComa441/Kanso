import type { ReactNode } from "react";
import { ExternalLink, Info, TriangleAlert } from "lucide-react";
import { useI18n } from "../../i18n";
import { openPluginLink } from "../../lib/backend";
import type { PluginBlock, PluginSection } from "../../types/game";
import { useBigPicture } from "./bigContext";

/**
 * Some facts about one thing, on a page that scrolls. It takes the focus itself, which is how it
 * is read with a controller, unless there is something to press in it.
 */
export function BigPanel({ title, note, hasButtons, children }: {
  title: string;
  note?: string;
  hasButtons?: boolean;
  children: ReactNode;
}) {
  return (
    <section className="big-panel" aria-label={title} tabIndex={hasButtons ? undefined : 0}>
      <h3>
        {title}
        {note && <small>{note}</small>}
      </h3>
      {children}
    </section>
  );
}

/**
 * What of a plugin's sections is for the sofa: the links that are nothing but links are left to
 * the desktop view, since they all lead to the browser.
 */
export function sofaSections(sections: readonly PluginSection[]): PluginSection[] {
  return sections
    .map((section) => ({ ...section, blocks: section.blocks.filter((block) => block.type !== "links") }))
    .filter((section) => section.blocks.length > 0);
}

/** Whether there is something to press among these blocks. */
export function haveButtons(blocks: readonly PluginBlock[]): boolean {
  return blocks.some((block) => block.type === "list" && block.items.some((item) => item.url));
}

function Block({ block }: { block: PluginBlock }) {
  const { t } = useI18n();
  const { openInBrowser } = useBigPicture();
  switch (block.type) {
    case "stats":
      return (
        <dl className="big-figures">
          {block.items.map((item, index) => (
            <div key={index}>
              <dt>{item.label}</dt>
              <dd>{item.value}</dd>
              {item.hint && <dd className="big-hint">{item.hint}</dd>}
            </div>
          ))}
        </dl>
      );
    case "text":
      return <p>{block.text}</p>;
    case "meter": {
      const share = block.max > 0 ? Math.max(0, Math.min(100, (block.value / block.max) * 100)) : 0;
      return (
        <div className="big-gauge">
          <p>
            <span>{block.label}</span>
            {block.valueLabel && <strong>{block.valueLabel}</strong>}
          </p>
          <div className="big-meter">
            <div style={{ width: `${Number.isFinite(share) ? share : 0}%` }} />
          </div>
        </div>
      );
    }
    case "notice":
      return (
        <p className="big-panel-notice">
          {block.tone === "warning" ? <TriangleAlert aria-hidden="true" /> : <Info aria-hidden="true" />}
          <span>{block.text}</span>
        </p>
      );
    case "list":
      return (
        <ul className="big-panel-list">
          {block.items.map((item, index) => {
            const { url } = item;
            const text = (
              <span>
                {item.title}
                {item.subtitle && <small>{item.subtitle}</small>}
              </span>
            );
            return (
              <li key={index}>
                {url ? (
                  <button
                    type="button"
                    onClick={() =>
                      openInBrowser({
                        title: item.title,
                        text: item.subtitle,
                        open: () => openPluginLink(url),
                        failure: t("news.openError"),
                      })
                    }
                  >
                    {text}
                    <ExternalLink aria-hidden="true" />
                  </button>
                ) : (
                  text
                )}
              </li>
            );
          })}
        </ul>
      );
    default:
      return null;
  }
}

/** What a plugin says, drawn to be read from the sofa. */
export function BigBlocks({ blocks }: { blocks: readonly PluginBlock[] }) {
  return (
    <>
      {blocks.map((block, index) => (
        <Block key={index} block={block} />
      ))}
    </>
  );
}
