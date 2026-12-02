import { defineConfig } from "astro/config";
import react from "@astrojs/react";
import { satteri } from "@astrojs/markdown-satteri";
import { existsSync, readdirSync } from "node:fs";
import { readdir, writeFile } from "node:fs/promises";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";

// Fenced code ends with a newline in the Markdown source; the copy buttons
// would put it on the clipboard and run a pasted install line straight away.
const trimCodeEnd = () => ({
  name: "trim-code-end",
  element: {
    filter: ["code"],
    visit(node, ctx) {
      const last = node.children.at(-1);
      if (last?.type === "text" && last.value.endsWith("\n")) {
        ctx.setField(node, "children", [...node.children.slice(0, -1), { type: "text", value: last.value.slice(0, -1) }]);
      }
    },
  },
});

// The site used to live at /changelog.html, /docs/install.html and so on, and
// those links are out there (README, DevForum, the app). GitHub Pages can't
// send real redirects, so each old path gets a page that moves on to the new
// one. A meta refresh alone would drop the #hash, the script keeps it.
const oldHtmlUrls = () => ({
  name: "old-html-urls",
  hooks: {
    "astro:build:done": async ({ dir }) => {
      const root = fileURLToPath(dir);
      const pages = (await readdir(root, { recursive: true })).filter((f) => f.endsWith(`${sep}index.html`));
      for (const page of pages) {
        // Sections (docs/, features/, theme-builder/) were index.html before too.
        const section = readdirSync(join(root, dirname(page)), { withFileTypes: true }).some((e) => e.isDirectory());
        const old = join(root, `${dirname(page)}.html`);
        if (section || existsSync(old)) continue;
        const to = `/${dirname(page).split(sep).join("/")}/`;
        await writeFile(old, `<!doctype html><meta charset="utf-8"><title>Moved</title><meta name="robots" content="noindex"><link rel="canonical" href="${to}"><script>location.replace(${JSON.stringify(to)} + location.search + location.hash)</script><meta http-equiv="refresh" content="0; url=${to}"><p>Moved to <a href="${to}">${to}</a>.</p>\n`);
      }
    },
  },
});

export default defineConfig({
  site: "https://rbxnative.chteau.bzh",
  // /docs/install/ and friends. Old .html links still land, see oldHtmlUrls.
  build: { format: "directory" },
  trailingSlash: "always",
  integrations: [react(), oldHtmlUrls()],
  markdown: {
    syntaxHighlight: false,
    processor: satteri({
      // {#id} on headings and {.class} on paragraphs.
      features: { attributes: true, smartPunctuation: false },
      hastPlugins: [trimCodeEnd],
    }),
  },
});
