import { defineCollection } from "astro:content";
import { glob } from "astro/loaders";
import { z } from "astro/zod";
import { areas } from "./data/areas";

const page = {
  // <title>, the sidebar and the pager.
  title: z.string(),
  // The <h1>, when it isn't the title.
  heading: z.string().optional(),
  // The meta description, and the line under the <h1>.
  description: z.string(),
  // The line under the <h1> when it isn't the description. HTML.
  sub: z.string().optional(),
  // Sort key: the sidebar and the pager follow it.
  order: z.number(),
};

const docs = defineCollection({
  loader: glob({ pattern: "*.md", base: "./src/content/docs" }),
  schema: z.object(page),
});

const features = defineCollection({
  loader: glob({ pattern: "*.md", base: "./src/content/features" }),
  schema: z.object({
    ...page,
    area: z.enum(areas.map((a) => a.id) as [string, ...string[]]),
    // Off by default, behind File > Beta Features.
    beta: z.boolean().default(false),
    // The line on the features index, when it isn't the description.
    summary: z.string().optional(),
  }),
});

export const collections = { docs, features };
