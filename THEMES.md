# Themes

A theme is a folder that restyles the whole editor: its palette, its size and
type scale, the toolkit's own widgets, the class icons, and a few effects,
a transparent or blurred window, a glow on hover, a background image. The
editor's own look is itself a theme, **Default** (by @chteau), built in and
impossible to uninstall. Every other theme is layered over it, so a theme
only has to name what it changes, the other built-in themes, **Light**,
**High contrast**, **Roblox Studio Dark** and **Roblox Studio Light**
([`assets/themes/`](assets/themes)), are written that way too.

## Installing one

Themes live in the config directory, one folder each:

```text
<config>/themes/<id>/            ~/.config/rbx-native on Linux and macOS, %APPDATA%\rbx-native on Windows
<config>/appearance.json         {"theme": "<id>"}
```

Put a theme's folder in `themes/` and name it in `appearance.json` (`"default"`
goes back to Default). The editor picks the change up within a second, no
restart, and re-applies the active theme whenever one of its files is
saved, which is also how to preview a theme while writing it. A theme that
fails to load is named in the Output dock with what is wrong, and the
current one stays on screen.

Settings › Appearance › Theme does all of this from inside the editor. Its
cards list every theme, the built-in ones drawn in their own palette and
each installed one showing its `preview` image (or, without one, a small
window drawn in its own colours), and a click switches to
it; the dropdown below picks the same way, and the bin beside it
uninstalls the one in use (the editor goes back to Default). **Install
from GitHub** takes a repository link (`github.com/owner/repo`,
optionally `/tree/<branch or tag>`), downloads it, checks it loads, and
switches to it, with the download's progress on the button (a percentage,
or the megabytes so far when GitHub doesn't say how big the archive is).
Installing the same repository again updates it.

## Writing one

```text
manifest.json    required
preview.png      optional (PNG, JPEG or WebP; any name, see "preview")
theme.json       optional: colours, sizes, fonts, effects
fonts/           optional: font files theme.json names (any folder name)
widgets.json     optional: the toolkit's widgets (a GPUI Kit ThemeSet)
icons/           optional: an icon pack, one SVG per class
```

Anything optional that is left out comes from Default: no `icons/` draws the
built-in icons, no `widgets.json` keeps Default's widgets.

### `manifest.json`

```json
{
  "name": "Neon Dusk",
  "author": "@you",
  "description": "Translucent chrome over a gradient, with a pink accent.",
  "version": "1.0.0",
  "preview": "preview.png"
}
```

Every field but `preview` is required and non-empty. `preview` is a path
inside the theme folder to a PNG, JPEG or WebP image under 16 MiB. Leave it
out and the theme's card is drawn from its colours instead. If it names a
file that isn't there (or isn't an image, or sits outside the folder), the
theme still loads, its card is drawn the same way, and Settings and the
Output dock say what is wrong with the preview. A theme folder whose
`manifest.json` is missing or broken is named under the theme cards with
the reason, instead of just not showing up.

### `theme.json`

[`assets/themes/default/theme.json`](assets/themes/default/theme.json) is the
complete list of tokens with Default's values, copy it as a starting point,
then delete what you don't change.

```json
{
  "colors": {
    "dock": "#141024C8",
    "check_on": "#FF5FA2",
    "selection": "@check_on/0.45"
  },
  "sizes": { "radius": 8, "text_md": 13 },
  "mode": "dark",
  "icons": "colour",
  "window": "transparent",
  "background": { "image": "bg.png", "opacity": 0.8, "fit": "cover", "layer": "behind", "blur": 0 },
  "hover": { "glow": "@check_on/0.7", "glow_radius": 10 }
}
```

- **Colours** are `#RRGGBB`, `#RRGGBBAA`, or a reference to another colour
  token: `@dock`, or `@check_on/0.12` for the same colour at another alpha.
  References resolve after your theme is layered over Default, so changing
  `dock` also changes `tile` and `chrome`, which Default defines as `@dock`.
- **Sizes** are pixels before the UI scale (Ctrl+= / Ctrl+-), between 0 and
  2000. Minimum click-target sizes are an accessibility floor and are not
  themeable.
- **`mode`**: `dark` (default) or `light`. It picks the toolkit's widgets
  and syntax colours for that ground, and switching to a light theme
  switches the Explorer to the class icons' light variant.
- **`icons`**: `outline` (default) or `colour`. `colour` draws the ribbon
  and toolbars with the full-colour icon set in
  [`assets/icons/ribbon`](assets/icons/ribbon), as the Roblox Studio themes
  do. Settings › Appearance › Icon style can override it either way.
- **`window`**: `opaque` (default), `transparent` or `blurred`. The desktop
  only shows through surfaces you also gave some transparency (`black` is
  the ground behind everything, `dock` the panels). Blur is native on
  Windows, macOS, KDE (X11 and Wayland) and picom; on GNOME with X11
  RbxNative draws it itself. Anywhere else it shows see-through.
- **`background`**: an image (PNG, JPEG, WebP or GIF, under 16 MiB) inside
  the theme. `opacity` 0–1, `fit` is `cover`, `contain` or `fill`, and
  `layer` is `behind` (shows through translucent surfaces) or `over` (on top
  of everything, never taking a click). `blur` (0–64, default 0) blurs the
  image by that radius in its own pixels, for a frosted look behind
  translucent panels; a blurred GIF keeps only its first frame. The
  blurred copy is made once and kept in `<cache>/theme-backgrounds/`
  (`~/.cache/rbx-native` on Linux and macOS, `%LOCALAPPDATA%\rbx-native` on
  Windows), which is safe to delete. A file that isn't a readable image
  is refused like a missing one: the theme isn't applied and Output says why.
- **`hover`**: a `glow` colour and `glow_radius` (0–64) added to every hover
  state the editor draws.
- **`fonts`**: `{"ui": "Inter", "mono": "Fira Code", "files":
  ["fonts/Inter-Regular.ttf", "fonts/Inter-SemiBold.ttf"]}`, every key
  optional. `ui` is the interface's family and `mono` the Script Editor's
  and every code-like field's; `files` are TTF, OTF or TTC files inside the
  theme (at most 16, each under 8 MiB) registered before the families are
  named, so a theme can ship a font the machine doesn't have. A family
  that still isn't found falls back to Default's Manrope and JetBrains
  Mono. Ship each weight you want: the editor uses regular, medium,
  semibold and bold.
- **The 3D view's overlays** are colour tokens too, all named
  `viewport_*`: the selection and hover boxes, Align's ghost preview,
  joint and attachment markers, the dragger's guides, the terrain brush,
  the Animation Editor's floor grid and skeleton, the orientation sphere,
  the camera-speed badge and the distance readouts. They sit on the scene
  rather than on the chrome, so Light and High contrast leave them alone,
  but a theme can change any of them.

A token name the editor doesn't know is skipped with a warning, so a theme
written for a newer version still loads; a value that doesn't parse stops
the theme loading, with the token named.

### `icons/`

One SVG per class, named after the class (`Part.svg`) or after the built-in
kit's tile it replaces (`humanoid-description.svg`, which reaches every class
sharing that tile). Classes the theme leaves out keep the built-in icon. An
icon pack chosen in the Explorer's menu is drawn over the theme's icons.

### `widgets.json`

Inputs, popovers, scrollbars and the focus ring are GPUI Kit's own widgets
and read a GPUI Kit `ThemeSet`; the first theme in the file of the
`theme.json`'s `mode` is used. Without one, a light theme gets Light's.
[`assets/themes/default/widgets.json`](assets/themes/default/widgets.json)
is Default's.

The Script Editor's code area and syntax colours come from that theme's
`highlight` block; without one, the toolkit's own dark or light palette is
used. The code area's colour is `highlight.editor_background`: spelled with
an underscore, not Zed's `editor.background`, which this build of the
toolkit ignores, and the gutter follows it.
[`assets/themes/high-contrast/widgets.json`](assets/themes/high-contrast/widgets.json)
has a complete example.
