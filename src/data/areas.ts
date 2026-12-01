// The feature areas, in the order the features index and the pager walk them.
// A feature names its area in its frontmatter.
export const areas = [
  { id: "editing", name: "Editing and building" },
  { id: "scripting", name: "Scripting" },
  { id: "ui", name: "UI" },
  { id: "animation", name: "Animation and avatars" },
  { id: "terrain", name: "Terrain" },
  { id: "renderer", name: "Renderer" },
  { id: "play", name: "Play and testing" },
  { id: "collab", name: "Collaboration" },
  { id: "cloud", name: "Cloud and publishing" },
  { id: "ai", name: "AI and MCP" },
  { id: "plugins", name: "Plugins" },
  { id: "themes", name: "Themes and accessibility" },
  { id: "platform", name: "Platform" },
] as const;
