import { defineConfig } from "astro/config";
import react from "@astrojs/react";
import { satteri } from "@astrojs/markdown-satteri";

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

export default defineConfig({
  site: "https://rbxnative.chteau.bzh",
  // docs/install.astro builds docs/install.html and theme-builder/index.astro
  // builds theme-builder/index.html: the URLs the hand-written site had.
  build: { format: "preserve" },
  integrations: [react()],
  markdown: {
    syntaxHighlight: false,
    processor: satteri({
      // {#id} on headings and {.class} on paragraphs.
      features: { attributes: true, smartPunctuation: false },
      hastPlugins: [trimCodeEnd],
    }),
  },
});
