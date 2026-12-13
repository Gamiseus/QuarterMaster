import MarkdownIt from "markdown-it";

const md = new MarkdownIt({ html: false, linkify: true });

const defaultLinkOpen =
  md.renderer.rules.link_open ?? ((tokens, idx, options, _env, self) => self.renderToken(tokens, idx, options));

// Links never navigate the webview; `guardLinks` opens https ones in the browser.
md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
  tokens[idx].attrSet("rel", "noopener noreferrer");
  tokens[idx].attrSet("data-external", "");
  return defaultLinkOpen(tokens, idx, options, env, self);
};

/** True when the inline token at `idx` sits inside a link (links do not nest). */
function insideLink(tokens: { type: string }[], idx: number): boolean {
  let depth = 0;
  for (let i = 0; i < idx; i++) {
    if (tokens[i].type === "link_open") depth++;
    else if (tokens[i].type === "link_close") depth--;
  }
  return depth > 0;
}

/** A path without a scheme or a leading slash: a file beside the readme. */
const isRelative = (src: string) => src !== "" && !/^[a-z][a-z0-9+.-]*:/i.test(src) && !/^[/\\]/.test(src);

// https images are shown (badges inside their link). Others become a link to the image, or its
// alt text inside a link; a relative one is marked for `showLocalImages`.
md.renderer.rules.image = (tokens, idx, options, env, self) => {
  const token = tokens[idx];
  const src = String(token.attrGet("src") ?? "");
  const alt = self.renderInlineAsText(token.children ?? [], options, env);
  if (/^https:\/\//i.test(src)) {
    token.attrSet("alt", alt);
    token.attrSet("referrerpolicy", "no-referrer");
    return self.renderToken(tokens, idx, options);
  }
  const { escapeHtml } = md.utils;
  const local = isRelative(src) ? ` data-local-image="${escapeHtml(src)}" data-alt="${escapeHtml(alt)}"` : "";
  const text = escapeHtml(alt || src);
  if (insideLink(tokens, idx)) return local ? `<span${local}>${text}</span>` : text;
  return `<a href="${escapeHtml(src)}" rel="noopener noreferrer" data-external=""${local}>${text}</a>`;
};

/** Renders untrusted Markdown; raw HTML is escaped. */
export function renderMarkdown(source: string): string {
  return md.render(source);
}

/**
 * Shows the readme's relative images that `load` finds (as a `data:image/` URL) in place of their
 * link; the others keep it. Usable as a Svelte attachment.
 */
export function showLocalImages(load: (path: string) => Promise<string | null>): (node: HTMLElement) => void {
  return (node) => {
    for (const el of node.querySelectorAll<HTMLElement>("[data-local-image]")) {
      let path = (el.dataset.localImage ?? "").split(/[?#]/)[0];
      try {
        path = decodeURIComponent(path);
      } catch {
        // Not percent-encoded as markdown-it writes it: ask for it as written.
      }
      void load(path).then((src) => {
        if (!src?.startsWith("data:image/")) return;
        const img = document.createElement("img");
        img.src = src;
        img.alt = el.dataset.alt ?? "";
        el.replaceWith(img);
      }, () => {});
    }
  };
}
