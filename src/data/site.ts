export const GITHUB = "https://github.com/chteau/rbx-native";
export const DISCORD = "https://discord.gg/5KSmhcqHt5";
export const SUPPORT = "https://www.roblox.com/games/80837532461766";

export type Section = "features" | "docs" | "install" | "changelog" | "theme-builder";

// The top bar. On the home page the first and last in-page links stay anchors.
export const navLinks: { label: string; href: string; home?: string; section?: Section; class?: string }[] = [
  { label: "Features", href: "/features/index.html", home: "#features", section: "features", class: "nav-wide" },
  { label: "Docs", href: "/docs/index.html", section: "docs" },
  { label: "Install", href: "/docs/install.html", section: "install", class: "nav-mid" },
  { label: "Changelog", href: "/changelog.html", section: "changelog", class: "nav-wide" },
  { label: "Theme builder", href: "/theme-builder/", section: "theme-builder", class: "nav-wide" },
  { label: "Studio plugin", href: "/index.html#team-create", home: "#team-create", class: "nav-wide" },
];

// The footer. The home page's is the long one.
export const footLinks: { label: string; href: string; homeOnly?: boolean }[] = [
  { label: "Source", href: GITHUB },
  { label: "Features", href: "/features/index.html", homeOnly: true },
  { label: "Roadmap", href: `${GITHUB}/blob/dev/ROADMAP.md` },
  { label: "Changelog", href: "/changelog.html" },
  { label: "Contributors", href: "/contributors.html", homeOnly: true },
  { label: "Credits", href: `${GITHUB}/blob/dev/CREDITS.md` },
  { label: "Report a bug", href: `${GITHUB}/issues` },
  { label: "Discord", href: DISCORD },
  { label: "Support", href: SUPPORT, homeOnly: true },
];

// The "Project" group under the docs sidebar.
export const projectLinks = [
  { label: "Discord", href: DISCORD },
  { label: "Roadmap", href: `${GITHUB}/blob/dev/ROADMAP.md` },
  { label: "Changelog", href: "/changelog.html" },
  { label: "Contributing", href: `${GITHUB}/blob/dev/CONTRIBUTING.md` },
  { label: "Contributors", href: "/contributors.html" },
  { label: "Credits", href: `${GITHUB}/blob/dev/CREDITS.md` },
];
