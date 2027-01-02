# rbx-native: Roadmap

rbx-native is a from-scratch, native Linux, Windows and macOS replacement
for Roblox Studio. This document tracks what's implemented, what's planned,
and, since Roblox's actual game engine is closed-source, what's outright
impossible to match versus what can be approximated with a deliberate
workaround. It's the single source of truth for project direction; if
something here looks stale, [CHANGELOG.md](CHANGELOG.md) has the
day-by-day record of what actually landed and why.

Feasibility legend: ✅ done · 📋 planned, not
started · ⚠️ possible only via a workaround · ❌ not possible without
Roblox's own engine · 🤔 maybe, an idea kept for later and not committed to.

## What's been implemented

### Format & parsing (`rbx_dom`, `rbx_binary`, `rbx_xml`, `rbx_reflection`, `rbx_mesh`)
- [x] Binary `.rbxm`/`.rbxl`: read **and** write, exact round-trip verified
  against real files (16k+ instance places), including the shared-string
  (`SSTR`) table.
- [x] XML `.rbxlx`/`.rbxmx`: read **and** write, exact round-trip.
- [x] Roblox Archives (`.rbx`, `rbx_archive`): the place or model file
  inside one, for downloads and for File > Open, from
  [Roblox's description](https://create.roblox.com/docs/format/rbx) and
  files saved by Studio 0.751, which keeps script sources apart.
  📋 Still open: writing one, and `.rbx` in the installers' file types.
- [x] Reflection database (938 classes, `Service`/`NotCreatable`/
  `NotBrowsable`/property-category tags) parsed straight from Roblox's own
  public API dump, kept current by a daily CI sync.
- [x] Newer Roblox API at runtime: the current Studio release's full API
  dump is cached and merged over the bundled one, new properties taking the
  full dump's defaults; round-tripped with real Studio 0.749 in `.rbxl` and
  `.rbxlx`, both directions.
- [x] Mesh format `.mesh` v1.00–v7.00 (v6 and v7 are the chunked layout).
- [x] Mutable in-memory DOM (`set_property`/`remove`/`new_instance`/
  `take_changes`), what live editing is built on.
- [x] `rbxdump --roundtrip`: a continuous-verification tool that found and
  got two real serialization bugs fixed.
- [x] Per-class property defaults (`assets/reflection-defaults.json`, taken
  from rbx-dom's MIT-licensed database, since Roblox's own dump carries
  none for inherited properties). A binary save fills a property one
  instance of a class stored and another left unset with that class's
  default, infinite ones included, rather than the type's zero, which
  used to save an Explorer-inserted `Part` with `CanCollide` off and no
  size. A load normalises the several names a property can be saved
  under to one, never to a spelling Studio cannot read back (a package
  link keeps `PackageIdSerialize`).
- [x] **Voxel terrain storage** (`rbx_terrain`): `Terrain.SmoothGrid`
  read and written, version 1, 32-voxel chunks in X/Y/Z order, each
  named by its offset from the last as three big-endian integers with
  their bytes interleaved, then run records (material in six bits, an
  optional occupancy byte, an optional count, and a count of zero carrying
  one more byte, the voxel's share of water). Worked out from a real
  place's 66 KB blob, which decodes cleanly and re-encodes to its original
  bytes, and checked against zeux's 2017 storage post and two independent
  readers. `PhysicsGrid` is rebuilt from the voxels whenever they change,
  every 8³-voxel region a voxel touches grown by one, which reproduces the
  same place's stored regions exactly, and `MaterialColors`' 69 bytes are
  read and written. A version other than 1, or bytes that do not parse,
  are refused and left untouched rather than guessed at.

### Scripting (`rbx_lua`)
- [x] Sandboxed Luau VM (`mlua`) with a from-scratch DataModel
  (`Instance`/`game`/`workspace`, `Vector3`/`CFrame`/`Color3`/`UDim2`/
  `NumberSequence`/`ColorSequence`/`Rect`/`PhysicalProperties`/`Font`/
  `Content`). A property the file never stored reads as Roblox's own
  default for that class rather than `nil`, and `BrickColor` carries the
  full 208-colour table the Properties panel uses.
- [x] CLI runner (`rbxlua place.rbxl script.luau [--out] [--print-changes]`)
  and an in-editor Command Bar.
- [x] **New-script templates**: the Model menu now has real
  `Insert Script`/`Insert LocalScript`/`Insert ModuleScript`/
  `Insert ModuleScript (Class)` entries (there was previously no menu item
  or shortcut to insert a script at all), each seeding the new instance's
  `Source` with a starter template instead of leaving it empty: a plain
  `print("Hello, world!")` for `Script`/`LocalScript`, a `ModuleScript`
  returning a table, and a `ModuleScript (Class)` with a `.new()`
  constructor over a metatable. The set is user-extensible now: a
  `script_templates` folder in the config directory holds one `.luau` file
  per template under `Script/`, `LocalScript/` or `ModuleScript/`
  (`script_templates.rs`), each listed by its file name in the ribbon's
  Script menu and at the end of the menu bar's Model menu. A `Default.luau`
  in a class's folder replaces the built-in starter every new script of
  that class gets. The Script Templates window (File › Script Templates…,
  or the ribbon's Script menu › Manage templates…) manages that folder
  without a file manager: it creates, renames, duplicates, moves between
  classes, imports and deletes templates, edits each one in the Script
  Editor's own editor with autosave (atomic writes, nothing over 256 KiB),
  customises or resets each class's starter, and lists the files the
  loader refused with the reason. The Model and Script menus follow the
  folder live, whether a template changed in the window or by hand.
- [x] **Script debugging inside a Play session** (`rbx_play::instrument`,
  the probe's `debug` module, `shell/play/debug.rs`): breakpoints stop
  server and client scripts of a running test, with the Watch and Call
  Stack docks, Continue / Step Into / Over / Out and watch expressions
  evaluated in the game. Scripts with breakpoints are published with
  same-line hooks that hand the probe their locals (game scripts have no
  `debug.getlocal`); toggling breakpoints reaches the game at once, and
  each breakpoint has Studio's Trigger At contexts (Client / Server /
  Edit). Only the stopped thread waits, not the whole session; conditions
  and log messages, and breakpoints in scripts that had none, apply from
  the next Play. `docs/research/play-sandbox/debugging.md`.

### Plugins (`rbx_lua::plugin`, `rbx_wasm`, `shell::plugins`)
- [x] rbx-native's own plugin API: a folder with a `plugin.toml` (name,
  entry, permissions `dom.read`/`dom.write`/`selection`/`debugger`/
  `http:<host>`) whose entry is either Luau, run in the same sandboxed
  `mlua` host as Roblox plugins, plus an `rbxnative` global (`command`,
  `notify`, `hasPermission`), or a WebAssembly module run under
  `wasmtime` with a fuel budget per call, a 64 MiB memory cap and one JSON
  host call whose methods are gated by the manifest (`docs/plugins.md`
  has the ABI). Distinct from Roblox plugin compatibility, below.
- [x] An allow-listed subset of real Roblox plugin APIs, for the plugins
  in Studio's own Plugins folder (found in the Vinegar prefix on Linux)
  and rbx-native's: `Plugin` (`CreateToolbar`/`CreateButton` on the
  Plugins tab, `CreatePluginAction`, `CreatePluginMenu`,
  `CreateDockWidgetPluginGui`, `GetSetting`/`SetSetting`, `OpenScript`,
  `Unloading`), `Selection`, `ChangeHistoryService`,
  `HttpService:RequestAsync`/`GetAsync`/`PostAsync` (each new host asks
  the user first), `RunService`, `CollectionService`, signals,
  `task`/`wait`, instance events and attributes, `require` inside a
  `.rbxm`. Each plugin runs in its own Luau VM that persists between
  inputs; the place's DOM is lent to it per input, and its own instances
  (script tree, widgets, `CoreGui` adornments) are parked outside the
  place so they never reach the Explorer, the file or the undo history.
  Widgets are drawn by the editor's own GUI renderer, each in a dock of
  its own placed by its `DockWidgetPluginGuiInfo` and remembered per
  plugin and widget, with each toolbar's buttons in the Plugins menu as
  Studio lists them; not pixel-faithful Studio chrome (see Explicitly impossible),
  with clicks, hover, wheel and `TextBox` input sent back. A Manage
  Plugins dialog switches each plugin on or off.
- [x] **Making those handles interactive.** A plugin's `Handles`,
  `ArcHandles` and `*HandleAdornment`s are drawn in the 3D view through
  the render thread's mirror, picked under the cursor before the editor's
  own draggers, and fire `MouseButton1Down`/`MouseDrag(face, distance)`/
  `MouseButton1Up` (`MouseDrag(axis, relativeAngle, deltaRadius)` for arcs)
  at the plugin. A new `Handles` shows all six faces, as Roblox's does.
- [x] **A floating, non-dockable plugin widget surface**:
  `plugin:CreateFloatingWidget(id, {Size, Position?, LightDismiss?})`, an
  rbx-native extension rather than Studio parity (from the devforum's
  [`allow-floating-non-resizeable-widgets`](https://devforum.roblox.com/t/allow-floating-non-resizeable-widgets/4193893)):
  its GUI is drawn above the editor at the cursor or a given point and
  dismissed by a click outside it when `LightDismiss` is set.
- [x] **The built-in colour pickers on the plugin API**,
  `plugin:PromptColor3(initial?)` and `plugin:PromptBrickColor(initial?)`
  open the Properties panel's own Color3 picker and BrickColor palette
  and return the choice (or `nil`), from the devforum's
  [`allow-plugins-to-use-color-picker`](https://devforum.roblox.com/t/allow-plugins-to-use-color-picker/63257);
  an rbx-native addition, not Studio parity.
- [x] **Popular plugins catalog**: a Popular plugins tab in Manage
  Plugins listing the free Creator Store plugins verified to run in the
  host (`shell::plugins::catalog`), with one-click Install, Update and
  Uninstall that fetch the plugin from Roblox at install time (no plugin
  code ships), plus live search of the store for the rest.
- [x] **Debugger control on the plugin API**: `plugin:GetDebuggerManager()`
  (and a `DebuggerManager()` global), shaped after Roblox's
  `DebuggerManager`/`ScriptDebugger`: breakpoints with conditions,
  watches, `Run`/`Resume`/`StepIn`/`StepOver`/`StepOut`/`Stop`, the call
  stack, and `EncounteredBreak`/`Resuming`/`BreakpointAdded`… signals,
  driving the Edit-context script debugger (from the devforum's
  [`let-plugins-access-debuggermanager`](https://devforum.roblox.com/t/let-plugins-access-debuggermanager/193584)).
  Breakpoints and watches stay in the editor session, never the file.

### Renderer (`rbx_viewer`)
- [x] Lighting model reverse-engineered from Roblox's own decompiled
  shaders and calibrated pixel-by-pixel against real Studio captures: two
  lamps + sky ambient, Blinn-Phong specular, sky cubemap reflection,
  fog/`Atmosphere`, sun/moon, shadow maps for every local light,
  `SpotLight`/`SurfaceLight` from one perspective down their own cone, a
  `PointLight` from six faces into a depth array of its own
  (`renderer::shadow::point`), the shader picking the face from the major
  axis of the light-to-fragment direction, bloom/stars/
  `ColorCorrectionEffect`/`ColorGradingEffect`/`BlurEffect`/
  `SunRaysEffect`/`DepthOfFieldEffect`.
- [x] 45 Roblox materials (`rbx_materials`, every `Enum.Material` value, `Air` and `Water` drawn as plain plastic) with real texture
  packs, `MaterialVariant`, `SurfaceAppearance` (with its emissive mask,
  `EmissiveStrength` and `EmissiveTint`: the mask's grey level times the
  tinted strength is added to the lighting before the albedo multiplies it,
  as the docs describe; no mask, no glow). `Glass` refracts what is
  behind it, the scene is copied when the opaque pass ends and a pane
  reads it back displaced along its own mapped normal, which is the
  surface detail that gives real glass its wobble (Roblox documents the
  refraction itself, and that it is dropped on mobile "due to
  computational limitations", but publishes no index or displacement, so
  the figure is this renderer's). Its tint, how its lit face comes in below
  Transparency 0.5 and the sky it reflects at a slant are the real client's,
  filmed at seven transparencies. A `ForceField` follows Roblox's own
  description of the material (its 2019 DevForum announcement): a shell whose
  Fresnel-driven transparency makes it faint face-on and solid at its edges,
  in the part's colour and still on a plain part. On a `MeshPart` or file
  `SpecialMesh` with its own `TextureID`, the image's red channel is
  compared against a window of "visible" values that wanders up and down
  over a long cycle, and its alpha sets how strongly the texels in the window
  show. The clock is the host's; a `--screenshot` holds it at 0, or at
  `--elapsed`'s value, so a capture stays repeatable. A shell is drawn from
  both sides, a textured one glows where it cuts through other geometry
  (read from the opaque scene's depth, and only above quality level 15,
  where Roblox draws it; a plain one doesn't on the client), and is forced
  solid wherever a mesh's own vertex alpha drops below 1.
  The shell's opacities are filmed on the real client. The window's width
  and path, the period and the glow's width are this renderer's own, since
  Roblox publishes none of them. Every see-through surface is mixed on a
  frame that holds colours as written, like the client's (`frame.wgsl`).
- [x] Decals/textures projected on real geometry (not just boxes), and
  patched in place, not just redrawn on a full reload, when the
  `CFrame`, size or shape of the part they're pinned to is edited live.
- [x] Sky: 6-face skybox, environment cubemap, stars, night sky, Roblox's
  own default sky (DDS BC1/2/3 decoder), procedural `Clouds`.
- [x] Shapes: `Part`/`MeshPart`, Ball/Cylinder/Wedge/CornerWedge,
  `TrussPart` (real lattice geometry), `SpecialMesh`.
- [x] Legacy `UnionOperation`/`NegateOperation`: a real, from-scratch CSG
  boolean (BSP tree, dependency-free) over the operation's original
  constituent parts, not just a bounding-box fallback.
- [x] Effects: `ParticleEmitter` (CPU simulation + billboards), `Beam`,
  `Trail`, and the three preconfigured particle classes, `Fire`
  (the two emitters its docs describe, the inner one longer-lived,
  faster-rising and at `LightEmission` 1), `Smoke` and `Sparkles`: each
  read into the same emitter definition a `ParticleEmitter` produces, so
  the budget, the simulation and a Properties-panel edit all treat them
  identically. Every emitter reads `TimeScale`, and can hang off an
  `Attachment` as well as a `BasePart`; each effect draws through
  Roblox's own image for it out of the Studio content package. What the
  docs state is followed as stated, and every figure they do not publish
  is marked in the code as this renderer's own. An `Explosion` is not
  among them: it is a one-shot that plays when it is parented into the
  world, so one sitting in a place file has nothing to draw.
- [x] The 3D adornment family, from a place file: `SelectionBox` (its
  bars and, where it is not transparent, its surfaces), `SelectionSphere`
  (the documented "ring/outline in addition to a surface", the ring being
  the sphere's own silhouette faced at the camera), `SurfaceSelection`,
  `Handles` (arrows or spheres, per face) and `ArcHandles` (a ring per
  axis), and the `*HandleAdornment` shapes, box, sphere, cylinder
  (`InnerRadius` and `Angle` included), cone, line (its `Thickness` in
  pixels, as documented, where `SelectionBox.LineThickness` is in studs)
  and image. Depth-tested by default and over everything while
  `AlwaysOnTop`, with `ZIndex` ordering those among themselves, exactly as
  the docs describe. `WireframeHandleAdornment`, `ParabolaAdornment` and
  `SelectionLasso` serialize no geometry to draw from and are recognized
  as drawing nothing rather than guessed at.
  `DoubleSided` (2026-11-20) works like Studio's: off by default on the
  box, sphere, cylinder, cone and image shapes, which drops the faces
  turned away from the eye, so a transparent box loses its far side and
  the camera standing inside one sees nothing of it. A single-sided image
  shows only to an eye its `LookVector` points at. Checked side by side
  with Studio 0.748.
- [x] `AdGui`: the ad surfaces a place holds show their own
  `FallbackImage` on the face they adorn, which is what Roblox documents
  one as showing whenever no ad is available, and no ad ever is here.
- [x] **`Highlight`**: the real class (checked against
  `reference/engine/classes/Highlight` rather than assumed), drawn the way
  the docs describe it: a **silhouette** outline around the adornee and a
  solid interior over it, each with its own `Color3` and transparency.
  `Adornee` (falling back to the parent), `Enabled`, `FillColor`,
  `FillTransparency`, `OutlineColor`, `OutlineTransparency` and both
  `DepthMode`s, `AlwaysOnTop` shows through whatever stands in front,
  `Occluded` stops where the nearest surface is not the adornee, plus
  Roblox's own documented ceiling of 255 at once. Not the box outline the
  Explorer's selection cue draws (`rbx_viewer::renderer::outline`): a
  position-only mask pass re-draws the covered geometry, unit shapes and
  downloaded `MeshPart`/`SpecialMesh` geometry alike, through the same
  buffers `renderer::shadow` instances, and a composite pass reads the
  silhouette back out of it, so a ball outlines as a circle and a mesh as
  its own polygon. Two undocumented corners are named in the code rather
  than guessed at: `LineThickness` is tagged `Hidden` in the API dump and
  has no published behaviour, so the outline is a constant width chosen to
  sit beside this renderer's existing cues; and where the scene is
  multisampled the composite reads one sample, so the highlight's own edge
  is aliased against the geometry it traces.
- [x] GUI containers: `ScreenGui`/`Frame`/`ImageLabel`, `BillboardGui`,
  `SurfaceGui`.
- [x] GUI: full `GuiObject` compatibility (every class below checked
  against `Roblox/creator-docs`; where the docs are silent the code says so
  in a comment rather than presenting a guess as verified):
  - **Text**: `TextLabel`/`TextButton`/`TextBox` draw their glyphs, shaped
    with `cosmic-text` (already in the tree under GPUI). Roblox's own font
    families are fetched at runtime from the Studio content package the way
    textures already are, the family JSON, then the closest face by
    weight/style, never shipped; a system font stands in until they land
    or where a face needs an API key. `FontFace` and the legacy `Font` enum,
    `TextSize`/`TextScaled`/`TextWrapped`, both alignments, `LineHeight`,
    `TextStrokeColor3`/`Transparency`, `RichText` (`<b>`, `<i>`, `<u>`,
    `<s>`, `<br/>`, `<font>`; other tags stripped), `TextTruncate`,
    `MaxVisibleGraphemes`, a `TextBox`'s placeholder, and `AutomaticSize`
    on a text object. Approximations, each commented: a text stroke is the
    glyphs drawn again in the eight neighbouring pixel offsets (Roblox
    publishes no algorithm), `TextTruncate.SplitWord` truncates like
    `AtEnd`, and `MaxVisibleGraphemes` counts `char`s rather than grapheme
    clusters.
  - `ImageButton`, plus every `ScaleType` (`Slice` with `SliceCenter`/
    `SliceScale`, `Fit`, `Crop`, `Tile`), `ImageRectOffset`/`ImageRectSize`
    and `ResampleMode.Pixelated`. `Tile` combined with an image sub-rect
    tiles the whole image (a wrapping sampler cannot repeat a window into
    it), the docs describe no such combination.
  - `GuiObject.Rotation` composed the way `GuiBase2d.AbsoluteRotation`
    implies: a rotated element carries its children around its own centre,
    then each turns about its own. `ClipsDescendants` is still a no-op
    under any rotation, per the docs' default
    `ClipsDescendantsSupportsRotation` mode.
  - `UIGradient`: `Color`/`Transparency` sequences, `Rotation`, `Offset`,
    `Scale`, `Type` (`Linear`/`Radial`/`Elliptical`/`Conical`) and
    `TileMode`, applied
    to the background, the image and the text alike through a gradient
    ramp texture the GUI shader samples.
  - `UICorner` (per-corner radii, an anti-aliased rounded-box SDF in the
    shader that clips the background, image and text), `UIStroke` (`Border`
    and `Contextual`: a text object's contextual stroke outlines its
    glyphs, with `Thickness`, `Transparency`, `LineJoinMode`,
    `BorderStrokePosition`/`BorderOffset`, `StrokeSizingMode`; one stroke
    per element, a gradient inside a stroke not read), `UIPadding`.
  - Layout: `UIListLayout` with `HorizontalFlex`/`VerticalFlex`, `Wraps`
    and `ItemLineAlignment`, `UIFlexItem`, `UIGridLayout`, `UITableLayout`.
    `UIPageLayout` lays out the current page (no transition).
  - Sizing: `UIScale`, `UIAspectRatioConstraint` (both `AspectType`s, both
    `DominantAxis`), `UISizeConstraint`, `UITextSizeConstraint`,
    `AutomaticSize` (children extent, a layout's `AbsoluteContentSize`,
    a text object's own bounds), `SizeConstraint`, `BorderMode`
    (`Middle`/`Inset`), `ScreenGui.ScreenInsets`/`IgnoreGuiInset` (the
    device's cutouts only: Studio's edit view keeps no top bar clear,
    `GetGuiInset()` reads 0 there, so neither does ours) and
    `ZIndexBehavior.Global`.
  - A property a file leaves out reads as its class default, what Studio
    loads it as (grey `BackgroundColor3`, `Legacy` font at `TextSize` 8,
    `ZIndexBehavior.Global`, a white scroll bar, a `FixedSize` 800x600
    `SurfaceGui`), not what Studio's Insert gives a new one. Checked by
    saving a place of bare `GuiObject`s back out of Studio.
  - `StyleSheet`/`StyleRule`/`StyleLink`/`StyleDerive`: the selector
    engine (class, `.Tag`, `#Name`, `>` and `>>` combinators, `,` lists,
    nested rules merged into their parent's selector), `Priority` then
    document order, derives flattened in priority order, `$Token`s
    resolved along the derive chain, and `StyleRule.Properties` decoded
    from (and written back to) the `PropertiesSerialize` attribute blob,
    verified byte-for-byte against a Studio-written file. State selectors
    (`:Hover`…), `@Query`, `::UIComponent` phantom instances and property
    transitions parse but never apply: a still frame has no input. A matching
    rule always wins over the instance's own value, since a saved place
    cannot tell an explicit override from a default. Real Studio's **Style
    Editor** panel has its equivalent in `rbxstudio` (View ⟩ Style Editor):
    every sheet, its derives and rules, the selector/priority/properties
    editable in place through the undo history, with the viewport
    re-rendering on every edit; sheet tokens and `StyleQuery` are not
    editable there yet.
  - Text metrics match Studio: `TextSize` is the *line box* height (the
    docs: "line height equal to the `TextSize`"), and the line box is the
    face's own hhea ascent plus descent, measured with `GetTextSize`
    against eight families' advances (within 1%, the rest is Roblox
    rounding each advance to a pixel). `Legacy` draws as Arimo at 1.5
    times its `TextSize`. A family that lacks the requested
    weight shapes in its closest face rather than falling back to a
    system font (cosmic-text only matches an exact weight). Studio's
    synthetic bold for a weight the family lacks is not reproduced.
  - The overlay composites in encoded (sRGB) space, as Roblox does, through
    a non-sRGB view of the target: a `BackgroundTransparency` 0.5 frame
    over the scene halves the encoded pixel like Studio's, not the linear
    one.
  - A `Folder` (or any non-`GuiObject` instance) inside a GUI tree is the
    layout scope the `Folder` docs describe: its contents render against
    the nearest `GuiBase2d`, arranged by the folder's own `UILayout` if it
    has one and exempt from its siblings' layout.
  - `ScrollingFrame` (canvas, `CanvasPosition`, `AutomaticCanvasSize`, the
    scroll bars from their three images with every inset/position/
    direction property, and the border line Studio draws between the
    window and the bar), `CanvasGroup` (`GroupTransparency`/`GroupColor3`
    over the subtree flattened to a texture, one blend for overlapping
    children), `ViewportFrame` (its parts under `CurrentCamera`: or the
    saved camera pose, with `Ambient`/`LightColor`/`LightDirection`, a
    single-light opaque+blended pass with no shadows or post, `ImageColor3`
    /`ImageTransparency`; meshes, unions and decals inside a frame draw as
    their fallback boxes), `UIPageLayout` (the current page laid out, no
    transition), `BillboardGui`/`SurfaceGui` `Brightness`/`LightInfluence`/
    `MaxDistance`/`SizeOffset`, `ScreenGui.ClipToDeviceSafeArea`,
    `ImageContent`.
  - Every property of `StarterGui` and of the 45 classes a place's GUI
    tree can hold was audited against the API dump and the docs (384
    properties): each is implemented, or documented as having no
    still-frame effect (`Active`, `Selectable`, `AutoButtonColor`, the
    selection/navigation family, `VideoFrame` playback…).
    `StarterGui.ShowDevelopmentGui` is honoured as the Studio view toggle
    the docs describe: `false` hides every screen and canvas under the
    service (a `ScreenGui` elsewhere, a copy under `Workspace`, say, is
    unaffected), toggling it in the editor re-plans live, and
    `rbxview --show-development-gui` overrides it for a player's-eye
    screenshot. The mouse wheel over a `ScrollingFrame` in the editor's
    viewport scrolls its canvas rather than the camera (viewing, not
    editing, so it never enters the undo stack). Known gaps:
    the deprecated `FrameStyle`/`ButtonStyle` skins (client assets),
    `TextDirection`/`OpenTypeFeatures`, `BillboardGui.ExtentsOffset*`.
    Several `UIStroke`s on one object draw in `ZIndex` order.
- [x] Free-flight camera (WASD + mouse look + wheel), exponentially-eased
  movement (mouse look itself stays unfiltered).
- [x] Orthographic camera mode, toggled from the Viewport dock
  (`rbxstudio`) or `rbxview --orthographic`. Flies with the same
  WASD/mouse-look controller; the mouse wheel without the look button held
  zooms the view volume directly (`Pose::ortho_scale`) instead of dollying
  the eye, since dollying does nothing visible under a parallel projection
  and risked flying through geometry with no size cue, independent of
  camera position, so it works the same on any level regardless of layout.
  The sky/star/sun background stays perspective regardless, by design (their
  near-unit-magnitude geometry relies on the perspective divide to spread
  across the screen at all; a parallel scene with a perspective background
  is a deliberate decoupling, not an oversight, see `Camera::orthographic_projection`
  and `Camera::view_rotation_projection`'s doc comments).
- [x] Automatic render-quality scaling (Quality Level 1–21, frame-rate
  driven), live quality switching without a scene rebuild.
- [x] Scoped strictly to `Workspace`: a place's other services
  (`ReplicatedStorage`, `ServerStorage`, …) never leak into the render even
  if they happen to hold `BasePart`s.
- [x] **Downloaded assets are cached on disk, keyed by asset id, and never
  re-fetched from Roblox's CDN once they've landed once.** Reported as
  missing from real use, it isn't; `rbx_assets::AssetCache` writes every
  resolved `rbxassetid://` and Studio content-package fetch to
  `$XDG_CACHE_HOME/rbx-native/assets/` (`%LOCALAPPDATA%` on Windows),
  atomically (temp file + rename, so a crash mid-write can't corrupt an
  entry), and `AssetResolver::resolve_id`/`resolve_native` check it before
  ever calling the network fetcher, a second place, or a second reload of
  the same one, hits disk, not the CDN. Persists across process restarts,
  not just within one session. Still open: no size cap or eviction, so the
  directory only grows; low priority in practice, since Roblox's own
  asset ids are immutable content and the bytes never need invalidating.
- [x] **Assets are resolved off the render thread and swapped into the
  picture as they land**, the way Roblox's own engine streams them: a load
  returns with the scene drawable and its assets still arriving, and an
  edit naming a `MeshId`/`TextureID`/material this session has never
  decoded draws the fallback it already had for one that never resolved,
  the `MeshPart`'s box, the untextured mesh, plain plastic, asks for the
  asset in the background (`load::fetcher`, a worker pool behind
  `load::Resident`'s in-flight state) and folds it in on a later tick,
  instead of falling back to a full reload with a download in front of it.
  The four renderer passes that fetched their own textures inside
  `Renderer::rebuild` (`particles`, `beam`, `trail`, `gui::atlas`) read the
  loader's answer instead, so nothing on the render thread resolves an
  asset any more. On `marked.rbxl`: an unseen-`MeshId` edit is on screen in
  0.9 ms and the mesh itself swaps in 3.1 ms later, against a ~29 ms reload
  plus a fetch; a cold load's first drawable frame went from 1004 ms to
  462 ms, with the finished picture still at 978 ms.
- [x] **Loading a real place no longer spikes CPU (and, on a laptop, the
  fans) the way it was reported to from real use.** Both candidates the
  original report named turned out to matter. Profiled with a synthetic,
  CSG-heavy place (this repository ships no real one): resolving 40 legacy
  `UnionOperation`/`NegateOperation` booleans (30 leaves each) took ~6s
  single-threaded versus ~0.1s to generate the equivalent number of texture
  mip chains, so the CSG boolean was the dominant cost, but that mip-chain
  number only measured CPU-side mip generation, not the actual GPU upload
  burst, which turned out to matter on its own.
  `crates/rbx_viewer/src/scene/union.rs`'s `resolve` now runs each distinct
  asset's from-scratch BSP boolean across a bounded worker pool
  (`evaluate_all`, sized to available CPU parallelism rather than a fixed
  count, since this work is CPU-bound rather than rate-limited by a remote
  server) instead of one after another on the caller's own thread, the
  same synthetic place now resolves in ~0.8-1.1s. Separately,
  `renderer/textured.rs`'s `Textured::new` used to upload every
  `Decal`/`Texture` image's full mip chain to the GPU in one uninterrupted
  burst before the renderer was usable at all; it now seeds each slot with
  a cheap placeholder and `Renderer::draw` uploads a bounded number of the
  real images per call (`texture::PER_FRAME`), so a place with many
  textures spreads that cost across the frames after load instead of
  stalling the first one. Measured directly (real GPU, 60 synthetic
  1024x1024 images, no network, no committed asset): one burst uploading
  all of them took ~245-295ms, while spreading it across 8 budgeted frames
  kept every single frame under ~33ms. The one-shot `rbxview --screenshot`
  path has no next frame to spread across, so it drains any remaining
  upload immediately (`Renderer::finish_loading`) before capturing rather
  than writing out a PNG with textures still mid-upload.
- [x] **An orientation/axis indicator in the corner of the viewport**
  (top-right), six small coloured, lettered dots (`Right`/`Left`/`Top`/
  `Bottom`/`Front`/`Back`, red/green/blue per axis, the same colours the
  Move/Rotate/Scale gizmo already uses), positioned by projecting the free
  camera's current basis (`rbx_viewer::Pose::basis`) rather than a literal
  3D cube mesh, the same flat 2D approach Blender's own gizmo actually
  draws with. Toggleable off from the Viewport dock
  (`Orientation Indicator`, next to `Orthographic`), on by default and
  persisted the same way. As flagged when this was picked up: a genuine
  rbx-native addition inspired by Blender/SketchUp/3ds Max conventions, not
  a claim that Studio itself has one. Click-to-snap-camera-to-a-face (real
  in those other tools) is deliberately not implemented, this is a static,
  informational indicator only.
- [x] **An FPS/frame-time readout**, matching real Studio's own
  performance-debugging surface rather than inventing a new one: Studio's
  `Window > Performance > Stats` toggles a debug stats overlay, and
  `Ctrl`+`F6` opens the MicroProfiler directly for a per-system frame-time
  breakdown. `rbxstudio`'s Viewport dock (a tab beside Output by default,
  so nothing is drawn over the scene) shows the render thread's
  last-measured fps and frame time beside the quality level, counted only
  while the dock is on screen, and reusing the same per-second numbers
  `workspace_view::stats` already computed to drive automatic quality
  scaling rather than a second timing mechanism. `rbxview`'s
  standalone title bar carries the same fps/frame-time reading now too,
  alongside the flight speed it already showed (it never displayed a
  quality level of its own to begin with, pinned or automatic), always on
  rather than behind a toggle, since it is a separate binary with no menu
  to put one in. A small `FrameRate` counts redraws over the same rolling
  one-second window `rbxstudio`'s does, and the title is composed
  (`app::title`, `app::fps` in `rbx_viewer`) with the identical fps/ms
  formatting the corner label uses, once the first window closes.
- [x] **Fast hit tests on dense meshes**: a hover, drag step or click
  tests the ray against each `MeshPart`'s box first, and a mesh of 256
  triangles or more walks a bounding volume hierarchy built the first time
  a ray reaches it (`pick::mesh::search`), with the same answers as testing
  every triangle. `scripts/bench.sh` times it as `hover pick`, and
  `examples/stress_place` writes a heavy synthetic place to measure on.
- [x] **Big maps: what was left after the hit-test fix**: file meshes,
  translucent ones included, and water are frustum culled, and every
  shadow map culls its casters (parts, meshes, terrain) against its own
  light's frustum rather than the camera's; a posed rig is never culled.
  A viewport frame no longer rebuilds the rest of the window: each dock,
  and the bars above and below the document, is a cached view
  (`shell::part_view`), redrawn only when something it read changed,
  which the vendored `gpui-pre` now tracks for entities a cached view read
  without observing. The hover hit test keeps one index of every pickable
  part's world box per DOM version (`pick::index`), so a ray reads nothing
  from the DOM for the parts it misses, and the hit-test trees grow on a
  background thread after each pick-set rebuild, a ray that comes first
  testing every triangle instead of waiting. `examples/views` counts draws
  and triangles from five views, and `scripts/bench.sh` times the
  `first hover`.
- [x] **A `Model`'s aggregate bounding box**: a plain click resolves to
  the outermost enclosing `Model` (see Editor's Select bullet), which has
  no `CFrame`/`Size` of its own, so it is outlined by one world-axis
  -aligned box around every `BasePart` beneath it at any depth, nested
  `Model`s included; a container with nothing drawable under it outlines
  nothing, there being nothing to box. The Move gizmo stands at that box's
  centre and carries every part inside it by the same offset, through the
  same `transform::Targets` machinery multi-select already used, and
  `Alt`/`⌥`-click still reaches one specific part inside the model and
  gizmos it with its own oriented box. One derivation
  (`rbx_viewer::gizmo::bounds_of`) feeds the outline and the gizmo's
  centre alike (the Scale handles stand on the pivot's own box instead,
  see "Pivot tools follow-ups" under Renderer), and the Align tool's own **Selection
  Bounds** agrees with it on the world axes. The outline itself is
  squared to the model's pivot (the `PrimaryPart`'s, or the `WorldPivot`)
  the way `Model:GetBoundingBox` orients Studio's box, so it turns with
  the pivot (`rbx_viewer::gizmo::bounds_along`).
  The box is drawn through whatever stands in front of it, as Studio's is;
  the Viewport dock can ask for it to be depth-tested
  against the scene instead (`Hide Selection Box Behind Parts`, off by
  default and persisted the same way `Orthographic` is).
- [x] Legacy union/negate parts reconstruct the real constituent
  geometry via a from-scratch CSG boolean. Where no tree survives, or the
  boolean cannot carve the one there is, the union's own baked `MeshData`
  is drawn instead (next bullet).
- [x] **Export and draw unions baked only as `MeshData`.** A union whose
  only geometry is a baked `MeshData`/CSGMDL blob, no `ChildData` inline
  or behind its `AssetId` (asset 305197512, 7 instances in marked.rbxl),
  now draws and exports as that mesh instead of its box
  (`scene::union::baked`). All three versions found in real files are
  read: version 2 (2015-era assets such as this one), a fully
  XOR-scrambled vertex and index array; version 4, the same with a LOD
  table after it (asset 4500696697, from the `rbx_mesh` crate's test
  meshes; only the first LOD is drawn, since every LOD is a whole mesh);
  and version 5, what Studio writes now. Version 5 scrambles only its
  header and holds counted per-vertex arrays, a delta-coded index stream
  and a LOD table. Nothing in Roblox's docs describes any of them, so the
  module doc says what was read off real blobs and what is left unread. All 71 baked meshes in the test places decode
  to closed meshes spanning their `InitialSize` (57 version 2, 14
  version 5). Each of the 63 whose union also carries its tree holds the
  same volume as the boolean carved from that tree: all 14 version 5
  exactly, version 2 within 1.3%. The version 4 blob's first LOD holds
  its asset's tree to within 0.001% and spans the same box; that tree (a
  wedge and five 0.05-thin wedge slivers) is measured by hand, since the
  boolean finds it leaky. It is read where no tree exists, and where the
  boolean fails on the tree there is (that union now draws its 350-triangle
  bake instead of six pieces); every union whose tree carves still draws
  the carve. The bake comes from the asset beside the tree, or from the
  union's own `MeshData2` when it carries its tree inline. A union
  carrying `MeshData` inline with no tree and no `AssetId` is drawn the
  same way. Every union in the test places now resolves: in marked.rbxl,
  467 carve, the 7 decode and 13 are empty.
- [x] **Give each of a failed-CSG union's recovered fallback pieces its
  own identity.** Every piece now carries a `scene::PartId` of its own,
  the union's referent plus its position in the operation tree's additive
  order, which the asset's bytes alone decide, so moving or recolouring a
  union cannot renumber them. `Scene::resync_part` re-derives the pieces
  from the boolean `load::Resident` already carved and patches each in the
  slot it had, instead of refusing; `Rebuild::Union` is gone, and so is
  the reload a union edit used to cost (24.6 ms to 2.1 ms first frame
  readable on `FindTheCode.rbxl`: see `BENCHMARKS.md`). The union stays
  one thing to select, outline, click and cast a shadow from: it is
  placed, and its pieces are not.
- [x] **The `Handles`/`*HandleAdornment`/`Selection*` Instance family**
  (`Handles`, `ArcHandles`, `BoxHandleAdornment`, `SphereHandleAdornment`
  and siblings, `SelectionBox`, `SelectionSphere`), real, current,
  documented classes a script or plugin instantiates to draw 3D handles
  and outlines directly in the viewport, independent of this project's own
  Move/Scale/Rotate gizmo. **Drawn**, from a place file: see "What's been
  implemented" → Renderer. Checked directly against
  `reference/engine/classes/Handles`/`BoxHandleAdornment`/
  `SphereHandleAdornment`/`SelectionBox` rather than assumed, and **not**
  modelled on how **Building Tools by F3X** draws its own tools, it
  isn't: F3X's actual source
  (`F3XTeam/RBX-Building-Tools`, `Libraries/Handles.lua`) renders plain 2D
  `ImageButton`s inside a `ScreenGui`, hand-projected from 3D to screen
  space, the same ordinary GUI machinery this project already renders
  (see "What's been implemented" → Renderer's GUI containers), worth not
  conflating the two mechanisms just because both are called "handles."
- [x] **Selection outline thickness**: the outline (see `rbx_viewer::renderer::selection` and
  `renderer::outline`) is no longer a one-pixel `LineList` but a
  screen-space quad per edge, expanded in the vertex shader to a constant
  on-screen width (~3px selection blue, matching Studio's light-blue
  selection box; the hover cue rides the same path in amber).
- [x] **Selection outline shape conformance**: a `Ball`, `Cylinder`,
  wedge or mesh outlined as its oriented bounding box rather than as its
  own silhouette. A part now draws through the very mask-and-composite
  pass `Highlight` does (`renderer::cue`), so it outlines as its own
  shape, a ball as a circle, a `MeshPart` as its own polygon, while a
  container, which has no shape of its own to trace, keeps the box
  around everything beneath it. The hover cue rides the same path in its
  own amber. Real Studio's own highlight is documented
  (`parts/models.md`) only as a light-blue outline with no
  shape-conformance spec published: this is not a claim of parity with
  it, and the code says so, it is the same answer this renderer already
  gives for the one outline effect that *is* specified as a silhouette.
- [x] **Gizmo papercuts and third-party-tool parity requests**, from
  real use of the Move/Scale/Rotate gizmos above. Checked against
  `Roblox/creator-docs` (`parts.md`'s Transform Parts section), Roblox's
  own DevForum announcements and, where noted, **Building Tools by F3X**,
  a widely-used third-party Studio plugin, not native Studio:
  - **`Tab` summons the gizmo's handles to the cursor**, as Roblox's
    "Pivot Points - Studio Beta Update: Handle Summoning" post describes
    it: holding `Tab` brings the active tool's handles (Move, Scale,
    Rotate, and Transform's all three) to the point under the cursor, and
    releasing it sends them home. Rotate turns the selection about the
    summoned point, snapped onto a face's edge or vertex when the cursor is
    within 16 pixels of one and marked with a magenta dot, the threshold
    and indicator Roblox staff gave in that topic (replies #9 and #14),
    which also describe the snap for Rotate only ("it doesn't matter
    precisely where the handles are summoned to for Move"), so Move and
    Scale don't snap; Transform does, carrying Rotate's rings. The marker's
    size isn't published. Scale's balls stay "within the bounds of [the]
    selected object", which the post leaves unspecified beyond that and is
    read here as each ball sliding across its own face towards the cursor
    (`rbx_viewer::gizmo::Faces::summoned`). Handles are placed once, at
    the press, rather than chasing the cursor while `Tab` is held. `Tab`
    still moves keyboard focus whenever there is nothing to summon
    (`workspace_view::summon`).
  - **A small free-drag ball at the Move gizmo's own origin** (Move and
    Transform): grabbing it is the same drag-and-settle gesture as
    grabbing a selected part's body, held from the gizmo's origin instead
so a summoned Move gizmo far from the part still carries it freely.
    This editor's own addition; Studio's Move gizmo has none.
  - **Not adopted: F3X's `Shift`+`X`/`Shift`+`C` snap-toggle chord and its
    `H` hotkey-help overlay.** Both are F3X conventions with no
    `creator-docs` counterpart in native Studio, whose own documented
    snapping shortcut is holding `Shift` to suspend snapping mid-drag
    (already implemented, `transform::Snap::active`); F3X's `C` binding is
    also documented to clash with Studio's native `C` (Toggle Comment
    Cursor). Left out as native defaults on purpose rather than as an
    open item.

- [x] **Pivot tools**, matching Studio's real Model-tab **Edit Pivot**/
  **Reset** tools (checked against `studio/pivot-tools.md`). A sixth tool,
  **Edit Pivot**, in its own Model-tab group beside **Snap** and **Reset**:
  its arrows, rings and free-drag ball stand on the selected part's or
  model's pivot, in the pivot's own axes, and move or turn the pivot alone
a part's `PivotOffset`, a model's `PrimaryPart`'s `PivotOffset` or its
  `WorldPivot` (`rbx_lua::pivot::set_pivot`), one undo step per drag. With
  Snap on, the selection's corners, edge middles, face middles and centre
and, on a model, each part's own face middles and centre, as the
  docs' "Hotspots on a model" shot shows (the first 32 parts), are drawn
  as magenta points and a free drag lands on the nearest one, drawn
  larger while it holds it. A model's selection outline turns with its
  pivot, refreshed on every pivot edit. **Reset** puts the pivot back on the
  centre of the bounding box (squared to the pivot's own axes for a model).
  Move's and Rotate's handles stand on a lone selection's pivot, so a turn
  goes round it, and a viewport drag carries a dragged model's
  `WorldPivot` with its parts. Assigning a `Class.Model.PrimaryPart` moves
  the pivot to that part's own pivot, and deleting the part, from the
  Explorer or with Luau's `Destroy`: leaves the pivot where it was rather
  than snapping back (`rbx_lua::pivot::keep_pivots`). Also: the Properties
  panel's `Origin` row reads a part's or model's pivot the way `GetPivot`
  does and moves the instance the way `PivotTo` does (see Editor), and
  Luau, the Command Bar and scripts, has `PVInstance:GetPivot()` and
  `PVInstance:PivotTo()` through the same pivot (`rbx_lua::pivot`), with
  `BasePart.PivotOffset` readable and writable like any property. Scale's
  side of it is the next bullet.
- [x] **Pivot tools follow-ups**, the part of Studio's pivot behaviour
  (`studio/pivot-tools.md`) the Edit Pivot tool did not bring: Scale's
  handles stand on the pivot and scale about it, matching Studio's own
  `ScaleDragger` (its `ExtrudeHandles` and `DraggerSchemaCore`, read from
  the client's disassembled built-in plugin). A model's balls stand on its
  box squared to its pivot in Local space, or on the world axes anchored
  at the pivot in World space, grown to hold the pivot
  (`rbx_viewer::gizmo::scale_box`); a lone part keeps its own box, its
  `PivotOffset` left out. A pull scales the whole model by one factor from
  the opposite face, its pivot moving as one more scaled point; `Ctrl`
  scales about the pivot instead, the pull doubled as Studio doubles it,
  and is re-read on every move, the drag measured afresh when it changes
  so the model never jumps. A model of one part scales as a model, and a
  resized part's `PivotOffset` stretches with its `Size`, as Studio's
  fix-up does.

- [x] **Smooth terrain in the viewport.** `Workspace.Terrain` is meshed
  per chunk (Surface Nets over voxel fill, gradient normals, in parallel)
  and drawn with the same texture packs and `MaterialService` overrides
  parts use, tinted by `MaterialColors` and blended where materials meet
  instead of stepping along the voxel grid. Water is its own surface: a
  bright `WaterColor` body that clears to the bed in the shallows,
  irregular ripples from `WaterWaveSize`/`WaterWaveSpeed`, screen-space
  reflections of the scene weighted by `WaterReflectance`, and sun glints.
  `Terrain.Decoration` grows swaying grass on the Grass material, its
  length from `GrassLength`, bent by `Workspace.GlobalWind`. The quality
  level decides ripples (7+), reflections (10+) and how far and dense the
  grass reaches. Terrain casts shadows, frames the camera, and an edit
  re-meshes only the chunks it changed.
- [x] **Authoring and playing back a `KeyframeSequence` built locally**
  (`crates/rbx_animation`). A rig's joints are found as either class, a
  `Motor6D` or an `AnimationConstraint` (whose offsets are its
  attachments' `CFrame`s), and laid out through
  `Part1 = Part0 · C0 · Transform · C1⁻¹`. A clip is sampled per joint
  across that joint's own keys, eased by the earlier pose's
  `PoseEasingStyle`/`PoseEasingDirection` (`CubicV2` and the rest in the
  editor's sense, the deprecated `Cubic` reversed, `Constant` held or
  snapped). An `Animator` mixes tracks the way `AnimationPriority`
  documents it (per joint, highest priority down until the weights reach
  1, equal priorities weighted, `Core` lowest), with `Play`/`Stop`/
  `AdjustWeight` fades, speed, looping, `KeyframeReached` and marker
  events. Clips read from and write to `KeyframeSequence` /
  `Keyframe` / `Pose` / `KeyframeMarker` trees (structural poses at
  `Weight` 0), round-tripped through real `.rbxm` files. The research
  behind it, with each fact's source, is `docs/research/animation.md`.
- [x] **Playing back a published `Animation.AnimationId`**. The feared
  separate format does not exist: Roblox's asset delivery serves a
  published animation as an ordinary binary model holding one
  `KeyframeSequence` (a `CurveAnimation` for catalog emotes), checked on
  the stock R15 set, a later face-posed walk (913402848) and Rthro-era
  animation-pack idles. An `Animation` instance's id
  (`rbxassetid://…`, `http://www.roblox.com/asset/?id=…` and the
  assetdelivery form, read strictly so a clip name is never taken for an
  id) is downloaded afresh on every play, so an animation its owner has
  overwritten plays as it is now; the shared asset cache keeps the latest
  copy (replaced whenever the download differs) for when the download
  fails. It plays on its
  rig from the Explorer's **Play Animation** row (the rig the animation sits
  in, as the `Animate` script's are, else the bound one). Animation Graph
  Clip nodes naming a published id download before the preview starts.
- [x] **MaterialVariant Alpha Mode** (Studio beta, PR #407): behind a
  beta of the same name, a `MaterialVariant`'s `AlphaMode` decides what its
  colour map's alpha does, measured in Studio 0.748 with the beta on:
  Opaque ignores it (map times part colour, as with the beta off), TintMask
  blends from the bare map where the alpha is clear to the tinted map where
  it is opaque, Overlay from the part colour to the bare map, and
  Transparency colours like TintMask and cuts the surface out (no
  blending) below half alpha. Both ramps are linear in sRGB, as Studio
  draws them. The Properties row shows only with the beta on; the value
  round-trips either way.
- [x] **`PyramidHandleAdornment`** (PR #407): live in Studio 0.748 and
  drawn here like the other shape adornments, flat colour, single-sided
  unless `DoubleSided`. Measured there: the base is a regular polygon on
  the frame's origin with one edge flat along -Y and `Size` studs from that
  edge to the top (an even polygon's inradius is `Size`/2), the apex
  `Height` along -Z, `Sides` clamped to 3..32, negative `Height` flips the
  apex to +Z, negative `Size` turns the base half a turn, `Height` 0 is a
  flat polygon seen from both sides and `Size` 0 draws nothing.
  `SizeRelativeOffset`, `CFrame`, `AlwaysOnTop`, `ZIndex`, `Transparency`
  and `Color3` work as on the other handle adornments. `Shading` is not
  read for any adornment yet.
- [x] **Adornment blending and draw order, variant tiling start**
  (measured in Studio 0.748, 2026-11-24, side by side):
  - Blending: a depth-tested adornment is blended in sRGB values at exactly
    `1 - Transparency` *before* Studio's tone curve (an opaque white one
    shows 223), an `AlwaysOnTop` one after it (white stays 255). Here the
    depth-tested ones go into a layer the resolve lays over the frame
    through the measured curve, the on-top ones onto the finished frame.
    `LineHandleAdornment` fades faster (0.469, 0.27, 0.123, 0.047 at 0.25,
    0.5, 0.75, 0.9) and an on-top one draws at half its colour.
    `ImageHandleAdornment` is tinted by `Color3`. Every probe over flat
    white, grey and black is within 2 levels of Studio (was 36 on average,
    255 at worst).
  - Draw order: depth-tested adornments hide each other by depth (`ZIndex`
    ignored, crossing boxes cut along their intersection); on-top ones
    never test each other and are painted by `ZIndex`, then far to near
    along the view, then creation order; an opaque depth-tested one nearer
    than an on-top one hides it, parts never do; blended ones are painted
    far to near and write no depth; every tie goes to the later adornment.
  - Tiling: on a block or wedge the variant grid starts at each face's
    corner, the top and bottom face half a turn from the decal frame, a
    wedge's slope laid flat in its own plane. All 45 measured faces (blocks
    of uneven size, turned, and a wedge) match Studio's U/V directions with
    the origin within 0.31 stud. Balls, cylinders and corner wedges were
    measured the same way (5-stud ball, 7x5x5 cylinder, 5x4.5x6.5 corner
    wedge, 3 studs a tile, upright and turned): a round side takes the face
    of its box the normal leans towards, that face's grid pushed out onto
    it from the axis or the centre (two grids meet mirrored at each seam),
    a cylinder's ends and a corner wedge's flat sides are block faces, and
    every slope runs V down from its top: the corner wedge's back slope
    with U along +X, its left slope with U along +Z. Rendered against
    Studio's shots they correlate 0.31 to 0.59 per view, 0.51 on average
    like the blocks (0.54, 0.58), up from 0 to 0.21. Both corner wedge
    slopes, looked at square on for five sizes (5x4.5x6.5, 4x4x4, 6x3x5,
    3x6x8, 7x5x3) and a turned one, line up with Studio's to the pixel
    (0.02 stud), correlating 0.99.
  - Editor cues among them (measured in Studio 0.748, 2026-11-24): the
    selection and hover outlines are drawn over depth-tested adornments and
    under `AlwaysOnTop` ones, at their own colour where the part's edge is
    the nearest thing there and at 0.20 where a part or an opaque
    depth-tested adornment stands in front, blended in sRGB values. The
    transform handles are adornments in Studio's dragger, so they stand in
    the adornment depth: an adornment behind a handle leaves it showing, an
    `AlwaysOnTop` one behind it is hidden by it. Open: Studio's handles
    also show a faint (about 15%) ghost where an opaque depth-tested
    adornment covers them, which isn't drawn here; a selected Model is
    still a box here where Studio outlines its silhouette.
  - Selection classes: `SelectionBox` (lines and surface),
    `SelectionSphere`, `Handles` and `ArcHandles` are one-sided like
    Studio's, so a see-through surface fades as one layer (box lines show
    two where the near and far bars overlap, as there). Effective alpha
    over Studio's at Transparency 0.25 to 0.9 is off by 0.039 on average
    (was 0.18), 0.15 at worst. `SelectionSphere` is as wide as the
    adornee's smallest side, not its bounding sphere, and its outline is a
    band facing the camera between the silhouettes of spheres 0.8 stud
    smaller and 0.2 bigger (a disc below 0.8 of radius, nothing from inside
    it), within 0.01 stud on cubes 0.5 to 8 across seen from 12 to 84 studs.
    It's drawn at twice its `Color3` through the depth-tested curve, which
    lands within 4 of Studio's on screen at Transparency 0, 0.5 and 0.8
    over black and grey; that also measured the curve past white (1.32 on
    242, 2 on 253). They stack with the handle shapes by depth, under on-top
    ones, as measured. Not matched, on purpose: Studio sometimes draws a
    `SelectionBox` surface lit by the scene (darker, and darker still at
    night), but it isn't tied to sharing the adornee with `Handles`. In one
    session 7 of 12 boxes did it, one with no handles at all, and of two
    built the same way one did and one didn't; toggling `Visible` changed
    which, and after re-adding the handles none did. That's Studio's
    internal draw state, nothing a place file decides, so the plain surface
    stays.

### Editor (`rbx_studio`, binary `rbxstudio`)
- [x] Explorer: this project's own flat, from-scratch class icon kit
  (`assets/icons/default/dark`, 329 classes onto 142 of its 152 tiles,
  Roblox's 147-tile layout plus five of its own) rasterized and painted per row
  (`class_icons.rs`), with Lucide glyphs as the fallback for anything the
  kit doesn't cover, Roblox's own sprite sheet is no longer downloaded or
  drawn anywhere in the editor. Default service filter with a "show all"
  toggle, selection with a viewport highlight, instance insert/delete.
  A `Folder` or `Model` whose `ExplorerIconContent` names an image shows
  that image as its row icon (2026-11-20), the way Studio 0.748 does: fit
  into the icon's square, untouched by `IconTint` or a colour tag, and the
  class icon until it loads or when it fails to. Editing the property in
  Properties swaps the icon right away.
- [x] Properties panel: real per-type widgets (checkbox, colour picker,
  enum dropdown, `BrickColor` palette, numeric fields), grouped into
  collapsible categories named as Roblox's own Properties panel names
  them, live,
  reflects DOM mutations from any source (script, undo/redo, the camera
  moving) without a manual refresh.
  - **The class's whole sheet**, built from the reflection database rather
    than from what the file happened to store, with anything the file left
    out filled from the class's defaults (see Format & parsing). Rows go by
    Studio's names (`Color`, `Size`, `Shape`) while an edit still lands
    under the name the renderer and the writer read (`Color3uint8`, `size`,
    `shape`).
  - **A multi-selection shows what it shares**: a value every instance
    agrees on reads normally, one they don't reads blank (per component,
    for a vector) or as a dash on a checkbox, and an edit applies to all of
    them as one undo step.
  - **Numeric values open like Studio's**: a `Vector3`, a `UDim2`, a
    `CFrame` is one name/value row showing the whole value (`0, 5, 0`,
    still typeable as one) with an expander that drops its components
    underneath, `Position` and `Orientation` each over their own three for
    a `CFrame`. A collapsed row builds no component fields at all. A
    bounded property (`Transparency`, `ClockTime`, a `GuiObject`'s
    `Rotation`) also gets a slider beside its field; the dump carries no
    bounds, so they are a named table (`properties::ranges`) that only
    decides how far the rail reaches.
  - **`BrickColor`**: the full 208-colour table from Roblox's docs, laid out
    as Studio's honeycomb picker and workable by keyboard. A part's
    `BrickColor` row reads the nearest palette colour off `Color` and writes
    a pick back to it, since `Color` is all Roblox saves.
  - **`Content`** (`Decal.Texture`, `MeshPart.MeshId`): an asset URI field,
    read back the way Roblox's own `Content.fromUri`/`fromAssetId` read
    theirs, an empty field (or asset `0`) clears it to none, and a bare
    number becomes `rbxassetid://<id>`. The 14 `Content` properties
    creator-docs says take an object (`Decal.TextureContent`,
    `MeshPart.MeshContent`, `ImageLabel.ImageContent`,
    `VideoFrame.VideoContent`, …) get a pick button beside the field that
    arms the same pick as a `Ref` row, limited to that property's class
    (`EditableImage`, `EditableMesh`, `VideoCapture`); legacy ContentIds
    (`Decal.Texture`, `MeshPart.MeshId`) stay URI-only, since they save as
    strings. Binary files read and write `Content` source tags zigzagged, as
    Studio writes them.
  - **`Origin`**, which Studio lists under Transform: where a part's or
    model's pivot stands in the world, read as `GetPivot` reads it, and
    moved as `PivotTo` moves it when one is typed, a model's parts and its
    pivot together, as one undo step.
  - **Instance references** (`ObjectValue.Value`, `Weld.Part0`) are picked
    the way Studio does it: click the row, then the instance in the
    Explorer or the 3D view, which sets the property instead of selecting.
    A viewport click lands on what a click would select (the model, or the
    part with Alt), or on the part under the cursor when the property only
    holds a part; the hover outline previews it. An unset one is
    listed as `nil` rather than left out; Escape backs out of a pick, the
    row's `×` (or Delete) clears it, and an instance of the wrong class for
    the property, per the API dump, is refused, as is a `PrimaryPart`
    outside its model.
  - **Left as they are, by choice**: `Font` edits as three typed fields; a
    family list, which would make it a picker, lives in `rbx_viewer`'s font
    package. `SharedString`, `UniqueId`, `SecurityCapabilities` and
    `Unknown` stay read-only, identities and opaque payloads, which editing
    by hand corrupts rather than edits.
  - **Computed, read-only**: `Mass`, `CenterOfMass`,
    `CurrentPhysicalProperties` and the assembly's mass and centre, shown
    only where Roblox documents exactly how they are computed.
  - Rows are separated by hairlines, and property names, attribute names
    and tag chips share one left edge. The filter finds a `CFrame` row by
    its Position and Orientation fields as well as its name.
- [x] A general pass on how the panel renders each type, checked against
  the API dump itself rather than against memory of how Roblox types are
  conventionally shown: every `DataType`/`Primitive`-typed property the
  live, daily-synced `assets/API-Dump.json` declares a default for (via
  `ReflectionDatabase::embedded`) is walked by a standing test
  (`properties::tests::every_dump_property_gets_a_real_editor_or_is_text_by_design`)
  that fails if one's value ever falls into the plain-text catch-all
  without being one of the types that genuinely is just typed text by
  design (a string, a number, a `Content` URI). Confirms the pass this
  item asked for is in fact complete, `CFrame`, `BrickColor`, `Ray`,
  `Vector3int16`, `Faces`, `Axes`, `NumberRange`, `UDim`, `UDim2`, `Rect`,
  `OptionalCFrame`, `PhysicalProperties` and `Font` all have their own
  widget already (see the bullets above), and keeps it that way as new
  Roblox types arrive through the daily sync, rather than being a one-time
  read of the dump.
- [x] A `Variant` that may simply be absent (`OptionalCFrame`, the DOM's
  only such type, `Model.WorldPivotData`) edits through a present/absent
  checkbox above the ordinary `CFrame` editor, which is drawn only while
  there is a value to edit. Turning it off clears the value; turning it
  back on restores whatever it held rather than resetting to the origin.
  Not a Studio parity claim, real Studio never surfaces an optional
  `CFrame` at all, so the checkbox's caption says plainly what it means
  rather than borrowing a term from somewhere it isn't used.
- [x] Properties panel hides properties Studio itself never shows:
  `rbx_reflection`'s `PropertyDescriptor` carries the dump's per-property
  `Tags` and `Serialization` (`CanLoad`/`CanSave`), and the panel leaves
  out anything tagged `Hidden` or `Deprecated`: a deprecated property is
  an old spelling kept under a newer name (`className`, `Fire.size`) or
  one superseded or inert (`Sound.Pitch`, `FormFactorPart.FormFactor`),
  so its row would either duplicate the live one or do nothing. A part's
  position and rotation edit through its `CFrame` row's Position and
  Orientation fields and its `Origin` row. A property tagged `ReadOnly`,
  or one Studio never saves, shows with no edit widget, unless it is
  saved under another name: the dump reports `BasePart.Size` as
  `CanSave: false` only because a file holds it as `size`, so `Size`
  edits. `Tags` and `AttributesSerialize`, which the dump does not list at
  all, get no row either; the Attributes/Tags section is their editor.
- [x] Command Bar (Luau against the live DataModel) with an Output dock:
  run history, Clear, a success/error filter, click-to-recall a past
  command.
- [x] App-level warnings reach the Output dock without a Play session ever
  running: `OutputLog::push_warning`/`Feedback::Warning`, fed by every
  asset fetch/decode failure a place's initial load or any reload produces
both the plain fetch failure and the silent fall back to a default
  texture, along `Headless::drain_warnings` → the render thread's
  `Ready.warnings` → `WorkspaceView`'s `AssetWarnings` event → `Shell`.
  They surface continuously rather than on a flush, so nothing is left
  pending by the time a save happens. A warning is its own row kind
  (orange, alert icon) and its own **Warnings** bucket beside All/Output/
  Errors, which is what Studio's own window does, it "filters output by
  type, such as **Error** or **Warning**" (`studio/output.md`), and each
  bucket holds exactly one kind, so a warning no longer doubles as
  `Output`. That includes the `ParticleEmitter`/`Beam`/`Trail`/`ImageLabel`
  textures the render passes only ever see an *answer* for: their failure
  is reduced to "no image" before a pass sees it, so the warning is carried
  out of `Loaded::resolve_effect_images` instead, the streaming loader
  already reported them through `Resident::poll`; the blocking one (the CLI
  viewer, and every test) was dropping them on the floor.
- [x] Menu bar (File/Edit/Model/View) wired to real actions where one
  exists; everything else an honestly-disabled placeholder rather than a
  button that looks functional and isn't.
- [x] The menu bar is reachable from the keyboard, which closes the last
  WCAG 2.1.1 (Keyboard, Level A) gap in this editor. **F10**, or a bare
  **Alt** tap, moves focus into it from wherever focus happens to be;
  Left/Right walk the titles and wrap; Enter, Space or Down opens the
  focused one; Escape closes an open menu, and Escape again leaves the bar
  and puts focus back exactly where it came from. It is deliberately *not*
  a Tab stop: Tab walks the editor's regions, and a fifth region everyone
  has to pass through on the way to the ribbon is not what the desktop
  convention asks for. An Alt *tap* is told apart from Alt-the-modifier,
  which this editor uses live, for the Ball/Cylinder Scale lock and for
  selection cycling, by a small state machine where anything at all
  arriving while Alt is held cancels the tap (`menu_bar::alt_tap`).
  This meant owning the bar rather than the toolkit's ready-made
  `AppMenuBar`, whose current title is a private field with no way in from
  outside; each dropdown is still the toolkit's own `PopupMenu`, keyboard
  contract and all. Two conveniences beyond what this needed are not
  there: access-key mnemonics (Alt+F for File), and Down preselecting the
  first item of the menu it opens, `PopupMenu`'s selected index is
  private, so Down opens the menu and a second Down steps into it.
- [x] Tags editor (`CollectionService`), in the same Properties panel
  section as the attributes above: existing tags as removable chips, and an
  add-tag field matching `CollectionService:AddTag`'s own semantics (adding
  an already-applied tag is a no-op, not an error; an empty tag is refused,
  since this crate's `\0`-joined wire format cannot tell an empty tag apart
  from none at all). The panel's filter box searches tag names alongside
  the reflected property rows, through the same `properties::matches`.
- [x] Undo/redo (`Ctrl+Z`/`Ctrl+Y`), bit-for-bit reversion verified.
- [x] Save (`Ctrl+S`, writes back in the file's original format, atomic
  write).
- [x] Dockable, rearrangeable panel layout (`shell::layout`, drawn by
  `shell::docks`) with persistence, layout position/size/docking state
  saved across restarts, plus persisted settings (quality, service
  visibility).
- [x] **Drag-to-rearrange docks**: real now, by the tab. A panel's home is
  data (`shell::layout`) rather than the order of three `.child()` calls:
  an edge holds a stack of docks, a dock holds tabs, and dragging a tab
  offers both, land on a strip to join it, land on a dock's half to make
  a new one beside it, at the size it will be. An edge holding nothing
  grows a ghost dock while a drag is in flight, easing open and shut, so
  an edge you emptied can be filled again. Drag a tab past the window and
  it tears out into a window of its own; a dock can be closed from its tab
  and reopened from the ribbon's Home tab or the View menu. The whole
  arrangement persists. The non-drag half is there too and is not
  decoration, "Move to Left/Right/Bottom", "Float" and "Close" on each
  dock's own menu, going through the same one transform, because the
  reference guidance treats drag-only rearrangement as a failure rather
  than a gap. Still open: a torn-out panel cannot be dragged back into the
  main window, GPUI's drag-and-drop is per-window, so it goes back by
  closing its window, which returns it to where it started.
- [x] Live camera pose reflected into `Workspace.CurrentCamera.CFrame` as
  you fly, throttled and explicitly excluded from undo history.
- [x] Fast-path scene updates: a `Lighting`/`Atmosphere`/post-effect edit or
  a single part's property change patches the GPU state directly instead
  of rebuilding the whole scene, editing stays interactive on large real
  places.
- [x] Every edit reaches the viewport as a patch of the instances it
  touched, never a rebuild, the Roblox model, where the DataModel is the
  live scene and a property write is an event applied to that one
  instance. `Headless::apply_changes` takes the `Change` log a mutation
  produced, a Properties row, a viewport drag, a Command Bar script
  touching a hundred parts, the Explorer's insert, delete and drag-drop,
  and undo/redo of any of them (`shell/history.rs` hands over the very log
  the undone mutation produced, against the restored DOM), and re-derives
  only what it names: a part's box or mesh, its shadow caster and outline,
  the decals, lights, emitters and attachments hung off it; a `Model`
  moved reaches its whole subtree; a failed-CSG union drawn as its
  recovered pieces is patched piece by piece, each piece addressed by an
  identity of its own (`scene::PartId`). An edit naming an asset that was
  never downloaded, a mesh, texture, material pack, `SurfaceAppearance`
  set or legacy union asset alike, is patched too, onto its fallback,
  with the asset fetched in the background (see the renderer's
  asset-streaming entry above) instead of forcing a reload the way it once
  did. What still rebuilds the whole scene is the closed list in
  `rbx_viewer::Rebuild`, down to three: a `Sky` edit (the environment
  probe is prefiltered from its six panels), a
  `MaterialVariant`/`MaterialService` edit (the material catalog is
  defined from the service), and a material needing a texture-array layer
  past the ones uploaded.
- [x] **Interactive viewport gizmos, Select/Move/Scale/Rotate/Transform,
  matching Studio's real toolbar and behaviour**, checked against
  `Roblox/creator-docs` (`parts/index.md#transform-parts`,
  `parts/models.md#select-models`) rather than assumed:
  - **Select**: clicking an outlined object selects it, resolving to the
    outermost enclosing model; `Alt`/`⌥`-click cycles through whatever's
    under the cursor instead of just the nearest hit ("selection
    cycling"), matching Studio's own mechanism rather than a
    `Shift`-click-into-children behaviour it doesn't actually have.
    Cycling is a plain geometric raycast against every part the ray
    crosses (`rbx_viewer::pick::parts_along`), sorted nearest first, not a
    depth-buffer occlusion test, so it already reaches a part fully
    nested inside another (an invisible hitbox sitting inside a visible
    part, say) or buried several levels into a `Model`, one `Alt`-click at
    a time, without ever needing to select the enclosing part or model
    first; whatever it lands on gets a gizmo exactly as any other
    selected `BasePart` does, since cycling deliberately never resolves up
    to a `Model` the way a plain click does.
    `Shift`/`Ctrl`/`Cmd`-click adds another top-level object to the
    selection instead of replacing it.
  - **Move** (`2`), **Scale** (`3`), **Rotate** (`4`), colored axis
    draggers/handles/rings per axis; `Ctrl`/`Cmd`+`L` toggles world/local
    orientation, with an `L` indicator when local is active. While a Move
    or Scale handle is held only that handle is drawn, as in Studio, over
    the guides rather than under them. Move is also
    draggable by the part's own body ("cursor dragging"), which rests the
    part on whatever the cursor passes over, real geometry, not a
    bounding box, falling back to sliding flat across the view only when
    the cursor is over nothing.
  - **Transform** (`5`), the ribbon's 5th tool, Move's arrows, Scale's
    balls and Rotate's rings all drawn and grabbable over the same
    selection at once. Confirmed against the API dump this project syncs
    daily (`assets/API-Dump.json`, `Enums` → `RibbonTool`, value `4`) and
    `creator-docs`' own enum reference (`reference/engine/enums/
    RibbonTool.yaml`) rather than guessed at, both give
    `Enum.RibbonTool.Transform` the exact summary "provides combined move,
    scale, and rotate handles in a single gizmo"; `parts/index.md`'s prose
    never names it, only using "transform" as the umbrella term for the
    other three together. A grab tries Move's arrows first, then Rotate's
    rings, then Scale's balls (innermost reach first), each behaving
    exactly as it does under its own tool; cursor-dragging the part's body
    works here too, since Transform draws Move's own arrows over the same
    part. No shortcut for it is documented anywhere Roblox publishes, so
    `5` is this editor's own choice, continuing the other three's run of
    digits.
  - **Snapping**: move/scale snap in studs, rotate snap in degrees, each
    with its own toolbar increment field and enable/disable checkbox;
    holding `Shift` suspends snapping for as long as it is held, the way
    Studio's draggers read it. A free drag lands the grabbed point on the
    face under the cursor, rounded onto that face's grid from its nearest
    corner and, with Snap to Parts, onto its edges and centre lines,
    squaring the selection onto an angled face (`Alt` keeps its
    orientation); a Move/Scale handle drag soft-snaps to nearby parts'
    faces along its axis. While cursor-dragging a part, `T`/`R` tilt/rotate
    it 90°, eased over Studio's 0.13 seconds.
  - **Dragger guides**, read off Studio's own DraggerFramework: a white
    ruler to the two nearest edges while hovering, a yellow one with minor
    and major ticks while dragging, a yellow line across the face when the
    part lines up with one of its edges or its centre, and, on a Move
    handle, the axis line with a dot wherever the selection's leading face,
    trailing face or pivot would meet a nearby part, which the drag takes
    over the grid step when it is the nearer. The handle trails a line back
    to where the drag began. Each guide and dragger setting is a Viewport
    dock toggle named after the Studio setting it mirrors (Show Hover
    Ruler, Show Target Snap, Show Dragged Point, Show Measurement, Snap to
    Parts, Align Dragged Objects).
  - **Multi-select**: `Shift`/`Ctrl`/`Cmd`-click adds/removes a top-level
    object; the Explorer, viewport outline and Properties panel all follow
    the whole set. One Move gizmo appears, centred on the selection's
    bounding box; dragging any handle, or any selected part's own body,
    moves the whole group together by the same offset, so its layout
    relative to itself never changes. Scale and Rotate act on the whole
    selection too, centred on its bounding box: Rotate turns every part
    about that centre, and Scale grows the group about the box's opposite
    face by one factor (the way `Model:ScaleTo` scales, a per-axis stretch
    is nothing a rotated part's own `Size` can express, and Studio gives
    the tools no per-axis model behaviour). A lone part keeps its own
    per-axis Scale.
  - Clicking (and dragging) resolves against the shape actually drawn,
    sphere, capped cylinder, wedge slope, a downloaded mesh's own
    triangles, not the part's bounding box.
  - **Placement**: the ribbon's Tools group, Select/Move/Scale/Rotate/
    Transform, the local-axis toggle, then the chevron that opens the snap
    increments and the Align popover.

- [x] **Group/ungroup operations**: `Ctrl+G` (or Model ⟩ Group) wraps the
  current selection in one new `Model`, parented where the selection
  itself was; `Ctrl+Shift+G` (or Model ⟩ Ungroup) unwraps a selected
  `Model` back into its own parent and removes it. A selection spanning
  more than one parent refuses Group cleanly rather than picking one
  arbitrarily; ungrouping something that isn't a `Model`, or an empty one,
  is a clean no-op. Each is one undo step regardless of how many instances
  it moves. Out of scope, matching real Studio's own separate Pivot tools
  (see "What's been implemented" → Renderer's Pivot tools): the new
  `Model` gets no computed
  `PrimaryPart` or pivot, just Roblox's own empty-pivot default.

- [x] **Light guides**: select a `SpotLight`, `PointLight` or
  `SurfaceLight` and the viewport draws how far it reaches, as Studio's
  "Show Light Guides" does: three great circles of `Range` around a point
  light, a spot's cone out to its spherical cap with the axis line running
  past the rim, and a surface light's frustum from its whole face. Drawn
  in the light's own `Color`, following a Range/Angle/Face edit live, and
  only for a selected, enabled light, never for the part it hangs on.
  Toggled from the Viewport dock. A `SurfaceLight` also lights exactly that
  frustum now, measured from the nearest point on its face rather than as
  a cone from the face's centre.

- [x] **Change Class**: from an Explorer row's context menu, the whole
  selection changes class in place (a `Part` into a `WedgePart`, a `Frame`
  into a `TextButton`, a `Script` into a `LocalScript`) as one undo step.
  The instance keeps its referent, so everything that pointed at it, a
  `Weld.Part0`, a `PrimaryPart`, the selection, an open script tab, still
  does, which a plugin that destroys and recreates the instance cannot
  offer. A property the new class has no room for is dropped (the picker
  says which before you pick), one still at the old class's default takes
  the new class's own (a stock `Part` becomes a 2 × 2 × 2 `TrussPart`),
  and tags, attributes and anything the API dump does not describe always
  survive. Related classes and this session's recent picks list first; a
  service keeps its class.

- [x] **Sun tool** (Model page), places the sun, or from its Moon tile the
  moon, by pointing at the scene instead of typing a time and a latitude:
  drag it across the **Sky**; press a surface and it shines straight onto
  that **Face**; press an object and drag to where its **Shadow** should
  fall; or press a surface and it moves to where its **Glint** reaches the
  camera. Every step writes `TimeOfDay` and `GeographicLatitude` as a
  patch rather than a rebuild, and the whole drag is one undo. Face and
  Glint aim off the surface a part is drawn with, a wedge's slope, a
  ball's curve, a mesh's triangle, not its box. A stretch of sky no
  latitude inside ±90° reaches is held at its rim, and the readout says
  so. Not a Studio built-in: an rbx-native addition.

- [x] **A real script editor**: double-clicking a `Script`, `LocalScript`
  or `ModuleScript` in the Explorer opens it in the Script Editor dock
  panel, which shares the viewport's tab group the way Studio's own does.
  Several scripts open as several tabs, each closable; re-opening one
  already open focuses its tab rather than re-seeding it.
  - **Luau syntax highlighting** from a hand-written lexer
    (`script_editor::luau`) plugged into GPUI Kit's own
    `InputHighlighter` seam, so it costs no grammar crate and takes its
    colours from the active theme. Luau, not Lua: type annotations,
    `continue`/`export`/`type`, compound assignment, `0b` literals,
    digit separators and backtick interpolation all lex correctly, where
    a Lua 5.1 grammar treats each as a parse error.
  - **Edits reach the live DOM** through the same `set_property` every
    other property edit ends at, 400 ms after typing stops, with an undo
    snapshot per typing burst. Ctrl+S, undo and redo flush any pending
    write first, so each acts on the text as typed. An open tab is
    reconciled against the DOM on every render, so an undo or a Command
    Bar script re-seeds it and a deleted script closes its tab.
  - `Source` is now read-only in the Properties panel for script classes:
    a one-line field is the wrong shape for code, and that panel's commit
    path trims what it writes, which silently ate a script's trailing
    newline.
  - **Still open** (their own bullets under "What's planned"): the
    table-stakes conveniences (multi-cursor, Find/Replace, Go to
    Declaration, the function filter), `luau-lsp` integration, script
    debugging, and new-script templates. With focus in an editor, Ctrl+Z
    is the editor's own text undo rather than the place's history, the
    split Studio makes, and Edit > Undo still reaches the latter.
- [x] **Table-stakes script editor conveniences**, per
  `studio/script-editor.md`, none of them depending on `luau-lsp`.
  - **Multi-cursor editing**: Alt-click adds a cursor, Alt+Shift-drag
    (Ctrl+Alt-drag on Linux as well) selects a column block, and
    add-cursor-above/below is Ctrl+Alt+Up/Down on Windows, Shift+Alt on
    Linux and Cmd+Alt on macOS. All of it is GPUI Kit's own editor, which
    was multi-cursor already; nothing had to be retrofitted.
    Ctrl+D (Cmd+D) adds a cursor at the next match of the selection and
    Shift+Alt+L one at every match, Studio's own bindings: exact case,
    whole words when started from a bare cursor, wrapping to the top.
    Adding a selection from outside the widget needed an API upstream
    keeps private, so `gpui-base` is vendored with it (`vendor/README.md`).
  - **Find/Replace** in the current script: Ctrl+F, and Ctrl+H for
    replace, is the editor's own search bar with a match count, case
    toggle and next/previous.
  - **Find in Place** (Ctrl+Shift+F, Ctrl+Shift+H to replace): a dock
    that searches the `Source` of every script in the place, open or
    not (an open tab's unsaved typing counts). Match case, whole word
    and regex toggles, a Where field to filter by the script's full
    name, one collapsible group per script with a row per match, and
    previous/next. A click or Enter opens the script on the match.
    Replace and Replace All write straight to the place as one undo
    step, so Ctrl+Z puts every script back, closed ones too, which
    Studio's own can't. Regex replacements take `$1` groups.
  - **Go to Declaration**: Ctrl-hover underlines a name that resolves,
    and Ctrl-click or the right-click menu's Go to Definition jumps to
    where it was declared. It resolves locals, parameters and loop
    variables by block scope, and falls back to a `function` statement
    whose name ends in the same word, which covers `M.helper()` and
    `self:method()`. It reads the lexer's tokens with no parse tree
    (`script_editor::outline`), and works within one script only.
  - **Script Function Filter** (Alt+F): the same overlay, listing every
    named function in the current script (`function a.b:c`,
    `local function f`, `local f = function`) with its line, filtered as
    you type.
- [x] **`luau-lsp` integration**: autocomplete, hover, Go to Definition
  and diagnostics in the script editor, from `luau-lsp` spoken to over
  stdio (`luau_lsp`). A pinned release (1.70.1) is built into `rbxstudio`
  by `build.rs`, checked against its SHA-256, and unpacked into the cache
  folder on first use; `RBX_STUDIO_LUAU_LSP` runs another.
  - **The place as a workspace**: every script is written to a scratch
    folder, one file per referent, beside a Rojo-format `sourcemap.json`
    of the whole instance tree, non-scripts included, so `require` of a
    `ModuleScript` and `workspace.Part` resolve. It is rewritten (changed
    files only) whenever the undo history moves, and the server is told
    which files changed.
  - **Roblox intellisense**: Roblox's API types and its reference text
    are the files `luau-lsp`'s VS Code extension uses. They are cached
    with the Studio version they were fetched for, and asked for again
    only once Roblox ships a new one, by `ETag`, so an unchanged file is
    never downloaded twice. Completion covers members, services,
    `Enum`s and class names (`Instance.new("Spaw` offers
    `SpawnLocation`), with each item's type and description; hover shows
    a name's type and Roblox's own documentation.
  - **Go to Definition** follows a name into another script (a
    `require`d module's function, say) and opens its tab; Ctrl-click and
    the right-click menu both go through the server, with the lexer lookup
    as the fallback.
  - **Squiggles**: the kit's editor draws them, and hovering one shows
    its message above the type. Two small fixes to the vendored
    `gpui-base` were needed for them to show at all (`vendor/README.md`).
- [x] **Script Analysis**, built on those same diagnostics rather than a
  second analysis pass: a Script Editor dock listing every problem across
  the whole place, open or not (`workspace/diagnostic`), grouped under
  each script's full name with its line and column, and a header count.
  Clicking a problem opens the script with the cursor on it. It says so
  when `luau-lsp` is missing or fails to start, with a Retry button.
- [x] **Graph mode: a script shown as a node graph**, in the spirit of
  Unreal Blueprint and Blender's nodes, for people new to scripting and
  for accessibility. A Code | Graph toggle in a new Script Editor toolbar
  (with the script's path, undo/redo and its own tools per side) and a
  status line under it (`Ln 7, Col 22 · Luau · no errors` on the Code
  side, node, wire and error counts on the Graph side). The script's
  **Luau `Source` stays the only copy**: places save plain Luau and
  nothing graph-related, and Graph mode draws the graph from `Source`
  each time it opens and whenever the code changes elsewhere (an edit in
  Code mode, undo, a sync). Every Luau construct becomes nodes, parsed
  with full_moon: events with their parameters, functions and methods,
  closures, `if`/`elseif`, every loop with `break` and `continue`,
  returns, tables, indexing, multiple and compound assignment, varargs,
  string interpolation, operators with Luau's precedence, if-expressions,
  types, `require` and globals, and comments as Note nodes where they
  stand; familiar calls get friendly nodes (Print, Find First Child,
  Touched…) with plain-language names. A corpus test checks that every
  script in the test places and a sample of edge cases comes back from
  the graph byte for byte. A script that does not parse opens as one code
  block under a warning naming the line. Editing the graph writes Luau
  back to `Source` at once, as one undo step, rewriting only the
  statements it touched; opening the graph or tidying it never changes
  the code. About seventy friendly node kinds plus the language ones with
  typed, colour-coded pins. The canvas pans and zooms, draws a dot grid,
  wires, named group frames (resized from their edges and corners) and a
  minimap; nodes are added from a searchable menu (Shift+A, a
  double-click, or a wire dropped on nothing, which narrows it to nodes
  that wire can end on), wired by dragging pins, moved, box-selected,
  duplicated, grouped and deleted, literals and names are typed in place,
  and calls, tables and returns grow inputs from the node's menu. **Optimize
  graph** (toolbar and canvas menu, or on every open from Studio Settings)
  lays the graph out in layers: flow left to right, values beside what
  reads them, few crossings, no overlaps, groups kept around their nodes,
  undone in one step. Node positions, groups and the view are remembered
  per script on this machine, matched to the code they came from, so
  editing the code elsewhere keeps the untouched nodes in place; they are
  never written into the place or the Argon project. Nodes, pins and the
  toolbar carry screen-reader labels, Tab and the arrows walk the nodes in
  run order, Enter edits a field, Shift+F10 opens a node's menu.
- [x] **A launcher: API key setup wizard, Home, Roblox publishing.**
  (The key wizard is gone since v0.3.5: first run signs in with Roblox
  instead, see Platform.) A
  bare `rbxstudio` opens the wizard on first launch (no key stored) and
  Home after that; `rbxstudio <file>` still opens the editor directly.
  - **Setup wizard**: walks the Creator Dashboard's real steps (deep
    link to its API Keys tab, a three-slide walk-through, the settings to
    use, with restricting by experience and IP/expiration recommended),
    then checks the pasted key against `api-keys/v1/introspect` and lists
    every permission it holds or lacks. Three are required,
    `universe-places:write`, `legacy-asset:manage`,
    `user.inventory-item:read`: and 22 are optional, each switching on
    one feature (`rbx_cloud::scopes`; `rbxcloud check` prints the same
    list). The key form cannot be prefilled from a link: the Dashboard
    reads nothing but `?activeTab=`.
  - **Key storage**: the OS credential store (Keychain, Credential
    Manager, Secret Service) through GPUI's credentials API, never a
    plaintext file; an old `api_key` file is moved in and deleted once
    the store reads it back. It is encrypted at rest; a program already
    running as the same user can still ask the store for it, which is
    why the wizard pushes IP restriction and expiry.
  - **Home**: New (Baseplate, Open a file), Recent (last 20, with the
    Roblox place each file came from), My Games (personal and group
    experiences with their icons). Private experiences come from the
    Inventory API's `CREATED_PLACE` listing, Open Cloud has no "list my
    universes" endpoint, and the Dashboard's own one is cookie-only,
    and any single one can be added by its place ID or link. Opening a
    game downloads it into a local copy without overwriting an existing
    one unasked. Shared with me lists the experiences other creators
    gave the signed-in account access to, from the universes search
    Studio's start page uses (`apis.roblox.com/universes/v1/search`,
    cookie only) with `creatorType=Team`, as the Creator Hub asks for
    its Shared experiences, with edit or play-only access from
    `develop.roblox.com/v1/universes/multiget/permissions`; a shared
    game downloads through the sign-in and offers Team Create when it's
    on. Every list switches between the grid of cards and list rows
    (owner, visibility, last edited), remembered across launches.
  - **Roblox publishing**: the stored key's status and permissions,
    Check again, Replace key, Remove key.
- [x] **Throttled render loop while the window is unfocused.** Losing OS
  focus (`gpui`'s window activation) caps the viewport's render thread,
  not just the UI thread's own poll rate, to a user-chosen preset, 25 or
  30 fps (`pacing::UnfocusedFps`, next to the quality dropdown in the
  Viewport dock); the first focus or input event
  (`pacing::FocusPacing::mark_input`) restores the full display rate
  immediately, ahead of whatever window-activation event may still be in
  flight, so nothing feels sluggish coming back. Persisted the same way
  the quality level and projection mode already are.

- [x] **Colour-coded Explorer folders**: a `Folder` can carry a colour tag,
  edited through a synthetic "Explorer Colour" row the Properties panel
  adds only for a `Folder` (reusing the same `EditKind::Color` widget and
  `Name`-row precedent `properties.rs`/`properties/edit.rs` already had).
  Shown two ways on its Explorer row: the row's own icon is recolored to
  the tag (`class_icons::tint` flattens the already-rasterized bitmap to
  the tag colour, keeping each pixel's alpha, and `explorer::items` caches
  one tinted bitmap per colour per rebuild rather than per instance), and
  its hover/selected background and selection outline use the tag colour
  too, faded, instead of the theme's default blue (`shell/rows.rs` paints
  a tagged row's own chrome, bypassing the vendored `ListItem`'s hardcoded
  hover/selected colours, it has no per-instance override for either).
  Kept entirely out of the saved place file, per this bullet's own
  reasoning: a local, per-place store (`folder_colors.rs`, keyed by the
  place's file path and the folder's Explorer path) rather than an
  invented `Folder` property a real Studio session would trip over.
  `Folder`-only, not "any instance", the hedge in this bullet's original
  wording, deliberately not chased. **Known limitation**: keyed by
  Explorer path rather than a stable id (a `Ref` regenerates on every
  load), so renaming or moving a tagged folder orphans its tag; a
  load-time prune keeps orphaned entries from accumulating forever, but
  does not carry the tag across the rename (see the `ponytail:` comment in
  `folder_colors.rs`).
- [x] The ribbon's Part insert menu inserts the shape it names. Block,
  Sphere and Cylinder all insert a `Part` and now write its `shape`
  property (`Enum.PartType`) instead of leaving all three to resolve as
  `ShapeKind::Box`; Wedge and Corner Wedge already passed their own
  classes but now get the same size/colour/material defaults as any
  other new part, since `insert_instance`'s defaults gate widened from
  the literal class `"Part"` to any `BasePart` subclass. One test per
  menu item asserts both the inserted instance's class and its resolved
  `ShapeKind`.
- [x] No dead ribbon tiles: every tile either does what Studio's does or
  isn't drawn. Team Test (dropped from Studio's new ribbon, and native
  Team Create is off) and the UI tab's Anchor/Align/Auto Scale (never on
  Studio's UI tab) are gone; the UI tab has Studio's Style Editor tile and
  the UI insert menu's AdGui inserts one.
- [x] A scriptable command line for `rbxstudio` itself (`cli.rs`):
  `--select <target>[,<target>...]` selects instances once the place is
  open, a target being either an Explorer path anchored at a root
  (`Workspace.Model.Part`) or a bare name, which matches the first
  instance called that anywhere, `--run <script.luau>` runs a file
  against the place exactly as pasting it into the Command Bar would,
  `--verbose` narrates startup on stdout, and `--help` prints the lot.
  Enough to drive a GUI session from a CI job or a wrapper script without
  a human clicking through the Explorer first. The two older
  `RBX_STUDIO_SELECT`/`RBX_STUDIO_RUN` variables still work unchanged,
  they're how the rest of the screenshot aids are spelled, and a flag
  wins over its variable when both are set. Deliberately not matched from
  real Studio's own CLI: `--placeId`/`--universeId`/`--task`, which are
  tied to Roblox's published-place identifiers rather than to a local
  file, per this bullet's own reasoning when it was planned.
- [x] `NumberSequence`/`ColorSequence`: a real curve/gradient editor
  widget (keypoints along a timeline, draggable), not just the read-only
  text these used to fall back to. The row itself draws the sequence, a
  gradient ramp or the curve, and clicking it opens a graph in a second
  window of the editor's own (`crate::sequence_window`): fixed-size,
  floating above the main window, and wearing the editor's own title bar
  (`shell::chrome::panel_topbar`) rather than the platform's.
  Keypoints drag in both axes, a click on empty plot inserts one on the
  curve it split, a `NumberSequence`'s envelope band has its own draggable
  handle, and a `ColorSequence`'s stops are markers under the ramp with the
  panel's existing colour picker behind the swatch. The value axis fits
  itself rather than asking for Studio's "Max Size" number, and dragging a
  keypoint out through the top of the plot is what raises it. Roblox's own
  constructor rules are enforced (2–20 keypoints, non-descending time,
  first at 0 and last at 1), which matters because the renderer's
  `eval_number`/`eval_color` walk the list assuming exactly that.
  **The window keeps no copy of the value**: it rebuilds from the DOM every
  frame and commits through the same textual path a typed row takes, so an
  undo, a Command Bar script or any other write shows up in the graph
  immediately, the viewport repaints on every drag step, and a whole drag
  is still one undo entry.
- [x] `NumberSequence`/`ColorSequence` attributes are creatable. Both are
  in the Attributes section's type picker now, and their values edit
  through the graph above, the same per-type widget an ordinary property
  of that type gets, never a second set of editors. `rbx_dom::attributes`
  already read and wrote both; the gap was entirely on the editor's side.

- [x] **UI Editor: a dedicated UI-editing mode for `StarterGui`.** The
  Style Editor document is the **UI Editor** now, with two sub-tabs on the
  dock-tab pill: the new canvas (the default) and the style-sheet editor
  as it was (**Stylesheet**; View ⟩ Style Editor still lands there). The
  3D viewport never edits a GUI and is off screen while the canvas is up.
  - **The canvas draws one GUI alone**: the `ScreenGui`, `BillboardGui`
    or `SurfaceGui` the selection is in, enabled or not, on a part or not,
    through the viewport's own GUI layout and painter on the same render
    thread, over a flat backdrop with no scene pass. A `ScreenGui` is laid
    out at a simulated resolution: six device presets (desktop, laptop,
    tablet, phone landscape/portrait, small phone), a typed width×height,
    and a portrait ⇄ landscape turn; a `BillboardGui`/`SurfaceGui` at its
    own canvas size, the one its part gives it in the world. Pan with the
    wheel or the middle button, zoom with Ctrl+wheel or the toolbar, fit
    on demand.
  - **The Explorer lists only the UI** while the canvas is up, every
    `ScreenGui`/`BillboardGui`/`SurfaceGui` as a root with its subtree,
    and the Properties, Output and Viewport docks are left out of the
    layout for the room, at render time only: leaving the canvas shows
    exactly what was there. A Figma-style **design panel** stands in for
    Properties: Position (align to the parent, X/Y, an anchor grid that
    keeps the element where it is, rotation and a quarter turn), Layout
    (W/H with an aspect lock, auto layout flow, none, column, row, grid,
    with gap, padding and alignment, clip content), Appearance (show/hide,
    opacity, corner radius, all corners or each one), Fill (swatch, hex,
    opacity, a gradient), Stroke and Constraints (aspect, size and text
    size limits, scale). Every number's label scrubs, each edit is one
    undo step, and a value that lives on a modifier makes the `UICorner`,
    `UIStroke`, `UIPadding` or layout it needs on its first edit. Text,
    image, input, scrolling and the rest keep the Properties panel's own
    rows beneath.
  - **Figma-like editing**, all through the shared selection and the one
    undo history (each gesture one entry, written through the Properties
    panel's own commit): click and marquee select, drag to move, eight
    handles to resize and a knob to rotate, one element or the whole
    selection, carried as one by a frame round it (Shift keeps the aspect,
    and snaps a turn to 15°), smart alignment guides against siblings, the
    parent and its padded box (Ctrl lets go of them), Alt for the distances
    to what the pointer is over, arrow nudging (Shift for 10 px), Delete,
    align left/centre/right/top/middle/bottom through the Align tool's own
    geometry, distribute evenly, and Ctrl+G into a `Frame` fitted round the
    selection that keeps each value's scale or offset. Every write honours
    the layout the renderer reports rather than a bare parent: the
    parent's `UIPadding`, the element's `UIScale`, an aspect constraint
    (kept through a resize), `SizeConstraint`, and a turned parent.
  - **A floating insert bar** arms a drawing tool (F frame, T text, B
    button, X text box, L image, G image button; V or Escape to put it
    down): drag the element out where it goes, or click for its own size,
    and it lands in the container under the pointer. Its `+` inserts a
    `ScreenGui`, layout or modifier through the Explorer's own insert, and
    an **Offset/Scale switch** picks which half of every `UDim` the canvas
    writes, moves, resizes, nudges, aligns, anchors and new elements alike.
  - **On the canvas, as in Sketch:** a W × H pill under the selection;
    corner radius handles (Alt for one corner); an auto layout's container,
    numbered children and gap and padding bands, each dragged to resize;
    a list or grid child dragged to a new place in it; double-click to
    type into a text element; the Explorer's menu on right-click (Group in
    a Frame, and Ungroup, which lets a `Frame` go where its children
    stand); `[` / `]` for paint order (Shift for all the way); 0 to
    fit and 1 to zoom to the selection; Space to pan; Shift to hold a
    move to one axis, draw a square; Alt to resize about the centre.
  - **The 3D view emulates the same screen.** The Viewport dock's Screen
    setting is the canvas's resolution: the scene letterboxes to the
    device's shape and the `ScreenGui` overlay is laid out at its size and
    drawn scaled into the frame, from startup; "Viewport size" turns it
    off.
  - **Make responsive** folds every `Position`/`Size` offset of the
    selection (or the whole screen) into its scale at the current
    resolution, against the parent's padded box, a `Size` along the axes
    its `SizeConstraint` names, and gives each pixel-sized box that no
    aspect constraint already shapes a `UIAspectRatioConstraint` at its
    shape, as one undo step.
- [x] **`ViewportFrame` authoring in the UI Editor.** Setting one up in
  real Studio means creating and parenting the `Camera` by hand, typing or
  scripting its `CFrame`, cloning the model under the frame, and redoing
  that with no live preview for every adjustment. Here a `ViewportFrame`
  selected on the canvas opens a sheet over the canvas (**Edit viewport** in
  the toolbar, or a double-click) that draws the frame's contents through
  the viewer's own `ViewportFrame` bake (`Headless::render_viewport_frame`)
  at the frame's aspect, over its own background:
  - **A camera written straight to the frame.** Right-drag, WASD and the
    wheel fly it with the 3D view's own controls (`rbx_viewer::Flight`); a
    left drag orbits the contents or pans. The pose goes to the frame's
    `CurrentCamera`, which is created and wired on the first move if the
    frame has none, and to its hidden `CameraCFrame`/`CameraFieldOfView`,
    which is what a saved place keeps (`CurrentCamera` itself does not
    save). A whole flight is one undo step, camera creation included.
  - **Framing**: Fit contents (F) keeps the view direction and backs off
    until everything is on the stage, Reset camera (Home) returns to a
    three-quarter view, and Top view (T) looks straight down. The field of
    view is a field.
  - **Insert from Workspace**: a searchable list of the `Workspace`'s
    `Model`s and `BasePart`s clones one into the frame (a frame not yet
    looked through gets a camera on it in the same step); the Contents list
    removes one again.
  - **Lighting and image**: `Ambient`, `LightColor`, `LightDirection`,
    `ImageColor3` and `ImageTransparency` as the design panel's own fields,
    with the picture following live, the viewer now re-plans a frame's
    tree when anything inside it changes, which it did not before.
- [x] **Upgraded UI gradients** (Creator Roadmap, Late 2026). Checked
  against API dump version-4f087c32742644ab on 2026-10-19: `UIGradient.Type`
  (`Enum.GradientType`: `Linear`, `Radial`, `Conical`, `Elliptical`),
  `TileMode` (`Enum.GradientTileMode`: `Clamp`, `Repeat`, `Mirror`) and
  `Scale` are there, serialized, and tagged `NotBrowsable`, so Studio's own
  Properties window hides them. The names the renderer already read were
  right. `Elliptical`, which the dump added, is now drawn: radii of half the
  box's width and height times `Scale`, turned by `Rotation`, as the docs
  say. The design panel's Fill section shows a gradient's type and tile mode
  as icon toggles and its `Scale` as a field, written through the normal
  DOM edit and undo path, one undo step per edit and one per scrub.
  Defaults (`Linear`, `Clamp`, 1) were read off a fresh `UIGradient` in
  Studio. Studio 0.743 itself still draws all four types as `Linear` and
  ignores `TileMode` and `Scale` (same file opened in both on 2026-10-21),
  so the docs are what this follows until Roblox turns it on.
  ![Linear, Radial, Elliptical at 30°, Conical, Elliptical mirrored at scale 0.4, Radial repeated at 0.3](docs/screenshots/creator-roadmap/ui-gradient-types.png)
  ![The design panel's Fill section with an elliptical gradient set to Mirror at scale 0.4](docs/screenshots/creator-roadmap/ui-editor-gradient-mirror.png)
- [x] **Emissive `SurfaceAppearance`** (Creator Roadmap, Late 2026: emissive
  textures on UGC avatars, clothing and accessories). `EmissiveMaskContent`,
  `EmissiveStrength` and `EmissiveTint` are in API dump version-4f087c32742644ab; Studio's
  defaults are 1, white and no mask. The renderer samples the mask beside
  the four PBR maps, and bloom carries the glow. Checked on 2026-10-21
  against Studio with a free creator-store model ("Pumpkins with emissive
  textures", 88988847004674), which also showed that `Color` tints the
  colour map only: where an `Overlay` map is clear the part's own colour
  shows untinted, and so does the glow it lights.
- [x] **Effects (drop shadows) in the UI Editor's design panel.** Figma's
  Effects section, and Sketch's, is a drop shadow per element, which Roblox
  now does with `UIShadow`. The embedded API dump is Roblox's current one
  (with rbx-dom's class defaults beside it), so `UIShadow` reads, edits and
  saves in both formats. The GUI renderer draws every enabled shadow under
  its parent, lowest `ZIndex` first, in the parent's `UICorner` shape and
  turning with its `Rotation`: `Offset`, `Spread` and `BlurRadius` resolve
  against the parent's size as the docs say, and the blur fades over its
  radius the way a CSS `box-shadow` does, since Roblox documents no falloff.
  The design panel's Effects section lists an element's shadows in that
  order, each a foldable group (colour and opacity, Offset X/Y, Blur, Spread
  X/Y) with an eye to hide it and a `−` to remove it; its `+` adds one with
  the API's defaults, one undo step through the same path as Stroke. `Inset`
  and `Mode = Text`, which the docs list as unsupported, are left as stored.
- [x] **Import from Figma** (`rbx_figma`, `shell/ui_editor/figma.rs`). The
  UI Editor's `+` menu opens a panel that signs in to Figma with OAuth 2 and
  PKCE (client id committed, client secret read at compile time from
  `RBX_FIGMA_CLIENT_SECRET` and never stored in the repo; a build without
  it says to rebuild with it), keeps the tokens in the OS keyring and
  refreshes them, reads a frame link, infers Roblox classes and properties
  from the node JSON, uploads image fills and rendered vector groups as
  decals through `rbx_cloud` once each (cache by `imageRef` and PNG hash),
  and inserts the tree under the open `ScreenGui` as one undo step, with
  uncertain guesses listed for review. Second round: a browser window
  (recent files, paste a link, a lazily loaded node tree with a preview), a
  review step before import, and the rest of the inference (grid layouts,
  rich text, rotation, flex sizing, line height, TextScaled, clipping,
  gradients everywhere, image and pattern fills behind children). Live
  check: FigBloxUI's Shop_Frame matches Figma's render to font
  antialiasing. Open:
  - Other frames of that file still need the same live comparison (Figma
    rate-limited the render endpoint during the first pass: the starter
    plan's high-cost bucket, with a Retry-After of about 4.5 days).
  - No folder browsing: Figma's folder-listing endpoints (and the older
    projects ones) are closed to public OAuth apps, so files are reached
    through recent history or a pasted link.
  - Image crops (`imageTransform`) only leave a note.
  - A solid fill under an image fill is flattened to a render instead of an
    `ImageLabel` with a background colour.
- [x] **Align tool**, matching Studio's real Model-tab tool (checked
  against `studio/align-tool.md` rather than assumed, not the transform
  gizmos under "What's been implemented" → Editor). Aligns the selected
  objects' **Min**/**Center**/**Max** bounds
  along independently-toggled **X**/**Y**/**Z** axes, in **World** or
  **Local** space, relative to either the **Selection Bounds** (the
  selection's collective bounding box) or the **Active Object** (the last
  -selected object in a multi-selection, which stays fixed while the rest
  align to it), depended on multi-selection existing first, since aligning
  a single object to itself is a no-op; multi-selection is now implemented
  (see "What's been implemented" → Editor), so that dependency is
  satisfied. Self-contained geometry math over whatever's already selected;
  no new dependency. Shipped: Min/Center/Max, X/Y/Z, World/Local, Selection
  Bounds/Active Object, a selected `Model` moving as one rigid body (the
  docs' "keeping the model intact"), and a compact popover on the
  transform toolbar rather than a full dialog.
- [x] **Align's live preview**: the docs' "dynamically previewing the
  point of alignment before confirming". Opening the popover draws a ghost
  box where each object would land, redrawn as the toggles and the
  selection change and cleared when it closes; one box per top-level
  object, a part keeping its own oriented box and a `Model` taking the box
  around everything beneath it (the same two answers the selection outline
  gives). The overlay itself (`renderer::preview`) takes plain world
  matrices and knows nothing about Align, so the next tool that wants one
  adds no pass. `RBX_STUDIO_ALIGN=...,preview` shows it without a click,
  the way that variable already stands in for the popover's own buttons.
- [x] **DOM editing from the Explorer row**: beyond the old plain
  insert/delete:
  - A `+` on the hovered row (`Ctrl+I` from the keyboard) opens a
    searchable class list that inserts straight under that row, without
    going through a menu. A class the parent cannot take is **greyed
    rather than missing**, so the constraint is visible: the rule is
    exactly the two refusals Roblox's own API dump states, `NotCreatable`
    (`Instance.new` refuses the class outright) and `Service` (a singleton
    the `DataModel` owns), since the dump carries no per-class table of
    legal parents to build anything wider on.
  - Right-click context menu on a row: **Cut**, **Copy**, **Duplicate**,
    **Paste Into**, **Rename**, **Insert Object…** (the same picker the
    `+` opens), **Group as Model**, **Ungroup**, **Delete**. Contextual
    the way creator-docs describes, but *greyed* rather than absent, each
    row is enabled by the same guard its own handler returns early on, so
    a service's menu shows the same shape with most of it unavailable.
  - **Rename** in the row itself, from the menu or `F2`, committing
    through the same `WeakDom::set_name` the Properties panel's `Name`
    field uses. A service is refused, the way it already is for a drag.
  - **Cut** is real (`Ctrl+X`, the Edit menu, the ribbon tile), built out
    of Copy and the removal path Delete already had. Deleting a *service*
    is now refused everywhere, rather than letting one keystroke produce a
    place file with no `Workspace`.
  - **Two insertion preferences** real Studio exposes next to the `+`
    icon's search field (`studio/explorer.md`), behind the same `⋯` and
    persisted: **increment names for new instances** (numbered names for
    same-type inserts/pastes/duplicates) and **expand hierarchy when
    selecting** (whether inserting/pasting/viewport-selecting an instance
    auto-expands the Explorer tree to reveal it, or only highlights the
    top-level parent).
- [x] **Copy/paste/duplicate instances** (`Ctrl+C`/`V`/`D`), real now,
  from the keyboard, the Edit menu's Copy/Paste/Paste Into/Duplicate items
  and the ribbon's Copy, Paste and Duplicate tiles (Cut, never part of
  this bullet, landed with the Explorer row editing above). Copy is a deep,
  in-process clipboard (it also puts Studio's JSON on the system one, see
  "Checked 2026-12-11"): descendants come along, a
  `Ref`/`Content::Object` property pointing at something copied along with
  it is remapped to point at the copy instead, `Class.Instance:Clone()`'s
  own documented rule, and the copy is independent of the original. Paste
  always lands in `Workspace`, matching creator-docs' `explorer.md`, never
  wherever the selection is; Duplicate lands beside the original in its own
  existing parent instead, right after it among its siblings. A service can't be copied, pasted or duplicated,
  the same refusal Group/Ungroup already enforce. One undo step per
  operation. `Ctrl+Shift+V` is "Paste Into": the clipboard goes into each
  selected instance instead of `Workspace`, one copy per parent, as
  creator-docs describes for pasting "into multiple parents". A
  non-`Archivable` descendant is left out of the copy the way
  `Instance:Clone()` does (the root itself is always copied, and the copy is
  always `Archivable`). Still open: the right-click **Paste Options** ⟩
  **Paste Into At Original Location** the docs mention.
- [x] **Copy Path, Select Children, Expand All and Collapse All** on the
  Explorer's right-click menu, real Studio's Copy As › Copy Path and
  Hierarchy rows, measured in Studio (2026-11-03) and laid flat like the
  rest of this menu. Copy Path writes each selected instance's Luau path,
  one per line: `game.Workspace.Baseplate`, a service by its name, a name
  that is not an identifier in brackets (`game.Workspace["my part"]`).
  Studio writes a keyword name bare (`game.Workspace.end`), which doesn't
  parse, so keywords get brackets here. Expand All opens the row and
  everything under it; Collapse All closes all of it, so the children come
  back closed next time, as in Studio. Select Children selects the row's
  children. Two DevForum threads asked for collapse all
  ([1](https://devforum.roblox.com/t/ability-to-collapse-all-folds-in-explorer/69318),
  [2](https://devforum.roblox.com/t/collapseexpand-all-on-selected-explorer-objects/78905))
  and one for [copy path](https://devforum.roblox.com/t/ability-to-right-click-copy-path-of-an-instance/2839062).
- [x] **Copy Properties / Paste Properties** on the Explorer's right-click
  menu (`shell::property_clipboard`), which real Studio doesn't have
  ([DevForum request](https://devforum.roblox.com/t/copy-properties-from-object/224274)).
  Copy takes every saved value of the row's instance; Paste writes each one
  the target's class also has (same type, different value) onto every
  selected instance, as one undo step, and says in Output how many it
  wrote. The copied set is app-wide, so Lighting copied in one place pastes
  into another. Never copied: identity (`UniqueId`, `HistoryId`,
  `SourceAssetId`), script code, `CFrame`/`WorldPivotData` (everything
  would stack on the source), `Ref`s, and blobs with editors of their own
  (tags, attributes, union and terrain data). Paste is greyed until
  something copied applies to the selection.
- [x] **Explorer export**: Save / Export rows on the Explorer row's
  right-click menu, named as Studio's own are (`creator-docs`):
  **Save to File…** writes the selection's subtrees as a model file,
  `.rbxm` (or `.rbxmx` when that is the name picked), through the same
  serializers Ctrl+S uses, a service included, so `Lighting` saves with
  its sky and effects; a reference to anything left out of the file is
  written as nil. **Export Selection…** writes a Wavefront `.obj` (what
  Studio's own Export Selection writes, per the `MeshPart` reference), and
  **Export as glTF…** a single self-contained glTF 2.0 file, its buffer
  inline. Both export every part in the selection as the viewport draws
  it, procedural shapes and downloaded `MeshPart`/`SpecialMesh` triangles
  alike, in world space, in studs, and a legacy `UnionOperation` as the
  boolean this project carves from its original parts, and are greyed
  when the selection holds no part. Each part's colour goes along as its
  material (a `.mtl` beside the `.obj`), and a mesh drawn with a
  `TextureID`/`TextureId` image takes it too: a `.png` the `.mtl` maps,
  or a PNG data URI inside the glTF. A `MeshPart` wearing a
  `SurfaceAppearance` takes its four maps (glTF base colour, normal and a
  packed metallic-roughness texture; `map_Kd`/`map_Bump`/`map_Pm`/`map_Pr`
  in the `.mtl`), its `Color` tint and its `AlphaMode` as the viewport
  shades them, an `Overlay` colour map baked over the part's colour since
  neither format can mix one by its alpha. A part whose `Material` has a
  texture pack takes the pack, with UVs projected per face the way the
  viewport tiles it. An image several parts share is written once.
- [x] **Whole-place and fuller Explorer export.** File › **Save to File
  As…** writes the whole place (`.rbxl`, or `.rbxlx` when that is the name
  picked) under a name of the user's choosing and switches the session to
  it, title, Ctrl+S's target, Recent list, as Studio's Save As does
  (DevForum, "Improved Save Experience in Studio!", 2021); File ›
  **Export as glTF…** writes `Workspace`, the root Studio's own
  whole-place glTF export has. Both mesh exports now
  match what the viewport draws where they used to fall short:
  - **Unions.** Unions Studio writes today carry their original parts
    inline in `ChildData2` rather than behind an `AssetId`; they are keyed
    by a digest of that tree and carved with no download (they used to
    draw as boxes in the viewport too). A nested operation pointing at an
    asset of its own is fetched and followed. The boolean no longer fails
    on real unions: Roblox's coordinates carry 2–4e-5 of float noise,
    past the old 1e-5 coplanarity tolerance, so slivers read as leaks; the
    tolerance now matches the weld cell, results are snapped and cleaned,
    parts touching along an edge count as closed, and debris is judged
    against the union's `InitialSize`; a part stored below the 0.05-stud
    minimum of the day it was baked is carved at it when that is what
    `InitialSize` says (marked.rbxl 217 → 467 of 487 carved,
    FindTheCode 89 → 189 of 189, GUI_TEST 80 of 80, testrust 0 → 11 of
    11). A union whose boolean still cannot run exports what the viewport
    draws instead (its baked mesh, or its pieces where it has none), and one with no geometry anywhere
    (`TriangleCount` 0) draws and exports as nothing, as in Studio.
  - **Material packs.** A facet tilted off every axis is baked into an
    atlas of the part's own with the viewport's three-way blend (the same
    weights, fast path and cut-off as `renderer/material.wgsl`, the normal
    map in a tangent frame the export writes out); faces one projection
    covers still tile the pack's own images. A textured mesh whose
    `Material` has a pack bakes the two multiplied, as the viewport
    shades them. A bake is never coarser than the pack's own texels: a
    surface too large for one 2048 page spills onto more, and every
    texture carries a trilinear, repeating sampler. Alike parts share one
    bake.
  - **Neon, Glass, ForceField.** Neon exports as emission at the
    viewport's own 6× (`KHR_materials_emissive_strength`, `Ke` in the
    `.mtl`); Glass as transmission by its `Transparency` with an IOR of
    1.5 (`KHR_materials_transmission`/`_ior`, `Tr`/`Ni`); a ForceField as
    a smooth transmissive shell, clear face-on and, through the viewer's
    own Fresnel, more solid towards its rim, where a sheen in its colour
    lights it (`KHR_materials_sheen`); a ForceField mesh's image becomes
    the pattern it shows at the start of its cycle, glowing and solid.
    Only the `.mtl`, which has no Fresnel, averages the shell over every
    angle.
  - **Studio's own glTF export** (beta, File › Export as glTF, DevForum
    thread 3905928; still a beta behind File › Beta Features, its general
    release listed for Late 2026 in the
    [fall 2026 update](https://devforum.roblox.com/t/creator-roadmap-2026-fall-update/4880208))
    writes one embedded `.gltf`, studs unscaled, Y-up, and keeps the
    instance tree with each instance's class and `Material` in `extras`.
    This export now does the same, nodes per part and per container,
    placed by rotation and translation. It differs on purpose where
    Studio's output is lossy: colour is linear as the specification asks
    (Studio writes sRGB bytes over 255), metalness and roughness are
    written, and the three procedural materials are expressed rather than
    named only.
- [x] Drag-and-drop reparenting in the Explorer tree. Dragging a row
  onto another reparents onto it, the way creator-docs describes
  ("simply drag and drop them onto the new parent"), with a ghost under
  the cursor, the hovered row highlighted only while the drop is legal,
  the new parent expanded and revealed afterwards, and one undo step per
  drag. A drop is refused onto the dragged instance itself, into its own
  subtree, onto the parent it already has, and for a service. Escape
  abandons a drag in flight (`App::stop_active_drag`, from the
  window-level key handler), so nothing drops and no undo step is pushed,
  exercised in the running window, not just compiled. There is no drop
  *between* rows, which Studio does not offer either.
- [x] **Multi-instance drag from any row of the selection.** Pressing a
  row of a multi-selection used to collapse the selection to that row
  before the drag started, so the whole selection only came along when
  grabbed by its anchor row. A plain press on any selected row now leaves
  the selection alone (`shell::reparent`'s row wrapper stops it before the
  tree widget's own row sees it), so a drag from it carries all of it; a
  release that never became a drag still narrows the selection to that
  row, the way a desktop file manager does. A row outside the selection
  still selects on press and drags only itself. Exercised in the running
  window: a three-part selection dragged by its second and its last row
  both landed whole.
- [x] `Rect`, `PhysicalProperties`, `Font`: all three edit now, where all
  three used to be read-only text. `Rect` is four labeled fields; `Font`
  turned out to already be editable before this item was picked up (the
  roadmap text describing it was stale); `PhysicalProperties` was the one
  that needed a shape rather than a field list, being a real enum rather
  than a struct.
  It reuses `EditKind::Optional`: the checkbox-over-an-editor shape
  `OptionalCFrame` already had, because the two read the same way even
  though they mean different things: a `Default` carries no numbers at all
  (the engine derives them from the material), so the five fields appear
  only under a ticked **Custom** box, which is also how Studio presents it.
  That is why the checkbox now carries its own caption instead of the one
  fixed "Has value" wording. Unticking returns the value to `Default`
  rather than zeroing the numbers, and the fields under an unticked box are
  seeded from Roblox's `Plastic` defaults (`0.7 / 0.3 / 0.5 / 1 / 1`) so
  ticking it never commits a row of zeroes.
- [x] Attributes editor (custom `Instance` attributes, distinct from
  built-in properties), a real, commonly-used modern Studio feature, not
  currently scoped anywhere. The Properties panel now has a dedicated
  Attributes section (below the reflected categories, matching where real
  Studio puts it): attributes are listed, added (name + a type picker),
  renamed, removed, and their values edited through the exact same
  per-type widgets an ordinary property of that type gets, a `Bool`
  becomes the panel's checkbox, a `Vector3` becomes three number fields,
  and so on, never a second set of editors. Name validation follows
  `Instance:SetAttribute`'s documented rules (alphanumeric plus
  `.`/`-`/`/`/`_`, ≤100 characters, no `RBX` prefix). `CFrame` is a
  creatable type now: `rbx_dom::attributes` reads and writes type `0x14` (a
  position and either a one-byte axis-aligned rotation id or nine raw
  floats), checked byte for byte against the two examples in `rojo-rbx/
  rbx-dom`'s attribute format documentation, and, since a blob is packed
  end to end, an instance whose attributes held a `CFrame` no longer loses
  every attribute stored after it.
- [x] **Native Argon integration, not Rojo, live sync.** Argon
  (`argon-rbx/argon`, Apache-2.0, open source) is the preferred target, and
  its live two-way sync protocol, previously undocumented, turned out to
  be readable straight from its own Studio plugin source
  (`argon-rbx/argon-roblox`, also Apache-2.0): HTTP+MsgPack against
  `argon serve`, long-polled. `crate::argon_client` implements it (the
  wire format, the background thread, the `WeakDom` apply/write-back path
  in `shell::argon_sync`), verified end to end against a real `argon serve`
  session. `ExecuteCode` (server-sent Luau) is decoded and always
  discarded, see that module's doc comment. Still open, and genuinely
  separate from the sync protocol: **file-tree ↔ DOM import/export and
  `sourcemap.json` generation**: reading/writing a project's
  `*.project.json`/`default.project.json` tree directly (for `luau-lsp`,
  and for opening an Argon project without a running server) is unrelated
  work against the same file-format Rojo also uses, not yet started.
- [x] **Native Script Sync, Studio's own (not Argon/Rojo).** The built-in
  feature from <https://create.roblox.com/docs/scripting/sync>: right-click a
  folder or script container in the Explorer → Sync with Directory, and the
  subtree is written out under Studio's suffix convention (`.luau` =
  ModuleScript, `.server`/`.client`/`.legacy`/`.plugin.luau` = Script with
  that RunContext, `.local.luau` = LocalScript, `init.*.luau` for a
  script-with-children, directories = Folders). Two-way and live from then on
  over a `notify` watcher and the same `push_history`/`reflect_changes` DOM
  path Argon uses: editor edits write the file, file edits update the script,
  creates/renames/deletes follow on both sides. Start-time differences resolve
  Keep Studio (default) or Keep Disk; a mid-flight same-script clash is
  last-writer-wins with an Output note. No project file, just the directory.
  `shell::script_sync`, verified end to end on a real editor window.
- [x] **Improve Argon's Diff window to look like GitHub's.** The review
  prompt's Diff window (`shell::argon_diff_window`) now lists the batch
  under Additions / Updates / Removals with an added container's subtree
  beneath it, and shows the selected change on the right: properties
  before and after as chips, a script's `Source` as a unified diff (a
  Myers line diff in `argon_diff_window::diff`, hunks with three lines of
  context, expandable, +/− gutter markers, red/green rows, syntax colours
  from the active theme, cut off at Diff Lines Limit), and what an added
  or removed container holds. Resizable; under 760 px the list becomes a
  picker bar. Split view is not offered.
- [x] **Wally package manager, built in.** Wally (`UpliftGames/wally`,
  MPL-2.0) is the de facto Luau/Roblox package manager. The Wally dock
  (`shell::scripting_tools`, Script Editor tab only) now searches the real
  `api.wally.run` registry as you type, and installing a result resolves
  its *whole* dependency graph, a BFS matching Wally's own resolver shape
  (`crate::wally_client::resolve`), reusing an already-activated version
  when one satisfies a new requirement, erroring cleanly on an
  unsatisfiable one (a real stale dependency, `sleitnick/knit`'s
  `sleitnick/comm@^0.3`, is this codebase's own test fixture for that
  path), then installs every resolved package into the DOM in the same
  on-disk shape real `wally install` produces: each package's content
  under `Packages/_Index/<scope>_<name>@<version>/<name>`, one alias
  `ModuleScript` per dependency edge beside it, and a top-level
  `Packages/<name>` alias for the package actually picked (`crate::
  shell::wally_sync`). One `WeakDom` insertion path serves both roles Wally
  itself splits: with a connected Argon session it reaches disk for free
  through the write-back sync above; without one, it's native. Two known
  gaps: version discovery is `package-search` filtered client-side, not a
  cloned registry index, so a non-default registry isn't supported; and
  there's no `wally.lock`, so two separate installs can pick different
  compatible versions of a shared dependency.
- [x] **Wally "Recently published" list.** The Discover page lists the six
  newest publishes under the Featured cards. The registry backend has no
  route for it, but every publish is a `Publish scope/name@version` commit
  on the public `UpliftGames/wally-index` repo, so the newest commits
  (GitHub API) give the packages and `package-metadata` fills each card.
  A failure leaves the section out.
- [x] **Icon and theme packs, the editor's look stops being hardcoded.**
  The Explorer's class icons are now this project's own icon kit rather than
  Roblox's downloaded sheet (see "What's been implemented" above). Both
  variants, `assets/icons/default/dark` and `.../light`, are now embedded
  at compile time, and an **editor setting for dark/light icons**, a
  "Light Icons" checkbox in the Explorer panel's own overflow menu, next to
  "Show all services", picks between them at runtime, dark by default,
  without a rebuild, persisted the same way `settings.rs`'s existing
  quality/service-visibility settings are.
  - **Installable icon packs** (`packs.rs`, `class_icons.rs`): a folder of
    SVGs under `icon_packs/<name>/` in the config directory, named by
    `ClassName` (`Part.svg`) or by the kit's tile slug
    (`humanoid-description.svg`, reaching every class that shares the
    tile), layered *over* the built-in kit, a pack of three icons is a
    pack, whatever it leaves out is still the kit's and then Lucide's. The
    Explorer's overflow menu lists what is installed and the choice
    persists in `appearance.json`. A drawing is scaled from its own size,
    not assumed 16x16, and one that will not parse falls through to the kit.
  - **Installable themes**: a toolkit `ThemeSet` JSON file under
    `themes/<name>.json`, named by `appearance.json`'s `theme`; its first
    dark theme (under a name the registry does not already hold, it
    ignores a duplicate) replaces the built-in at startup. Names read from
    `appearance.json` are refused unless they are one plain path segment.
- [x] **A theme that reaches the whole editor** (`theme.rs`, `THEMES.md`).
  A theme is a folder under `themes/<id>/` with a required `manifest.json`
  (name, author, description, version, preview image) and optional
  `theme.json`, `widgets.json` and `icons/`. `tokens.rs` reads every colour
  and size from the active theme, so the palette, the spacing and the type
  scale are data now. The editor's own look is the built-in **Default**
  theme (`assets/themes/default`, author @chteau), which holds every token,
  can't be uninstalled or shadowed, and renders pixel-identical to the
  compiled-in values it replaced (verified with a 0-pixel screenshot diff).
  Other themes are layered over it: a colour can reference another
  (`@check_on/0.12`), and anything a theme leaves out, icons included, is
  Default's. Themes can also make the window transparent or blurred, add a
  hover glow to every hover state the chrome draws, and put a background
  image behind or over the chrome. A theme applies live when
  `appearance.json` names another one or its own files are saved. A
  widgets-only `themes/<name>.json` from before still loads. An installer
  that downloads a theme from a GitHub repository link, validates it and
  swaps it in atomically is reachable from Settings › Appearance ›
  Theme (Install from GitHub).
- [x] **Light and High contrast, built in beside Default**
  (`assets/themes/{light,high-contrast}`, Studio Settings › Appearance ›
  Theme). Both are ordinary themes layered over Default, only the
  colours they change, embedded in the binary under ids no installed
  theme can shadow or remove. A `theme.json` now declares its `mode`
  (`dark` by default): a light theme gets the toolkit's light widgets, a
  light syntax palette, and the class icons' light variant when switched
  to (the Explorer's menu can still change it). High contrast is pure
  black with white text and solid borders and is asserted at 7:1 for every
  label, primary and secondary, on every surface, hover and selection it
  can land on, 4.5:1 for placeholders, the accent and status colours
  (WCAG 1.4.6, AAA); Light is asserted at 4.5:1 for the same labels
  (1.4.3), and both keep 3:1 for focus rings, toggle edges and tool
  colours. The accent guard's fix now darkens a colour on a light theme,
  where lightening never passes. Nothing in the chrome assumes a dark
  ground any more: launcher and account screens read tokens
  (`wash_faint`, `veil`, `avatar`, `avatar_on_accent`, `slide_backdrop`),
  the accent presets are offered at the guard's fix for the active theme
  with the theme's own accent standing in for the nearest one (so Light's
  reads as a preset, not Custom), a GitHub repository named `light` or
  `high-contrast` installs under `<owner>-<repo>` like one named
  `default`, and the Appearance cards draw each theme's mini window from
  that theme's own palette rather than copied hex values. The colours
  still written as literals are deliberate, because none of them sits on
  the chrome's ground: the key wizard's slides are screenshots of
  Roblox's own Creator Dashboard, drop shadows are black on any ground,
  the colour picker's thumb is a white ring with a dark halo over a
  gradient that is the colour data itself, the Baseplate thumbnail
  pictures the scene. The viewport's overlays, which sit on the 3D view,
  are `viewport_*` tokens since the item below.
- [x] **Roblox Studio Dark, Studio's own palette built in beside Default**
  (`assets/themes/roblox-studio-dark`, Studio Settings › Appearance ›
  Theme). A fourth built-in, reserved and layered over Default like the
  others, whose every surface, text and accent is the exact RGB that
  Studio 0.748 returns from the documented
  `Settings().Studio.Theme:GetColor(StudioStyleGuideColor, Modifier)` API
  in dark mode: MainBackground #191A1F on every panel and the menu bar,
  InputFieldBackground #282931 in fields, Titlebar #202227 for borders,
  MainText #BCBEC8, DimmedText #6A6F81, the #335FFF accent, and the full
  Script* syntax set in the code editor. 130 `StudioStyleGuideColor`
  items across all five modifiers were read straight from the Command Bar
  (no binary touched) and the numbers are pinned by a test so a Studio
  change is caught.
- [x] **The Studio look: Roblox Studio Light, Studio's sizes and a colour
  icon set** (`assets/themes/roblox-studio-light`, `assets/icons/ribbon`).
  Roblox Studio Light is Studio 0.749's light palette read the same way as
  Dark. Both Studio themes carry Studio's measured metrics as theme size
  tokens (ribbon icon and button, the ribbon's 59px with Studio's strip
  padding, tile padding and icon to label gap, tab plate size, gap and
  weight, menu bar,
  panel title bar, row and field heights, Explorer indent, corner radius),
  with Default's values as the defaults so no other theme moves, and turn
  on this project's own full-colour ribbon and toolbar icons (109 SVGs,
  rasterized with resvg like the class icons). Settings › Appearance ›
  Icon style picks outline or colour for any theme. Rows and fields keep
  the 24px pointer floor where Studio's are 20px.
- [x] **Choosing, installing and styling themes from inside the editor**
  (Settings › Appearance › Theme, `theme/github.rs`, `THEMES.md`). The
  cards above the dropdown list every theme, not just the three built-in
  ones: the built-ins draw their mini window from their own palette, an
  installed theme shows its manifest's preview image with its author and
  version, more than three wrap onto new rows, and a click switches to
  it. Install from GitHub streams the archive and shows the download's
  progress on its button (a percentage when GitHub sends the archive's
  size, the megabytes so far when it doesn't). A `theme.json` can name
  the interface's and the code's families (`"fonts": {"ui", "mono",
  "files"}`) and ship the TTF/OTF files for them, which are registered
  before the families are named; a family that isn't found falls back to
  Manrope and JetBrains Mono, and every element that named a family
  reads the active one. The 3D view's overlays are colour tokens too
  (`viewport_selection`, `viewport_hover`, `viewport_preview`, the joint
  markers, dragger guides, terrain brush, Animation Editor grid and
  skeleton, orientation sphere, camera-speed badge and distance
  readouts), with Default's values equal to the old literals. The
  renderer's selection, hover and preview colours are WGSL override
  constants now, so a theme switch rebuilds those three pipelines and
  the outline cue follows the same colours.
- [x] **"Sober but alive" restyle of the gpui-kit layer (PR #87).** The
  chrome now follows the redesign reference (`gpui-ref/`, kept out of the
  repo) token for token: a three-tone surface ramp (`#0A0A0B` / `#121213` /
  `#191A1C`), three solid text tones, 6%/11% white hairlines, one accent
  (`#6C7FDB`) spent only on active/selected state, a small radius scale
  (3–8px), Manrope/JetBrains Mono, and the reference's 10–13px type sizes.
  Layout, icons, logo and behaviour are the app's own and unchanged, apart
  from the Output dock now spanning the full width under both side docks
  and the 3D view no longer letterboxed to the UI Editor's screen by
  default. Follow-ups still open:
  - [x] Explorer rows at the reference's 9px chevron slot and 20px indent,
    the hierarchy guides and connectors moved to match.
  - [x] Property controls at the reference's full 130px, with the side
    docks 14px wider by default (314px) so the name column keeps every
    pixel it had.
- [x] **Soften the editor's visual theme, calmer and lower-contrast,
  closer to real Studio but gentler.** Today's panels are high-contrast
  flat blocks: near-pure black/white backgrounds, hard 1px borders, sharp
  rectangular corners, tight padding, saturated colour used everywhere
  rather than reserved for anything in particular. Planned direction,
  taking inspiration (not a straight clone) from a community redesign
  concept's dock/panel layout and surface treatment, credit
  [u/1324764019 on the Roblox DevForum](https://www.roblox.com/users/1324764019/profile),
  [reference screenshot](https://devforum-uploads.s3.dualstack.us-east-2.amazonaws.com/uploads/original/4X/f/0/8/f08fc6d47d3aef25edecb00dd708f13e4f0553c1.png):
  - **Palette**: a muted 6-8 step neutral grey ramp replacing today's
    near-black/near-white panel backgrounds, nothing darker than
    roughly `#1a1a1a`, nothing lighter than roughly `#f0f0f0`.
  - **Panel separation**: hard 1px borders replaced by either a small
    background-luminance step between adjacent panels (2-4%) or a soft,
    low-opacity shadow (<15%) with no visible stroke.
  - **Corner radius**: a consistent small radius (4-6px) on buttons, icon
    containers and panel corners, no sharp rectangles.
  - **Padding**: toolbar buttons and list/tree rows (Explorer, Properties)
    grow roughly 30-50% over today's values to read as less dense.
  - **Accent colour**: saturated colour reserved for the selection
    highlight, the active tab indicator and functional icons; everything
    else desaturated.
  - **Typography**: regular/medium weight by default; bold reserved for
    section headers only.
  - **Dock/panel structure**: review the reference concept's
    floating/grouped-tab dock style and propose which pieces (tab
    grouping, panel grouping, drag handles) fit this project's existing
    dock layout, presented as options to choose from, not a mandated
    rebuild.
  - **Deliverable**: a theme/token file (colours, radii, spacing, font
    weights) the rest of the UI reads from, a concrete first instance of
    the theme format the item above calls for, plus a before/after
    screenshot of one representative panel (the Explorer, or a popup like
    Store/Upgrades) for review before it rolls out app-wide.

  Shipped: a real design-token module
  (`crates/rbx_studio/src/tokens.rs`) every piece of chrome reads from,
  surfaces, state washes, borders, a seven-step text ramp, one radius, the
  frame's measured dimensions and its type scale, with the palette also
  expressed as a `ThemeSet`/`ThemeConfig` JSON
  (`assets/themes/default/widgets.json`) so the toolkit's own widgets follow it
  without a rebuild, and a test that fails the moment the two disagree.

  The palette is not this bullet's original `#1a1a1a`-to-`#f0f0f0` ramp and
  the layout is not the DevForum concept's: partway through, the project's
  own Figma design landed (`RBX-NATIVE`, frame `RbxNative - Studio App`)
  and the editor was rebuilt against **that** instead, measured rather than
  interpreted. It is darker than this bullet asked for and answers the same
  complaints: soft state washes instead of hard borders, a single 3px
  radius, and exactly one saturated colour in the whole UI (the checkbox
  blue, which focus and selection borrow and nothing else may).

  The shell is now: a **title bar this editor draws itself** (client-side
  window decorations, logo, centred title, minimize/maximize/close,
  drag-to-move), the menu strip, **Row A** document tabs, **Row B** the
  ribbon's seven category tabs, **Row C** the ribbon, **Row D** a
  three-column workspace, Properties left, the open document over Output
  in the middle, Explorer right, each dock a tab strip over an inset body.
  Ribbon commands are 42px tiles and 78px stacks; the snap increments are a
  live readout that opens its own editor. Chrome icons are Lucide, the set
  the design is drawn with; the multi-colour `class_icons` kit stays where
  identity matters, in the Explorer. Contrast is asserted rather than
  eyeballed, every meaningful text token clears WCAG AA on every surface
  it can land on, and the disabled step is asserted from both sides.

  A second pass then grounded the whole thing in WCAG 2.1/2.2 and the
  WAI-ARIA APG rather than in taste. The editor is keyboard-operable end to
  end, Tab between regions, arrows within one, the full APG Tree View
  contract in the Explorer, Escape out of any menu, and three genuine
  keyboard traps were found and fixed by driving the window. Focus rings
  appear for keyboard focus only and clear 3:1 on every surface; selection
  and focus are no longer drawn the same way. There is a persisted UI scale
  (Ctrl+= / Ctrl+− / Ctrl+0, 0.5x-2.0x) over every font *and* every box, so
  text reaches 200% without losing layout. Controls are sized to the
  `InputsStyle` frame and clear WCAG's 24x24 target floor, the checkbox was
  10px. Each transform tool has its own pastel plus a border, so its state
  never depends on colour alone. Contrast, target sizes and the toolkit
  theme mirror are all asserted in tests.

  Dock sizes and the Output dock's collapsed state persist, with a Reset
  Layout command beside them, and the View menu carries Reduce Motion (which
  overrides the desktop preference read at startup) and Large Click Targets
  (WCAG 2.5.5's 44px floor in place of 2.5.8's 24px).

  `UX_GUIDELINES.md` §11 lists every deviation from the frame with its
  reason, and §1 states where the editor stands against the reference
  guidance's Stage 1/2/3, failures included.
- [x] **Arrow keys inside the editor's dropdown menus** (`shell::menu`:
  every overflow `⋯`, the ribbon's insert menus, the Argon and Wally
  pickers), per the APG menu pattern: an open menu holds focus, Up/Down
  move a highlight and wrap, Home/End jump to the ends, Enter or Space
  runs the highlighted row like a click, and Escape closes it with focus
  back on the trigger. A menu opened from the keyboard starts on its first
  row. Disabled rows take the highlight but cannot run, as the pattern
  asks. The pointer moves the same highlight. The moves are the roving
  groups' own (`roving::Move`). The Explorer's right-click menu, which
  builds its own rows, works the same way, and Shift+F10 or the Menu key
  opens it on the selected row (at the pointer, where every Explorer popup
  goes); however it closes, focus goes back to where it was.
- [x] **Output window: the half of real Studio's filter/display feature
  set that does not need the sandbox**, checked against `studio/output.md`
  rather than assumed and built against what the Command Bar and app
  warnings already put in the dock today:
  A **Show Timestamp** toggle, in the Output panel's own overflow menu
  next to Explorer's and Viewport's toggles (`Shell::output_show_timestamps`,
  `shell/dock.rs`), prints a per-row timestamp in `HH:MM:SS.SSS`; rows now
  carry a per-kind color and icon in place of the old plain `✕`/`✓`
  marker, `print`/a successful run in the default text color with a
  check icon, `warn` in orange with an alert icon, `error` in red with an
  X icon (`OutputEntry::kind`/`RowKind`, `shell/output.rs`). **Free-text
  search over the log** is shipped too, a box in the Output tab's own
  title bar, beside the level filter, matching case-insensitively against
  both halves of what a row shows (the command and the result) and
  narrowing *within* the level filter rather than replacing it
  (`OutputLog::filtered`). The duplicate-display gap is closed: a Command
  Bar run's outcome used to show twice, once in `command_bar::Feedback`'s
  label and again as the Output dock's permanent row; the label now
  appears only while the dock is collapsed
  (`Feedback::shown_inline`), when it is the one place the result would
  otherwise be lost, which is why a `Ctrl+S` save, which used to report
  through the label alone, now logs a `Save` row too.
- [x] **Output window: the half that needed the sandbox**, checked against
  `studio/output.md`. A **context filter** (All Contexts / Edit / Server /
  Client) sits beside the level filter (`ContextFilter`,
  `shell/output/filter.rs`). Everything said in edit mode is `Edit`, Studio's
  name for it. **Show Context** and **Show Source** in the panel's overflow
  menu hide or show a Play message's Server/Client tag and its `Script:line`.
  `LogService`'s `MessageInfo` (what `TestService:Message` prints) is its
  own blue **Info** kind and filter bucket (`RowKind::Info`,
  `Feedback::Info`) instead of plain output. A table `print`ed from the
  Command Bar is an expandable tree, with keys sorted and cycles cut
  (`rbx_lua::printed`, `shell/output/tables.rs`). **Show Tables Expanded by
  Default**, **Show Memory Address for Expandable Tables** and **Log Mode**
  (plain text, no trees) round out Studio's list. A click flips one table
  against that default. All five toggles persist in settings
  (`OutputDisplay`).
- [x] **Output window: game-printed tables as trees.** A table `print`ed
  (or `warn`ed) by the running game is the same expandable tree as a Command Bar one,
  not a flat `table: 0x…` line. `LogService.MessageOut` only hands the
  probe a string, so Play rewrites the published copy of each game script
  that says `print` or `warn`: a `local print, warn = …wrap(print, warn);` goes in front of its
  first token, on that same line, so line numbers and `--!` directives stay
  put (`rbx_play::print`). The probe's `__rbxnative_print` module walks the
  arguments with the Command Bar's rules (keys sorted, cycles cut, 200
  entries and 8 levels deep) and notes the caller's script and line. The
  probe pairs that record with the `MessageOut` line it causes. As a bonus,
  a game `print` or `warn` now carries its `Script:line` for **Show
  Source**, and a click opens it. Only a call that skips the shadowed
  name (`getfenv().print`) still prints flat.
- [x] **Output window: a User Plugin context.** What a plugin prints,
  warns or errors is filed under its own **User Plugin** bucket in the
  context filter (and no longer under **Edit**), each row named after
  the plugin that said it (see Plugins above).
- [x] **The viewport no longer goes black, with the render thread's stats
  frozen, after a scripted full reload**
  (`RBX_STUDIO_RUN`/`RBX_STUDIO_EDIT`). Fixed by `ab24e6e`, five hours after
  the bug was filed here (`20cfbe6`). The two were never linked, so a later
  pass found it "not reproducible" with nothing to explain it. It was a
  latch, not a stall. The viewport infers that it is on screen from GPUI
  having repainted it, and a landed frame is ordinarily the only thing that
  repaints it. A rebuild stalls the frames for seconds, so a mounted panel
  looked like a tab switched away. It was declared hidden, the render thread
  stopped, and nothing ever repainted it again. `ab24e6e` measured this: 0
  frames against 75/s, and one "declared hidden" with no "visible again".
  Now the tick that would give up requests one repaint first
  (`workspace_view::presence`, with the stalled-reload case among its
  tests). That repaint still lands if the window is hidden or covered: GPUI
  leaves the window dirty and draws it once it is mapped again. Re-checked
  on 2026-09-26 on `marked.rbxl` with a scripted `Sky` insert, which drew on
  both the current build and one with the probe disabled. The editor now
  repaints for other reasons during a reload, such as Output entries, so the
  latch no longer shows on its own. The probe is what keeps it closed when
  nothing else repaints. `patch_parity`'s
  `a_rebuild_leaves_the_renderer_drawing` separately guards the renderer's
  side: a refused patch still draws what a reload draws.

- [x] **Studio Settings** (`File › Studio Settings…`, `Alt+S`), real
  Studio's own `File > Studio Settings` dialog: one window, ten pages
  behind a nav, every preference the editor keeps, each row reading and
  writing through the same setter as the View menu, the Viewport dock,
  the Snap popover, the Explorer's options, the Output panel and the
  Argon dock, so they always agree and `settings.json` has one writer.
  Changed-from-default rows carry a dot and a reset, and "Reset page"
  runs them all. Newly settable: the free camera's **mouse sensitivity,
  flight speed and smoothing** (0.1–4.0×, and 0–1 where 0 is none; the
  viewer's `Headless::set_camera_feel`), and persisted for the first time:
  the snap increments and the Output panel's timestamps. **Appearance**
  adds a user **accent** (seven presets or a custom colour from an SV
  square and hue bar), guarded: it must keep dark button text, links and
  focus rings readable (4.5 / 4.5 / 3:1), a failing colour is offered as
  the nearest lighter one that passes, and a hue near a status colour is
  flagged. The accent and per-tool colours (3:1 on the ribbon) live in
  `appearance.json` and are laid over whichever theme is active, so the
  whole editor recolours at once. **Argon**'s fifteen settings can be
  edited at Global, Game or Place scope, with inherited values and
  overrides shown per row. **Search** (`Ctrl F`) finds any row by label,
  description or `settings.json` key and shows it live. Keyboard shortcuts
  stay a window of their own, as in Studio. Nothing on the screen is
  marked `SOON` any more (see the next two bullets under Editor in
  "What's planned").
- [x] **Discord Rich Presence, switched on from Studio Settings**,
  an rbx-native addition, not Studio parity: real Studio has no built-in
  Discord presence, only third-party plugins and companion apps. A toggle
  in Studio Settings › Account (off by default) shows the open place,
  what's being edited (a script's name, the viewport or the UI Editor) and
  elapsed time on the user's Discord profile; a second toggle hides place
  and script names for anyone working on something unannounced. It talks
  to Discord's local IPC on a background thread, the `discord-ipc-0`
  socket under `$XDG_RUNTIME_DIR` on Linux (Flatpak and Snap paths
  probed too) and the `\\.\pipe\discord-ipc-0` named pipe on Windows,
  with this project's own Discord application id. No Discord running
  means silently nothing, never an error.
- [x] **Explorer search**: the search field above the tree filters it as
  you type, every instance whose name contains the text (ignoring case),
  under the rows that lead to it, which open. Unlike real Studio's, a
  result stays browsable without clearing the search (a real devforum
  request, `view-descendants-of-matching-instances-in-explorer-search`): a
  match keeps all its own children, so it expands in place, and what is
  opened while searching stays open afterwards. The selection survives a
  search that hides its row.
- [x] **Auto-Recovery**, real Studio's own (Studio Settings › Files &
  recovery): while the open place has changes Ctrl+S has not written, a
  copy of it is written in the background every few minutes (1 to 10, four
  by default; on by default). The place is cloned on the UI thread (a short
  hitch on a large place) and serialized off it, through the same
  temp-file-then-rename path as Ctrl+S, so a copy is never left
  half-written. One copy per place in `<config>/recovery`, named after the
  place with a short hash of its canonical path so two `Place.rbxl`s never
  share one; a successful Ctrl+S deletes the copy this session wrote, since
  nothing is left to recover. A copy an earlier session left behind (it
  crashed, or was killed) is moved aside under a timestamped name when its
  place next opens, with a note in Output, so it is never overwritten or
  deleted. Each session holds an OS advisory lock beside its copy (released
  when the process exits or dies), so an earlier session's copy is one no
  process holds; a second editor on a place that is already open writes its
  own copy (`… (recovery <hash>, 2).rbxl`) and never touches the first's;
  any such copy a crashed editor left is moved aside like slot 1's. A
  place opened from the recovery folder itself gets no copies
  and a warning that Ctrl+S saves it there. A copy is a plain place file
  in the place's own format, so, unlike a recovered Studio file, which
  loses its place link, it opens like any other. A failed copy is a
  warning in Output and is tried again. The copies are reached from
  Settings' Open auto-saves or File › Open Auto Saves (Studio's own name;
  Studio files it under File › Advanced, but this menu bar draws no
  submenus), both of which open the folder.
- [x] **Script font size** in Studio Settings › Appearance: the Script
  Editor's text size, 8 to 32 px, multiplied by the UI scale like every
  other size, so the editor now also follows the UI scale, which it did
  not before. It defaults to the toolkit's own 13 px code size, so nothing
  changes for a file without the setting; the editor's rows follow the
  size.
- [x] **The accessibility guidance's Stage 2 and Stage 3**, on top of the
  Stage 1 baseline:
  - **Viewport font size** in Studio Settings › Appearance (8 to 24 px,
    times the UI scale) for the text drawn over the 3D view, readouts,
    guide labels, the measurement box, the orientation indicator, VS
    Code's `editor.fontSize` beside `window.zoomLevel`. The place's own
    BillboardGui and SurfaceGui text stays as authored, as in Studio.
  - **44×44 targets on primary and destructive controls by default**
    (WCAG 2.5.5): Play and Stop, the menu bar's Save, Save to Roblox,
    Publish and Delete rows, the Explorer menu's Delete, and the launcher,
    Settings, picker and sequence editor's primary and destructive buttons.
  - **A command palette** that is also Studio's Quick Open: Ctrl+P finds an
    instance by name or path, Ctrl+Alt+P or a leading `>` finds any
    command, menu items, ribbon commands, tools, and a "Focus" row per
    dock and document, each with its shortcut, recent ones first.
  - **Keyboard focus apart from selection in the Explorer**, after the APG
    tree pattern's multi-select model: Ctrl+Up/Down moves focus, Ctrl+Space
    toggles the focused row, and the focus ring stays legible over any
    Folder tag colour.
- [x] **Default services** in Studio Settings › Explorer & Output: which
  services the Explorer lists while Show all services is off. Each service
  in the grid is ticked when the default view lists it and flips on a
  click; only the differences from Studio's own default are saved
  (`service_overrides`), so a service Studio later starts or stops listing
  still follows Studio unless it was chosen here. The row's reset puts
  Studio's set back. A ticked service lands where Studio lists it, in
  `ReflectionMetadata.xml`'s `ExplorerOrder` (`services::EXPLORER_ORDER`).
- [x] **Named dock layouts** in Studio Settings › Layout (Blender's
  workspaces): the current arrangement saved under a name, every edge's
  docks, tabs and size, and which panels float or are shut, and switched
  back to with a click, through the same `Layout::restore` a launch uses,
  so a floating panel gets its window back. The one matching the docks is
  marked Active; saving under a used name replaces it, and each has a
  delete. Kept in `settings.json` as `named_layouts`.
- [x] **Top bar laid out like Studio 0.748**: the ribbon's tabs, groups,
  button order and labels match current Studio (measured in Studio, tab by
  tab), in this editor's own look. Studio commands land where Studio puts
  them (Align and the Effect inserts on Model, Import on Home, Format and
  Command on Script, Character/Setup/UGC Validation/Clip Editor on Avatar),
  this editor's own commands sit beside their nearest neighbour, and Studio
  commands it doesn't have aren't drawn. The menu bar is Studio's File /
  Edit / View / Plugins / Test / Window / Help, with every dock in Window.
  A layout switcher at the right of the tab row switches named layouts,
  saves the current one as new and opens Settings › Layout to manage them.
- [x] **Movable ribbon and custom toolbars** (`shell::bars`): the ribbon
  docks top, bottom, left or right, or floats, by dragging its grip onto a
  drop target, from its right-click menu or from View › Ribbon. On a side
  the tabs become a grid and each group's buttons wrap in a scrolling
  column. Toolbars of your own hold any command palette command (Add to
  Toolbar on a ribbon button's right-click, or View › Toolbars ›
  Customize Toolbars to add, reorder, rename and delete), dock to any edge
  or float, and show each command's icon, greyed state and shortcut. Both
  are saved with the dock layout, so a named layout keeps its own.
- [x] **Renderer calibration** in Studio Settings › Viewport › Advanced:
  `SUN_BASE`, `ATMOSPHERE_DENSITY_SCALE` and `PLASTIC_SPEC_STRENGTH` are
  settings (`rbx_viewer::Calibration`, defaulting to the tuned values and
  kept within ten times them either way), for a place lit unlike the
  captures they were tuned against. The two that were WGSL constants are
  read from a `calibration` row on the lighting uniform; `SUN_BASE` scales
  the sun and fill lamps by its ratio to the tuned base. The default renders
  pixel-identical to before; `ViewportFrame`s keep the tuned set, since
  they are lit by their own properties.
- [x] **Quality bands** in Studio Settings › Viewport › Advanced, beside
  the three calibration constants: the highest level each of the first
  seven of the eight quality bands covers (tuned `2 4 6 7 8 9 15`; the
  eighth always runs to 21) is a setting, `Calibration::quality_bands`,
  kept in `settings.json` and checked with `rbx_viewer::valid_band_ends`
  (strictly ascending, 1–20; anything else loads as the tuned ends). What
  each band turns on stays in `quality/table.rs`. With it, the old
  "user settings file" bullet is done: service visibility, the default
  quality level, the camera's movement easing (Smoothing) and the renderer
  calibration all persist and have a row; only Play's test-copy name waits,
  on Play.
- [x] Script debugging in the Edit context, over Luau's own debug hooks,
  reached through `mlua`'s FFI in `rbx_lua::debugger`. Breakpoints are
  Luau's native `LOP_BREAK` patches, the per-instruction `debugstep`
  callback runs only while stepping or on a breakpoint line, and Stop is
  checked in the `interrupt` callback, so a free-running debug run costs
  about 1.5× a plain one. Each iteration of a one-line loop is its own
  pass, told apart by statement coverage. The Script Editor's Debug button
  (F5) runs the open script against the place on a worker thread, so a
  paused script blocks only itself. Studio's feature set per
  `studio/debugging.md`: **standard**, **conditional** (breaks only when
  its expression is true), **logpoint** (logs to Output without pausing)
  and **temporary** (removes itself when the run ends) breakpoints, set
  by clicking the gutter, right-clicking it for the menu, or F9, moved
  with the lines they are on as the script is edited, and edited in an
  Edit Breakpoint popup (Condition, Log Message, Continue
  Execution, Remove Breakpoint on Hit, Enabled). Disabled breakpoints show
  hollow. Resume (F5), Step Into (F11), Step Over (F10), Step Out
  (Shift+F11) and Stop (Shift+F5), even for a script that never pauses.
  A **Watch** dock with Variables (locals and upvalues) and My Watches
  (expressions re-evaluated at every pause), and a **Call Stack** dock
  whose rows pick the frame Watch reads.
  When the run ends, its changes replace the place as one undo step,
  unless the place was edited while it ran. In that case they are
  dropped and the Output dock says so.
- [x] **Scale handles that lock a Ball/Cylinder to a round
  cross-section**: dragging any Scale handle on a Ball or Cylinder used to
  grow only the one axis grabbed, same as any other part, which turned a
  sphere oval or a cylinder's round end into an ellipse. Native Studio's
  own docs give Scale no shape-specific behavior at all, `BasePart.Size`
  is three independent numbers regardless of `Shape`: so this isn't a
  Studio-parity gap so much as a genuinely useful addition modeled on
  F3X's real, open-source `Resize.lua`.
  **Ball and Cylinder are both done**: holding `Alt` while dragging a
  Ball's Scale handle now grows all three axes together (`Size +
  (d,d,d)`, keeping it a sphere); on a Cylinder, `Alt` locks whichever two
  axes form its round end together when either is the one grabbed,
  grabbing the length axis instead is unaffected either way, since
  nothing else is meant to grow alongside a cylinder's length. Which axis
  *is* the length wasn't guessed at or taken from F3X's own source: this
  project's own shape-resolution code (`rbx_viewer::scene::shape::
  part_type`) already fixes `Enum.PartType.Cylinder` to draw with its
  length along the part's local X and round in Y/Z, matching Roblox's
  real engine geometry, so the lock reuses that existing, already-tested
  fact rather than a second, independent determination of it.
  `Shift` was the modifier F3X itself uses and the one this bullet
  originally asked for, but it already means "invert the current snap
  state" on every other tool in this editor, `Alt` was picked instead
  because it is provably inert at the exact moment a Scale handle is
  grabbed (it only means "cycle selection" on a click that falls through
  to a *pick*, a branch a handle grab never reaches), not because it
  matches F3X. **Wedge/CornerWedge need nothing**: `Resize.lua` gates its
  shape-specific branch on `Part:IsA 'Part'` and sends every other class,
  `WedgePart`, `CornerWedgePart`, `MeshPart`: through the same plain
  per-axis resize, so there is no case to model, and native Studio's docs
  give Scale no shape-specific behavior either. Plain `Part`s and
  `MeshPart`s keep today's per-axis behavior regardless. see
  `F3XTeam/RBX-Building-Tools`'s `Tools/Resize.lua`.
- [x] **A live stud-count readout while a Move/Scale drag is in progress**
  (e.g. a floating "12" near the handle showing studs moved/grown so
  far), genuinely useful, not documented as a specific Studio feature
  either way. A small label follows the cursor while a drag is held,
  reading the straight-line distance moved so far for a Move, or the
  dragged axis's growth (or shrink) in studs for a Scale, both to two
  decimal places, matching Studio's own numeric-field precision. Reads
  the same delta `gizmo.rs`'s own drag math already computes for the
  part itself (see `workspace_view::readout`), so there is nothing new
  to keep in sync. After a handle drag the label turns into Studio's
  measurement box: type a length and the selection moves by exactly
  that, as one undo step. A Rotate-angle readout was a natural follow-on
  but is out of this bullet's own scope and hasn't been added.
- [x] **Docks tab into each other again.** A drop on a dock's tab strip
  joins it as a tab. The two split halves had been laid over the whole
  dock, strip included. Because they were painted later, they took the
  drop first, so every drop meant for the strip split the dock instead.
  They now cover the dock's content only. `Layout::apply` also misplaced
  two own-dock drops, which are now fixed: splitting a tab off below its
  own dock landed it above, and a lone tab dropped on its own strip
  joined the next dock.
- [x] **Category order in the panel.** Categories follow Studio's own
  order rather than the alphabet: Appearance, Data, Transform, Pivot,
  Behavior, Collision, Part, then every other category by name, then Tags,
  then Attributes. The ranked list is the one Studio's built-in Properties
  plugin sorts by (`createGeneralFilter` in Roblox-Client-Tracker's
  `CompiledPackages/Properties`), and creator-docs' `studio/properties.md`
  screenshot shows the same Appearance, Data, Transform start. The two
  papercuts first filed with it, tight rows, and a numeric value clipped
  by a narrow field, went with the panel's rework: hairline seams between
  rows, and a numeric value shown whole on its own row with its components
  behind an expander.
- [x] **Save/Publish to Roblox from the editor UI.** File › Save to Roblox
  (`versionType=Saved`) and Publish to Roblox (`versionType=Published`)
  upload the open place through `rbx_cloud::Client::publish_place` as a new
  version of its linked place; re-running either is simply the next
  version. A file opened from Home already carries its universe/place ids;
  any other file picks its game once from a window listing Home's own My
  Games (the same listing, cache and owner dropdown, the user's and their
  groups' experiences), which links it to the experience's starting place,
  Roblox's listings carry no other place, while Home's add-by-place-ID-or-
  link row links any other place, listed or not (File › Link to Roblox
  Place… changes it). Every upload is confirmed first in a dialog naming the
  experience and place and saying what will happen: Publish saves a new
  version and makes it the one players join, Save saves one without
  publishing it. Success and failure are rows in the Output dock, and
  a failure also opens a dialog with Roblox's documented reason for the
  status. Browsing and restoring older versions is File › Version
  History, the next bullet. Roblox's own limit, from `creator-docs`
  (`cloud/guides/usage-place-publishing.md`): this API does **not** update
  `EditableImage`, `EditableMesh`, `PartOperation` (unions),
  `SurfaceAppearance` or `BaseWrap` instances, edits to those only go live
  when published from Roblox Studio. A successful upload of a place holding
  any of them adds a warning row to the Output dock saying so.
- [x] **Place version history (browse and restore).** File › Version
  History… lists the linked place's saved and published versions, newest
  first, fifty at a time with Load more, through
  `GET /place-version-history-api/v1/{placeId}/history` and
  `.../contributors` (`rbx_cloud::Client::place_versions`/
  `place_contributors`, scope `universe.place:read`): each row shows the
  version number, the UTC date, who saved it (names resolved in one
  `users.roblox.com/v1/users` batch), its name and notes when it has them,
  and whether it was published; one pill per contributor filters the list
  to their versions. **Open** downloads that version through the keyed
  asset-delivery route with `/version/{n}` and opens it, unlinked, in a new
  editor, Studio's Open Local Copy. **Restore** uploads that version's
  file as a new version of the place, which is what Roblox's own restore
  does (`creator-docs`, `projects/version-history.md`; Open Cloud has no
  revert call): Restore only saves it, as Roblox's does, and Restore and
  publish also makes it live. A restore is asked first, in the same
  confirmation dialog as every upload; both actions land as rows in the
  Output dock. An unlinked file
  links its place from the window through the same game picker, and the
  window follows a relink or an upload from the File menu.

- [x] **"Freeze"/"Apply" a `MeshPart`'s rotation**: Explorer ›
  right-click › **Freeze Rotation** clears an instance's turn to `0, 0, 0`
  while it keeps looking where and how it was, Blender's Apply › Rotation
  ("rotation values are cleared to zero … the geometry itself is adjusted
  so that the object continues to appear unchanged"), the devforum's
  [`allow-to-reset-the-orientation-of-a-part-to-000-and-keep-the-object-at-its-current-rotation`](https://devforum.roblox.com/t/allow-to-reset-the-orientation-of-a-part-to-000-and-keep-the-object-at-its-current-rotation/1301322),
  which asks it of parts, meshes and models alike, including ones built
  in Studio. As in Blender the origin stays put and loses its turn: the
  pivot keeps its place, unturned, while child `Attachment`s and the
  `C0`/`C1` of joints naming the part keep their whole world frame. Only
  what Roblox itself would store is written, so four cases qualify:
  a **`Model`**, whose turn is its pivot's (`WorldPivot`, or its
  `PrimaryPart`'s `PivotOffset`), cleared with no part moving; a
  **`Block`** turned by quarter turns, re-described unturned by swapping
  its `Size` axes, with its surfaces and any `Decal`/`Texture`/`SurfaceGui`
  `Face` moved to the face now pointing their way; a **`Ball`** at any
  angle (unless something sits on one of its faces); and a **`MeshPart`**,
  whose drawn triangles (turn *and* stretch, a stretched mesh turned
  cannot be re-stretched along the new axes, so this is Apply › Rotation
  & Scale, Roblox having no other scale channel) are baked into a
  one-mesh glTF and uploaded through `rbx_cloud` as a real `Model` asset
  (`Client::create_model_asset`, scopes `asset:read`/`asset:write`); the
  `MeshId` Roblox's importer gives it is read back, its mesh downloaded and
  checked to have the bake's proportions, and only then is the part
  repointed, with `InitialSize` from that mesh. Not a raw `.mesh` upload
  as first planned: the Assets API's `Mesh` type "only accepts content
  downloaded from the Asset delivery API" (`creator-docs`,
  `cloud/guides/usage-assets.md`). A block at any other angle, a cylinder
  or a wedge cannot be described unturned and is greyed; a skinned mesh
  is refused. Known differences, each named in the Output dock when it
  applies: a patterned `Material`'s grain and a decal's image follow the
  part's own axes, so on a frozen block they may run another way; a baked
  mesh keeps positions, normals, UVs and LOD 0 only (no vertex colours).

- [x] **The Terrain Editor** (Home › Terrain Editor), tool for tool
  as `studio/terrain-editor.md` lists them. Create: Import (a heightmap,
  16-bit where the file has it, stretched over the region, plus an
  optional colormap read by the documented colour key), Generate (the
  nine biomes, blending, caves, biome size, seed) and Clear. Edit: Select
  (drag a region across the terrain, scale it by its balls with Shift and
  Ctrl as documented, type its position and size; Ctrl+C/X/V/D and Delete
  on the region), Transform (move, turn, stretch, Merge Empty, Live
  Edit), Fill and Replace, Sea Level's Create and Evaporate, and the Draw,
  Sculpt, Smooth, Paint and Flatten brushes with every option the page
  lists, sphere/box/cylinder, size 1–64, height, strength 0.1–1, pivot,
  snapping, plane lock, Ignore Water, Ignore Parts, Auto Material, Erode
  and Grow to Flat, fixed flatten plane, Paint's Replace, and its
  shortcuts (Ctrl subtracts, Shift smooths, B with the wheel sizes the
  brush, Ctrl+B its height, Shift+B its strength). Every terrain material
  can be laid on voxels, picked from swatches in the place's own colours.
  Each stroke or operation is one undo step. The Properties panel shows
  `MaterialColors` as one editable colour per material and keeps the raw
  voxel blobs out of view.
- [x] **3D asset import and round-trip through Roblox.** Model › Import 3D
  Model… (or a file dropped on the window) takes a `.fbx`/`.obj`/`.gltf`/
  `.glb`, uploads it through Open Cloud, downloads the `Model` of
  `MeshPart`s Roblox made of it and places it in `Workspace`; Import
  Image… uploads a `.png`/`.jpg`/`.bmp` and puts it on the selected part as
  a `Decal`. A mesh over the 20,000-triangle budget is refused before
  anything is uploaded, naming the mesh (the new `rbx_import` crate); an FBX
  whose triangles can't be counted is uploaded with a warning.
- [x] **Video uploads** (`rbx_cloud::video`, `shell/video_upload.rs`),
  behind a "Video Uploads" beta like Studio's. Video goes
  through Import: Import › Video… on the ribbon, Model
  › Import Video…, or a `.mp4`/`.mov` dropped on the window. Roblox's
  documented limits (5 minutes, 4096×2160, under 3.75 GB) are read off the
  file's `mvhd` and video `tkhd` boxes and checked before anything is sent,
  the 2,000 Robux price is asked first and sent as `expectedPrice`, and the
  video lands as a `VideoFrame` in the selected GUI or a new `ScreenGui`.
  Refusals (not ID-verified, too long, the daily limit, the price) and a
  pending review are said in plain words. Studio's own Asset Manager
  checks none of the limits before it queues a video. The file is never
  loaded whole: the boxes are found by seeking, and the upload streams
  from disk (as do Import 3D's images), so memory stays flat up to the
  3.75 GB limit.
- [x] **Reimport and Auto-Reimport** (`shell/reimport.rs`), behind an
  "Auto-Reimport" beta like Studio's. Import 3D stamps the model with an
  `RBX_ReimportId` (a UUID string, as Studio writes it) and keeps its file
  in `<config>/reimport.json` on this device only, the same id to
  `{"filepath"}` map Studio keeps in its own settings. The Explorer's menu
  has Studio's Reimport submenu flat: Reimport, Configure Reimport…,
  Remove Reimport Config and Auto-Reimport. A reimport uploads the file
  again through Import 3D and updates matching `MeshPart`s by their path
  of names (mesh, size, transform; texture only when the file has one),
  adds new ones and leaves the rest, pivoted onto where the model now
  stands. Auto-Reimport polls the file, reimports once it has settled,
  marks the row in the Explorer, and is for the session only. Studio's
  Creator and Import Preset choices aren't here, the importer has none.
- [x] **`AnimationConstraint` rigs, the Avatar Joint Upgrade: rig
  insertion.** Insert Rig emits `AnimationConstraint` joints (with
  `RigAttachment`s) for R15 when `StarterPlayer.AvatarJointUpgrade` is on
  or Default, and `Motor6D`s when it is off; R6 is always `Motor6D`. The
  Explorer shows `AnimationConstraint` with the same joint icon as
  `Motor6D`. (Nothing else in the editor classifies joints, so there was no
  other place to treat the two as one kind.)
- [x] **Rig / avatar insertion**, matching Studio's real **Rig
  Generator** tool (checked against `studio/rig-builder.md` and
  `avatar/character-bodies/specifications.md` rather than assumed, some
  of the originally-requested names don't map onto real, current Roblox
  terminology, corrected below):
  - **Rig type**: legacy **R6** (6 mesh objects) or **R15** (15 mesh
    objects plus a full joint set), R15 is required for layerable
    clothing/accessories, R6 has a more limited motion range. Both are
    real, current, documented options.
  - **Body shape**: **Masculine** or **Feminine**, for either rig type.
  - **Body scale**: Roblox's own three standards are **Classic** (the
    original blocky proportions, this is what "block avatar" maps to,
    not a 2012-specific variant), **Rthro Normal**, and **Rthro Slender**
    (both realistic-proportion scales, selected via **Rig Type > Rthro**
    in the real Importer), not the "mesh avatar (2012/2016)" split
    originally guessed; creator-docs doesn't document body scale by
    release year, it documents it by these three named standards.
  - **Which character to spawn**: a generic mannequin (any rig
    type/shape/scale combination above with no specific identity), or,
    genuinely uncertain, flagging rather than assuming, the signed-in
    user's *own* avatar, including their actual equipped characterization
    and accessories. Real Studio's Rig Generator only documents inserting
    generic pre-built rigs; pulling a specific account's real avatar
    configuration would need Roblox's avatar/catalog APIs
    (`Class.Players:GetCharacterAppearanceInfoAsync`-equivalent data over
    Open Cloud or the public avatar API), needs its own investigation
    pass on what's actually exposed for a third-party tool before
    committing to it, likely in the same risk tier as other
    account-data-dependent items on this roadmap.
  - Whichever combination is chosen, insert as a real character `Model`
    (matching Studio's own output: correct joints, `AnimationConstraint`s or `Motor6D`s, see the Avatar Joint Upgrade item above, and
    `Class.Humanoid` so the rig is immediately animatable, ties directly
    into the Animation work above), either built locally from known
    proportions/meshes, or, if a specific official asset id is the more
    faithful source for a given rig, imported directly as a real `.rbxm`
    the same way any other asset import works.
  - **Shipped** as Avatar › Rig Builder, Model › Insert Rig… and the
    palette: R6/R15, Masculine/Feminine, Classic/Rthro Normal/Rthro
    Slender (Rthro and Feminine need R15) and Mannequin / My Avatar /
    **Player** (any UserId). The hierarchy is checked against Roblox's own
    avatar models (`AvatarReferences.rbxm`, never committed): an R15 rig is
    the reference's child order, `MeshPart`s with the current body meshes
    (Classic male/female and the Mannequin Rthro body with its
    `SurfaceAppearance`), `InitialSize`/`OriginalSize`, `AvatarPartScaleType`,
    the rig and accessory `Attachment`s (each with its `OriginalPosition`),
    `WrapTarget` cages, `FaceControls` on the head, the
    `NoCollisionConstraint` pairs, an `AnimationConstraint` plus
    `BallSocketConstraint` (the reference's limits) per joint, and a
    `Humanoid` with the six `Body*Scale` values, `InternalBodyScale` and a
    `HumanoidDescription`. An R6 rig is the 2012 block rig with its real
    attachments, surfaces, `Motor6D` order and face and chest `Decal`s.
    `rbx_mesh` also reads chunked `.mesh` v6.00/v7.00 (Draco `COREMESH`,
    via the `draco-core` crate), which the current Rthro bodies need.
    `BodyColors` (Studio's yellow head and arms, blue torso, green legs)
    and the stock `Animate` LocalScript (one strict-Luau source for both
    rigs) complete it; `Shirt` and `Pants` are added when a player's
    clothing is worn. The Mannequin carries the reference's 37 hidden `Bone`s,
    its `HumanoidDescription` package ids and its `BallSocketConstraint`
    `MaxFrictionTorque`s; a classic head carries the face `Decal` (an R15
    Mannequin or dynamic head has none, the face is in its texture or
    `FaceControls`). Rthro Slender and Feminine on Rthro
    are this editor's presets (the Mannequin parts scaled), not Roblox's.
  - **Classic clothing renders.** The viewer used to ignore `Shirt`,
    `Pants` and `ShirtGraphic` altogether, so worn clothes were set on the
    rig but never drawn. R6 limbs now wear the 585x559 template's cuts as
    decals; R15 limbs (whose UVs are not the template's) are re-mapped
    per triangle onto the template cut for the whole limb and drawn with a
    CPU composite over the body colour. Templates are stored as
    `rbxassetid://` and a T-shirt is the rig's own `ShirtGraphic`, drawn as a
    centred square decal (R6 torso front, R15 UpperTorso front). A body with
    its own `TextureID` or `SurfaceAppearance` colour map is dressed too: the
    garment composites over that texture wherever it is opaque, and shows the
    texture where the garment is clear (our reading of Roblox's behaviour, not
    checked against Studio); the colour map is then dropped. Garment edges are
    carried a few pixels into the bare template so joints show no skin wedge.
    Editing a `Shirt`, `Pants` or `ShirtGraphic` (template or Color3) repaints
    live through the viewer's change path (GPU parity tests). A clothing asset
    that fails to load is named in Output (`Not applied: ...`); the mock seam
    takes `<assetid>.status` to force one. Open: most user-made clothing
    images need the keyed route (401 anonymously), whose fallback is
    unit-tested with a mock transport but unverified live (no key), so user
    36's own shirt and pants stay bare without one; a textured body was not
    captured live.
  - **Player / My Avatar** need no API key and no cookie: the public
    `avatar.roblox.com/v1/users/{id}/avatar` endpoint and anonymous
    `assetdelivery` are read (My Avatar only needs the key to learn its
    user id). It applies body scales, colours, accessories welded at the
    matching attachment (layered clothing keeps its `WrapLayer` and sits on its body part, fitted cage to cage over the body cages; makeup is painted into the head's colour map), shirts,
    pants and T-shirts, the player's animation choices into the `Animate`
    states, R15 body-part packages (mesh, texture, attachments, cage; a
    package missing a rig attachment is skipped) and R6 `CharacterMesh`es.
    Roblox's stock dynamic-head mesh and texture are not downloadable
    anonymously (the keyed route may serve only what the key's account owns): a refused head keeps the stock head and face with a per-item Output line, and one that downloads keeps a neutral `FaceControls` and its mood id. A banned
    id, an empty avatar (Roblox returns that for ids that don't exist
    too), a rate limit (429) and no network each give a clear Output and command-bar message and insert
    nothing. A download the anonymous route refuses (401) is retried
    through the stored Open Cloud key; without one it is named. Every
    worn asset that is not applied gets its own `Not applied:` Output line
    (name, id, asset type, reason), e.g. moods (no `Animator` to run them)
    or a dynamic head on R6. The Rig Type row of Player / My Avatar
    defaults to the player's own type and can force R6 or R15 (the
    dialog shows the type it will build). The `HumanoidDescription` records
    the avatar's ids and colours (body parts, shirt, pants, T-shirt, face,
    animations, one `AccessoryDescription` per accessory).
    Roblox's stock classic R15 head mesh (123480233606534) is a 401
    without a key, so a head whose mesh is missing renders as a ball.
    `RBX_STUDIO_RIG_AVATAR_MOCK` (a directory of
    `<UserId>.json`, `me.json`, `<UserId>.status` and `<asset>.rbxm`) is the
    test seam.
- [x] **The Animation Editor**, a fourth document tab (and Avatar ›
  Animation) laid out like Blender's Animation workspace. The 3D view
  sits with a side panel beside it and a dope sheet below it: a frame
  ruler with the playhead and event markers, a summary row, and one
  channel per joint in the rig's hierarchy. Keys can be clicked,
  Shift-added, dragged along the timeline, inserted (`I`, a double-click,
  Key joint/Key all), deleted, copied and pasted. Pose fields (rotation,
  position) key the selected joint at the playhead. The easing style and
  direction pickers set the selected keys. The panel also has loop,
  priority, frame rate, animation events, and New / Load / Save (to
  `ServerStorage.RBX_ANIMSAVES.<rig>`, with an `AnimSaves` pointer on the
  rig, as Roblox's editor does). Playback runs the clip on the rig in the
  3D view, kept out of the undo history, and the rig is put back at rest
  before every save. A limb turned with the Rotate tool becomes a key on
  its joint. The editor has its own undo inside Ctrl+Z.
  `AnimationConstraint` rigs (the Avatar Joint Upgrade) and `Motor6D`
  rigs are edited and played alike. Animations come in from Blender
  three ways: a retargeted FBX or glTF file, whose world and unit scale
  are fitted onto the rig so a Z-up, metre-scale export lands right; the
  Rbx Animations addon's *Export animation* text (also RoMixamo's bundled
  Mixamo clips); and, the other way, Copy for Blender. A published
  `AnimationId` can be typed in to fetch its `KeyframeSequence`. The
  timeline is the shared `timeline` component, and the sequence
  editor's plot now draws with its strokes.
- [x] **The rest of the Animation Editor**:
  - **IK posing** (Roblox's Manage IK): Body Part or Full Body chains
    and pinned parts. It uses an analytic two-bone solve for limbs and
    FABRIK for longer chains.
  - **A Curve Editor**: the clip converted to per-channel
    `FloatCurve`s, with Constant / Linear / Cubic keys, draggable
    tangent handles, studs and degrees on twin rulers, and Generate
    Curve. While converted, Save to rig and the `.rbxm` export write a
    real `CurveAnimation` (Publish still uploads the baked
    `KeyframeSequence`), and a saved `CurveAnimation` opens back as curves.
  - **Facial (FACS) channels**: the 50 `FaceControls` properties as
    `NumberPose`s under the head, keyed from sliders.
  - **The sequence editor's plot** on the shared `timeline` model.
  - **The 3D view as a stage**: the rig alone, on a floor grid with
    its X and Z axes, on a plain backdrop under neutral light, as
    Blender's animation workspace shows it. This uses the viewer's new
    isolation mode.
- [x] **A joint gizmo** that turns a limb about its joint's pivot, with
  `Motor6D` and `AnimationConstraint` joints handled as one kind of
  thing. While a rig is being posed, a selected limb gets Move or Rotate
  handles standing on its joint (its `C1`, or its `Attachment1`) whatever
  tool the toolbar holds, as Studio's Animation Editor draws its own;
  `R` switches between Move and Rotate, as it does there, and the
  toolbar's Move and Rotate pick the same. Snap increments and Local/World
  apply as they do to any part. The joint pivot is lent to the handles
  only while they are read, so the part's own `PivotOffset` is never
  written: it no longer shows changed in Properties or has to be stripped
  out before a save.
- [x] **An auto-rigger and a skeleton view** (`crates/rbx_autorig`).
  - **Auto-rig a mesh…** takes an unrigged humanoid (FBX, OBJ, glTF, or a
    `.rbxm`/`.rbxmx` model of MeshParts and Parts, merged the way the
    viewport places them; a texture, `SurfaceAppearance` and colour carry
    over when every part shares one).
    - It finds the up axis, the front (−Z, left on −X) and the height.
    - It places the 15 R15 joints from the mesh's own shape:
      voxelised, with geodesic extremities, cross-section profiles and
      the Mannequin's proportions. A-pose and T-pose both work.
    - It cuts the mesh into the 15 capped, watertight body parts.
  - **Smooth bends** adds bone-heat skin weights: four influences per
    vertex, summing to 255, from each part's own, parent and child
    bones. This is the layout of Roblox's own skinned bodies.
  - **The rig in the place**: it is built through the Rig Builder, with
    each part shown from the local asset cache before upload.
  - **Adjusting the fit**: joints are moved from the panel (mirrored by
    default), and the front can be turned or flipped. Each edit re-cuts
    and rebuilds the rig in place.
  - **Publish** uploads one `.glb` through Open Cloud: the 15
    `<Part>_Geo` meshes, plus an R15 armature and skin when smooth. It
    then points every part at its uploaded mesh. Saving before
    publishing warns that the meshes are only local.
  - **The viewer renders skinned meshes**:
    - It reads skinning from mesh v4/v5/v6/v7.
    - A MeshPart is deformed live by the parts its bones name,
      including rigs inserted or replaced after load.
    - Rest poses are taken from the rig's joints.
  - **The skeleton view** draws every joint as a Blender-style bone over
    the rig, with the selected one highlighted.
- [x] **The auto-rigger's follow-ups**:
  - joint markers are dragged directly in the 3D view, and a dropped joint
    stays between its neighbours and inside the mesh;
  - the Mannequin's accessory attachments are written, placed from the fit;
  - outer cages: Roblox's Mannequin template cages, bent onto the fit
    with their vertices and UVs kept, are uploaded as `<Part>_OuterCage`,
    and the `WrapTarget`s the import makes come across onto the rig;
  - hands modelled apart from the arms are bridged, and arms raised above
    the head are fitted;
  - live uploads confirmed that Roblox's importer reads the `.glb` in studs
    and recognises the R15 armature of a skinned upload;
  - a live upload confirmed the cages: Roblox's importer turns the 15
    `<Part>_OuterCage` meshes into one `<Part>WrapTarget` per part, and a
    layered jacket and pants worn in Studio follow the published body.
- [x] **Avatar item validator and upload** (`crates/rbx_ugc`,
  `shell::ugc`). Avatar › Check Item runs the documented Marketplace rules
  on the selected Accessory, MeshPart or Model, or on a `.fbx`/`.obj`/
  `.gltf`/`.glb`: 4k triangles per accessory, 20k per mesh, the body
  budgets, 2048 textures, 4 bone influences, the attachment per type, the
  size box per type and body scale (read from `AvatarPartScaleType` like
  Studio does), body part boxes, inner and outer cages, watertight meshes.
  Numbers come from the creator-docs spec pages, linked from every finding.
  Checked against Studio's Save to Roblox on the same items: same triangle,
  texture, size and cage verdicts. Avatar › Upload Item picks type, title
  and creator (you or a group), blocks on errors, spells out the Creator
  Hub fees, uploads the item as a Model through Open Cloud (free) and opens
  it on the Creator Hub. Import can check a file as an avatar item first.
  The crate has no UI, so the fitting tool can call it.
- [x] **Visualizing UGC Validation** (`shell::ugc::visual`), behind a
  beta of the same name: clicking a finding in Check Avatar Item draws it
  on the item in the 3D view the way Studio 0.748's UGC Validation window
  does, measured side by side. Studio draws only checks that come back
  with per-vertex data: the triangles around each flagged vertex in gray
  `#404040`, the edges meeting it in `#7F2020`, a `#FF4040` dot on top at
  each one, a cage check drawing the whole cage. Of those, the validator here
  has open edges (Studio's watertight and manifold measures), cage UVs
  off the template, and since 0.2.3 degenerate triangles, mesh outside
  the outer cage and cage-to-mesh distance (`rbx_ugc::rules::{degenerate,
  fit}`), with Studio 0.748's messages and the validation-system page's
  limits (65% outside, 0.6 studs, 30% inside). Degenerate is area under
  1e-6 of the longest edge squared, which gives Studio's 17 of 1004 on
  mesh 2938588047. On the leather jacket with its cage pushed 0 to 1 stud,
  outside lands within 1.5 points and the farthest cage vertex to the
  thousandth; the share of cage vertices inside the mesh still reads
  lower than Studio's. Studio's cage relevancy and intersecting triangle
  measures have no check here yet; bounds, attachments, schema and
  texture checks draw nothing there either.
- [x] **The Animation Editor writes `CurveAnimation`s and fits the stage's
  shadow to the rig**:
  - `ValuesAndTimes` was decoded from catalog emotes. The writer
    (`curve::file::write`) builds the tree the emotes ship with: joint
    `Folder`s nested along the rig, `Position`/`Rotation` curves,
    `FaceControls` and `MarkerCurve`s. An unset tangent stores the slope to
    the next key, as Roblox writes it. Every emote reads back identically
    after a write, a binary save and a read. In real Studio, a written
    clip registered through `AnimationClipProvider` played Constant,
    Linear and set-tangent Cubic keys to within 6e-4 rad of the editor's
    own curves;
  - an isolated view fits its sun shadow to the rig and the floor around
    it (`Scene::stage_bounds`), and the fit follows each pose.
- [x] **Animation Graphs, authored and run natively**: an
  `AnimationGraphDefinition` of `AnimationNodeDefinition`s (every
  `AnimationNodeType`: Clip, Blend1D/2D, Over, Add, Subtract, Mask, Speed,
  Select, Priority Select, Sequence, Random Sequence, One Shot and State
  Machine, with `StateMachineTransitionDefinition`s) read, written and run.
  Nodes are wired by pin `ObjectValue`s. Properties are fixed values,
  bound to graph parameters (`$speed`) or Luau-subset expressions, and
  transitions crossfade on a condition or when the state finishes. The
  Animation Editor's Animation Graph tab edits one on a node canvas
  (sharing the UI Editor canvas's pan and zoom) and previews it on the rig
  with live parameters.
- [x] **The Animation Graph matched to Roblox's own**, from its docs,
  DevForum posts and the shipping Studio plugin (sources in
  `docs/research/animation.md`):
  - **Storage**: the plugin's own layout. That covers a `Configuration`
    of `AnimGraph_*` layout attributes, `Parameter_<Name>` folders and
    `param::` bindings, `SharedMasks`, transitions named `X_to_Y`, and
    `(Entry)`/`(Any)` pseudo-states.
  - **Defaults**: the editor's own (0.1 s transitions; a new transition
    at Length 0.2, Priority 1).
  - **Runtime**:
    - ready transitions of equal priority are picked at random from a
      seeded generator;
    - blends are phase-synced, and Blend2D uses gradient-band weighting;
    - animation events fire, and each node reports its live weight,
      shown as "NN%" on the canvas;
    - expressions take `Vector2`/`Vector3`/`Color3`/`CFrame` values.
- [x] **Animation Graph behaviour Roblox doesn't document, measured in
  real Studio** (`docs/research/animation-graph-measured.md`):
  - Blend2D's weights, Cartesian and Polar (angles count twice as much
    as magnitudes), to 1e-5 on 57 targets;
  - Over, Add and Subtract, to 1e-3;
  - RandomSequence draws from `std::mt19937` seeded with the rounded
    Seed, one draw per pick against the summed weights (all 320 measured
    picks match);
  - CubicV2 transitions, interrupted blends, a Select or Priority Select
    with nothing chosen, masks, backwards trims and re-triggered One Shots;
  - a trigger lasting exactly one step, markers on both sides of a
    transition, "(Any)" never re-entering the playing state, deterministic
    transition ties, Priority Select once its Triggers turn off (and
    Interruptible guarding only moves up), a Mask naming no mask, and
    Synced/Unsynced phase sync;
  - an Instance-typed attribute (`EntryState`) in both formats: a
    referent inside `AttributesSerialize` in a binary file, a
    `__attrRef_EntryState` Ref property in an XML one, each checked
    against a file Studio saved.
- [x] **A Game Settings dialog** (Home › Game Settings, File › Game
  Settings…, the command palette, and Studio Settings' own-windows list),
  with real Studio's tabs: Basic Info, Communication, Permissions,
  Monetization, Localization, Avatar, Security and Places. The tabs and
  their fields were checked against creator-docs (`projects/index.md`,
  `chat/voice-chat.md`, `cloud-services/http-service.md`,
  `studio/avatar-settings.md`; `studio/experience-settings.md` doesn't
  exist, and the docs now call the dialog Experience Settings, under
  File). Each row says where its value lives:
  - **On Roblox**, through Open Cloud's universe and place resources
    (`reference/cloud/openapi.json`): name and description (written to
    the root place, which Roblox mirrors), playable devices, voice chat,
    the private-server price, and the linked place's name, description
    and max players. Maturity rating and playability are shown but only
    read, because Open Cloud marks them output-only.
  - **In this place file**: service properties Studio's dialog writes
    too, saved as one undo step. These are the `VoiceChatService` voice
    defaults, `Players.BanningEnabled`, the `StarterPlayer` avatar copies
    (`GameSettingsAvatar`, `GameSettingsR15Collision` and the rest),
    `HttpService.HttpEnabled` and `AssetService.AllowInsertFreeAssets`.
  - **Not reachable from here**, each with its reason: genre,
    thumbnails, collaborators, paid access, localization, the live
    avatar settings and the Security toggles with no Open Cloud field.
    They sit behind cookie-only or experimental legacy endpoints that an
    API key can't call.

  Edits wait for Save. A refusal names the scope the key is missing
  (`universe:write`, `universe.place:write`), or reports that Team
  Create holds the place open.
- [x] **Allow Mesh / Image APIs in Game Settings › Security.** Studio's
  plugin keeps it as `isMeshTextureApiAccessAllowed` on
  `develop.roblox.com/v2/universes/{id}/configuration` (seen in Studio's
  own HTTP trace), but v2 only answers Studio, so we read and patch the
  same field on v1 like the Creator Hub does. It runs as the Roblox
  sign-in like Team Create, with Studio's label and text, and greys out
  for a group game you don't own. The row sits in its own sign-in group
  at the top of Security, not between Third Party Teleports and Third
  Party Assets like in Studio, because the page groups rows by where
  they're saved.
- [x] **Publish as a new experience.** The game picker's New experience
  button makes a private experience the way Studio's Publish As does
  (`universes/v1/universes/create` with the Roblox sign-in, then the name
  and description on `develop` v2 with a v1 fallback), links the file and
  publishes it. Live-tested: one experience made, named, published to and
  read back in real Studio's Experience Settings.
- [x] **Game Settings' Creator Hub rows.** Icon, thumbnails (add and
  remove, up to 10), Playability and Enable Studio Access to API Services
  run as the Roblox sign-in and wait for Save; genre is shown read-only
  with a Creator Hub link. Live-tested: icon upload, two thumbnail uploads
  and a removal (read back through the public media and thumbnail APIs),
  and the API access switch on and off (read back, and seen on in real
  Studio's Security tab). Thumbnails can't be reordered: Studio's old
  `thumbnails/order` call answers 200 but moves nothing, and a removal
  only works with the media slot's own id, not the image id.
- [x] **Playability says why it can't go public.** Roblox's 403 "You are
  not authorized to configure this universe" on `activate` is its release
  gate: `develop` `GET /v1/universes/{id}/activation-eligibility` (the call
  real Studio makes too) answers not eligible, not maturity rated, until
  the Maturity & Compliance Questionnaire is done. A private experience
  that fails the gate shows the reason and a Creator Hub link instead of
  the switch. Live-tested on an unarchived private test experience, and
  real Studio's Manage Audience › Release publicly opens on that same
  questionnaire.
- [x] **Game Settings live on the Roblox sign-in.** Camera, chat group
  APIs, third party sales and teleports, the experience's
  `engineAvatarSettings` (push from the place, or pull into it as one undo
  step), paid access, server fill, Allow Copying, languages with automatic
  translation, and editing existing passes and developer products. Every
  write was live-tested on the sandbox and put back. Friends only (Roblox
  ignores the flag) and group role permissions stay read-only.
- [ ] 📋 **Paid access saved from the dialog**: the route is the one the
  probe proved (25 in, back to free), but every UI attempt hit Roblox's
  price-change rate limit, so the dialog's own save is still unchecked live.
- [ ] 📋 **A pass's price and on-sale switch live**: the edit route took a
  rename and a description change on the sandbox; price and on sale weren't
  tried, since a pass can't go back to having no price.
- [ ] 📋 **Going public from Game Settings once the gate passes**: the
  switch still calls `activate`/`deactivate` for an experience that's
  eligible or already public, but no test experience has answered the
  questionnaire, so neither direction has been checked live.
- [x] **Hover states fade** (what the visual pass left behind): every
  `hover` and `group_hover` style eases between its resting and hovered
  colours over 120 ms (`tokens::DURATION_HOVER`) and turns back from
  wherever it got to, and a hover's pixel size eases too, so the ribbon's
  icon lift is the spec's 120 ms grow rather than a jump. `gpui` has no
  property transitions, so instead of animating each of the 140-odd call
  sites by hand with `gpui_base::transition`, the vendored `gpui-pre`
  blends the hover refinement where it applies it (`vendor/README.md`),
  which covers `gpui-base`'s widgets as well. Reduce motion, and an
  element without an id, keep the instant switch; highlights a list
  moves by keyboard as well as pointer (menus, pickers) stay instant on
  purpose, and a `Div` still cannot be transformed.
- [x] **What Studio Settings showed as `SOON`, now live.**
  - **Name for test copies** (Files › Play): after Play publishes over the
    sandbox it renames the sandbox place to the template (default
    `{place} (Play)`, cut to Roblox's 50 characters) through Open Cloud's
    place PATCH, once per name per session. An empty template leaves the
    sandbox's own name; a refused rename (the key lacks
    `universe.place:write`) is an Output warning, never a failed Play.
  - **Several accounts** (Account › Accounts): every Open Cloud key saved
    from Roblox publishing is kept under its own credential-store entry
    (`key_store::accounts`), indexed in `accounts.json` by owner, key name
    and a SHA-256 fingerprint, never the secret. Switch makes one active
    without pasting it again, the trash removes one, and "Add another
    account's key" opens Roblox publishing. The single-key setup migrates
    itself on the first launch.
  - **The colour popover's eyedropper** (`crates/rbx_eyedropper`): GPUI
    cannot read the screen, so each platform asks its own. Linux uses the
    desktop portal's `Screenshot.PickColor` (Wayland too), falling back on
    X11 to a pointer grab and the root window's pixel. Windows uses a
    low-level mouse hook and the screen DC. macOS uses `NSColorSampler`.
    Escape or a right click cancels. The Windows and macOS back ends are
    compile-checked here and have never run on those systems.
  - **Customize Shortcuts** (`File › Customize Shortcuts…`, and the
    Settings nav's Keyboard shortcuts), a window of its own as in Studio.
    It lists every rebindable command (94, from Save to the Animation
    Editor's keys) by category, with search. Click `+` or a key chip and
    press the new key. Chips remove a key, and Reset or Reset all go back
    to the defaults. A clash is shown ("Also runs: Copy (Edit)") but
    allowed, as Studio allows it. Every key handler asks
    `shortcuts::pressed` instead of matching keys itself, so a change
    applies at once. Menu and palette hints follow it, and the
    keymap-backed keys (Alt+S, Quick Open, the palette, Tab for handles)
    are re-bound. Changes live in `shortcuts.json`. The defaults now use
    Cmd on macOS where they used Ctrl.
- [x] **Beta Features** (`File › Beta Features…`, Settings › Beta
  features), matching Studio's `File > Beta Features`. A half-finished
  feature is listed in `beta::FEATURES` and asks `beta::enabled("<id>")`
  before showing itself. Each feature has its own switch, stored in
  `beta.json` and applied after a restart: `enabled` answers from the
  choices at launch. A banner counts the pending changes and offers
  "Restart now", which asks to save unsaved work first, then relaunches
  the editor on the same place. Live co-editing and Update planning ship
  behind switches; `RBX_STUDIO_BETA_SAMPLE=1` also lists a sample
  feature to try the page. Once a feature is proven it graduates out of
  the list and turns on for everyone, its gating deleted: in 0.3.0 Local
  Run, the Performance heatmap (totals and models), the Module require
  graph and Pseudo-localization graduated, and an old `beta.json` that had
  one turned off no longer hides it.
- [x] **Your own templates on Home's New row.** File › Save as Template…
  asks for a name (the place's own, to start with) and writes the place as
  it is, open scripts' unsaved text included, to
  `<config>/place_templates/<name>.rbxl`, with a 256×256 shot of the
  viewport beside it as `<name>.png` (if the viewport doesn't answer in
  10 s it saves without one and says so in Output). Home's New row lists them after the built-in ones;
  clicking one copies it into `places/` as a new place and opens it, and
  right-click asks before deleting it. Real Studio never got this
  ([DevForum request](https://devforum.roblox.com/t/allow-developers-to-save-places-as-studio-templates/241595)).
  A `.rbxl` dropped in that folder by hand shows up too.
- [x] **More New templates on Home.** Home's New row now offers
  Baseplate, Classic Baseplate and Flat Terrain, each with the parts,
  Lighting (Sky and effects for the modern two) and camera zoom that real
  Studio's own template holds, measured from Studio itself; Flat Terrain
  writes its 2048×2048, 64-stud-deep grass through the `SmoothGrid`
  writer the Terrain Editor brought. Studio's themed templates (Village,
  Castle, Obby, …) are whole games built from Roblox's assets and are not
  redrawn here. An account switcher (one key per Roblox account) would be
  an rbx-native addition, not Studio parity, real Studio has none.
- [x] **Branch and merge place files**, with conflict resolution at the
  property and script level. `rbx_dom::merge` merges a base and two
  descendants of it three-way: instances added, removed or reparented,
  each property, attribute and the tag set on its own, a script's `Source`
  line by line, `Ref` properties compared by the instance they name.
  Instances are matched by `UniqueId`, falling back to class, name and
  position under matched parents when a file has none (so there a
  renamed instance reads as removed and re-added). What both sides
  edited differently is a structured conflict (name, class, property,
  attribute, source hunk, parent, or removed-versus-changed) with base,
  ours and theirs values and a resolution API; nothing is written as
  conflict markers. `rbxmerge` is a git merge driver for `.rbxl`, `.rbxm`,
  `.rbxlx` and `.rbxmx` (`rbxmerge install` sets it up): a clean merge
  exits 0; on conflicts it keeps our side, leaves a `<file>.merge.json`
  beside the file and exits 1. In the editor, File › Merge Place… merges
  another copy against a common base, and opening a place with a sidecar
  reopens the driver's conflicts, in the diff window's merge mode with a
  pick per side; Apply is one undoable edit. Verified by unit tests, round
  trips through the binary and XML formats, real `git merge` runs in a
  temporary repository, and screenshots of the resolver
  (`docs/screenshots/place-merge/`). Roblox's version is cloud-side; this
  one is local.
- [x] **Input action manager** (Creator Roadmap, Late 2026). View ›
  Input Actions (also a Home ribbon tile) opens a dock with every
  `InputContext` as a section, its `InputAction`s as rows and their
  `InputBinding`s sorted into Keyboard & Mouse, Gamepad and Touch columns
  (plus Other for scriptable or unbound ones; one added with a column's
  "+" stays in that column until it gets a key), by the `KeyCode` items and
  `UIButton` the dump defines. Contexts, actions and bindings are created,
  renamed and deleted in place; an inspector beside the table edits every
  property the dump saves for the class (enum dropdowns, searchable for
  `KeyCode`; toggles; `GuiButton` references from the selection), and it
  follows the selection, Explorer included. Every write is an ordinary
  undoable DOM edit. Check mode marks actions with no binding for a family
  their type expects, the same input bound twice in one context or in two
  enabled contexts at the same priority, and properties the action's type
  ignores or that contradict each other (thresholds, response curve,
  per-axis scales, a 2D input on a Bool action). Verified by unit tests of
  the reader and the checker, a round trip of every binding property
  through the binary and XML formats, a place built and saved by real
  Studio (read back with the values Studio was given, and re-saved through
  both formats; `RBX_INPUT_ACTIONS_FIXTURE`, not committed), and
  screenshots of adding a binding, picking its key and undoing it
  (`docs/screenshots/input-actions/`). Studio has no such editor yet, so
  the layout is this project's own.
- [x] **Native DataStore browser** (File › Data Stores…, Home's ribbon,
  the palette): browse, search and edit a universe's DataStores from the
  editor, without a plugin or the Creator Hub page, through Open Cloud's
  v2 data store, ordered data store and memory store APIs
  (`rbx_cloud::datastores`). Data stores with search and soft-deleted
  ones on request; scopes (one, or all at once); keys by prefix, a page at
  a time; the entry as a foldable tree or raw JSON with its size, version,
  etag, times, UserIds and attributes; create, edit (JSON and size checked
  before sending), increment and delete; the version history with any
  version viewable and rollback (its value, UserIds and attributes written
  as a new version). `OrderedDataStore` entries sorted by value either way
  with a range filter, edited, incremented and deleted. MemoryStore sorted
  maps (items with sort key and expiry, edited and deleted) and queues
  (read with the invisibility window explained, add, discard) in the same
  window; ordered stores and memory structures are opened by name, since
  Open Cloud lists neither. Every write is confirmed in a dialog naming the
  key and the experience; anything but the Play sandbox wears a LIVE badge
  and needs "I know this is live player data" ticked. Edits carry the
  entry's etag, and a conflict shows Roblox's newer copy beside the edit
  with Keep theirs / Overwrite. A missing permission names the scope to add
  and opens the key check, which now lists the version-history and memory
  store scopes; a throttled request says so while it retries. Verified by
  unit tests of every call's request and parsing, a loopback mock Open
  Cloud with a fake universe (`RBX_STUDIO_DATASTORE_MOCK`) driven by the
  real client, an ignored live round trip (`tests/datastores_live.rs`), and
  the window driven against a real sandbox universe; screenshots in
  `docs/screenshots/datastore-browser/`.
- [x] **An MCP server over the live editor session: reading, script
  editing and several editors at once** (Settings › Beta features › MCP
  server), shaped after Roblox's built-in Studio MCP server (`studio/mcp.md`).
  Every tool takes the arguments real Studio's `StudioMCP` lists and answers
  in the shape it answers with, compared side by side against it. An MCP
  client launches `rbxstudio --mcp`, a stdio bridge that reaches every open
  editor over loopback; each editor session writes its own id, port and a
  random token to `<config>/mcp/<studio_id>.json` and closes any connection
  that does not open with that token. Every request is answered on the UI
  thread against the DOM as the Explorer shows it: `search_game_tree`
  (start path, class filter matching subclasses, name keywords, depth and
  head limits, children summarized past the depth), `inspect_instance`
  (properties, attributes, tags, children and descendants; the path ignores
  case and every sibling it names is returned, up to 20), `script_read`
  (numbered lines, a range), `script_search` (fuzzy by name, 10 results)
  and `script_grep` (a string or Luau pattern through Luau's own
  `string.find`, 50 matches). `multi_edit` applies several exact-text
  replacements to a script's `Source` all or none, as one undo step through
  the same write a script tab's own edits take, and creates the script
  (`Script`, `LocalScript` or `ModuleScript`, named by `className`) under an
  existing parent when nothing is at the path; it is refused while a live
  playtest is shown. `list_roblox_studios` lists the open editors (place
  file name, and place ID for a linked place), `get_studio_state` reports
  the play state, and every other tool takes a `studio_id`, optional when
  only one editor is open. A file left behind by an editor that was killed
  is dropped the first time its port refuses. Instances are named
  `Workspace.Model.Part`, with or without `game.` in front, names with dots
  included.
- [x] **The MCP server's Luau, viewport and Play tools, and the rest of
  Studio's tool list.** `tools/list` now mirrors real Studio's 28 tools:
  names, titles, annotations and argument schemas, with descriptions in
  our own words, `studio_id` marked required like Studio (it can still be
  left out while one editor is open), and a test diffs the list against
  Studio's. `execute_luau` runs on Edit (one undo step), the playtest's
  Server (`loadstring`) or its Client (bytecode through a vendored Fiu
  interpreter), errors read `AssistantCommand:<line>:`.
  `start_stop_play`, `get_console_output` and `screen_capture` (the
  viewport, or the embedded game during Play, camera pose optional) go
  through the shell, and `subagent` runs explore, screen_capture and
  unit_test agents on the client's own model over MCP sampling.
  `character_navigation`, `user_keyboard_input` and `user_mouse_input`
  play the running game with real OS input into the embedded client.
  `search_asset` and `insert_asset` reach the Creator Store and your
  inventory through Open Cloud, `upload_image` and `store_image` upload
  pictures, `http_get` reads Roblox's docs, and `skill` hands out the
  editor's own skills (scripting, UI styles, UX, growth and more).
  `segment_mesh` and `generate_texture` take the selection when
  `instance_path` is left out, as Studio does. The Play capture on
  Windows and the Win32 input have not been run on a real Windows PC.
- [x] **MCP: save, keys by place, focus and pointer.** `save_place` is our
  own tool (Studio's MCP has no save and `game:SavePlace()` only errors on
  a local file): Save, or Save As to a `.rbxl`/`.rbxlx` path, so a place
  can be built start to finish over MCP. `user_keyboard_input` sends keys
  by their US-keyboard place (evdev codes on Linux, set-1 scan codes on
  Windows), as a `KeyCode` means, and on Linux reaches the client whatever
  window is active or on top. Play finds a user-installed Sober with an
  isolated `XDG_DATA_HOME`, and picks the client window by creation time
  instead of an id list. The Windows scan codes haven't been run on a
  real PC.
  Checked on real Studio (2026-10-30):
  - Pointer across calls. Studio doesn't keep it: a click with no
    position in a new call answers `Either x and y, instance_path, or a
    prior action that establishes mouse position is required`. I had
    made ours keep it, so I took that back out. Ours gives the same
    error now and only reuses a position inside one call.
  - Console cap. Studio keeps whole lines, newest first, while they add
    up to 20000 characters (newlines don't count), and puts
    `[TRUNCATED DUE TO LENGTH LIMIT]` on the line above. 400 lines of 101
    characters gave the marker and 200 lines, 600 lines of 50 gave the
    marker and 400, one 25000 character line gave just the marker. Ours
    kept the last 20000 characters cut mid line; it gives those three
    answers exactly now.
  - Mapping. Studio's `Input.Position` is always the x,y asked for:
    (300,200), ClickMe (200,130), (600,50), right click (40,300), with
    ClickMe's AbsolutePosition at 100,100 and a 0,58 inset. Ours gave the
    same four, and the button printed `clicked 1`. The reported
    (300,200) to (481,168.5) didn't come back.
  - Still flaky: on a busy desktop some of our clicks never reach Sober
    at all, even a raw XTest click sent by hand, while Chee was using the
    PC. That's delivery, not mapping, and I haven't pinned it down.

- [x] **Unified agentic permission** (Creator Roadmap, Late 2026): one
  permission model (`rbx_permissions`) for MCP clients and every kind of
  plugin (Roblox, rbx-native Luau, WASM), and one page, Settings ›
  Permissions, to see and change it per agent. Capabilities: Look at your
  game, Edit your game, Script injection, Selection, Run code & playtest,
  Connect to the internet (per host), Publish & manage assets, Files on
  this computer. MCP clients get Studio 0.748's MCP Permissions shape
  (Safe / Balanced / Full access, Custom once changed, Deny/Allow per
  capability, never a prompt; Balanced by default, so uploads and file
  access start off). Plugins get Studio's plugin manager rules: a Roblox
  plugin is asked for each new HTTP host and for Script Injection the first
  time it changes a script in the place; an rbx-native plugin's
  `plugin.toml` sets its defaults. Every older check (the `dom.write`
  guard, `hasPermission`, the debugger API, HttpService hosts, the WASM
  grants) reads the one store now. Studio keeps MCP permissions per game on
  the Roblox account; ours are local and global, and OCALE (Open Cloud
  Luau Execution) has no caller here yet to gate.
- [x] **Require-by-string and case-only script names over MCP.** Edit's
  `execute_luau`, the command bar and plugins now take
  `require("./Sibling")`, `require("../Up")`, `require("@self/Child")` and
  `require("@game/ReplicatedStorage/Shared/X")`. The walk follows Luau's
  own `Require` navigator, the library Studio links: exact names, `..`
  and `.` anywhere, `@Game` in any case, and the navigator's own reasons
  inside Roblox's `error requiring "path": reason`. A path that lands on
  something other than a `ModuleScript` gives Roblox's usual invalid
  argument error. `multi_edit` no longer refuses `G_main` beside `g_main`:
  Roblox names are case-sensitive, so it's a script of its own, created
  and edited by its own spelling. Run side by side with real Studio 0.745
  (Vinegar, `version-7062aec9dbe74b14`), same calls on both, now matching:
  - `multi_edit` creating `ServerScriptService.G_main` next to `g_main`:
    Studio `Created G_main (Script) with 1 edits applied`, then
    `Modified G_main (Script) with 1 edits applied` and `Modified g_main
    ...` for each spelling, two scripts left. Ours says the same.
  - `require` straight from `execute_luau`: `error requiring "./A": could
    not reset to requiring context`, the same for `@game/...` and
    `@self/...`. From the command bar: `could not get parent of requiring
    context` for `./A` and `../A`, `could not resolve child component "A"`
    for `@self/A`, and `@game/ReplicatedStorage/C` loads. Ours used to
    give the `execute_luau` answer in the bar too.
  - A path ending on a Script or a Folder: `Unable to require module
    from given path './NotModule'` (ours said `Attempted to call require
    with invalid argument(s).`).
  - A module that errors, for example `require("./Missing")` inside it:
    Output gets `error requiring "./Missing": could not resolve child
    component "Missing"`, and the requirer gets `Requested module
    experienced an error while loading`, also on every later `require`
    of it, which doesn't run it again. Ours used to pass the module's
    error straight through and rerun it. A cycle prints `Requested module
    was required recursively`, then the generic error, on both.
  - `MeshId` and `MeshContent` writes, from `execute_luau` and the
    command bar: `The current thread cannot write 'MeshId' (lacking
    capability NotAccessible)`, whatever the value. Ours wrote them. The
    check is the dump's `NotAccessibleSecurity` write, so the 13 other
    properties marked that way fail too. `TextureID` writes on both.
    `InitialSize`: `InitialSize is not a valid member of MeshPart
    "Workspace.Mesh"` on both now (ours had no `"Workspace.Mesh"` part,
    for any instance).
  - `printidentity()`: `Current identity is 10` over MCP, `Current
    identity is 4` in the command bar, `printidentity("tag")` gives
    `tag 10`. Ours had none.
  - `character_navigation` with `CharacterAutoLoads` off: Studio never
    answers, it waits for `CharacterAdded`. Given a Model with no
    Humanoid as `Character`, it warns `Infinite yield possible on
    'Workspace.Bot:WaitForChild("Humanoid")'` and keeps waiting; add a
    Humanoid and it walks and answers `Success`. Ours errored `The
    character has not spawned` at once. It waits now too, prints the same
    infinite yield warning, and with a server script spawning the
    character 40 s in, answered `Success` after 43.7 s. The bridge also
    gave up on any walk after 30 s; it waits 11 minutes now, past the
    editor's own 10. One gap left: our bridge serves one call at a time,
    so while a walk waits nothing else gets through, where Studio's other
    tools keep answering.
  Still different: we have no `Content` datatype yet, so
  `MeshPart.MeshContent` reads as a string and `Content.fromUri` is nil
  (Studio: `Content{SourceType=None}`); a missing member of `game` says
  `of DataModel` without Studio's `"Verify.rbxlx"`; and `require` of an
  asset id isn't supported.
- [x] **Pseudo-localization preview and string extraction (beta)**: View's
  Pseudo-loc tile draws every TextLabel, TextButton and TextBox about 40%
  longer, bracketed and accented (`[!! Ţĥé … !!]`), optionally right to
  left, on the 3D view's overlay and the UI Editor's canvas. It is display
  only: the renderer draws copies, so the DOM, save and undo never see it.
  Rich-text tags, `%d`-style specifiers and `{placeholders}` stay whole.
  Every text object the longer text no longer fits, given its size,
  `TextWrapped`, `TextScaled` and `AutomaticSize` and measured by the
  renderer's own typesetter, is outlined red and listed in the
  Localization dock, a click away. The dock's Strings tab lists the
  `Text` of every object `AutoLocalize` leaves on and every literal a
  client script assigns to `.Text` (parsed with `full_moon`), and writes
  the new ones into a `LocalizationTable` under `LocalizationService` as
  one undo step, in the `Contents` JSON Studio keeps, skipping strings a
  table already holds.
- [x] **Performance heatmap: totals and models (beta)**, behind the
  `perf-models` switch. The Performance view gains Total and Physics:
  `rbx_viewer::perf::models` weighs triangles, texture memory, instances,
  simulated parts, constraints, costly collision fidelities, dense meshes
  casting shadows, shadowed lights and blended overdraw into points, a
  documented estimate rather than Roblox's own costs. The 20 costliest
  models are ranked with a breakdown, and a click selects and frames one.
- [x] **Module require graph (beta)**, behind the `require-graph`
  switch: View › Require Graph, built on `rbx_audit::require_graph`,
  draws scripts and modules with their statically resolved requires,
  dashed unknown ones with their line, red cycles, amber client-to-server
  requires, and lists those with the unused modules. Clicks open the
  script or the require line.

- [x] **Update planning: countdown icons on autopilot** (beta, concept by
  [@MiniDev](https://vm.tiktok.com/ZN8AFbRwp/), see Acknowledgements).
  File › Update Planning… lists the user's experiences with each one's
  status. Per experience, reusable **timers** (12, 6, 3 and 1 hours to
  start with), each a 512×512 overlay in one of three built-in styles or
  the user's own PNG. A plan takes the current icon (fetched from Roblox
  or a file), the new icon and the update time; the timeline previews
  every composite at its time, then the new icon. **Start update** uploads
  every image as a decal so it is reviewed early; the steps view shows each
  as Uploaded, Approved and Upcoming or Applied, with the "update in"
  countdown and Cancel. Steps are "set the icon the plan says is due now",
  so a late run catches up; they fire while the editor is open and from
  `rbxstudio --update-planning-tick`, which Start registers with the OS (a
  systemd user timer, a launchd agent, a Task Scheduler task) and the last
  run removes. Open Cloud can set the icon with an API key, through the
  `legacy-universe:manage` game-icon route
  (`docs/research/update-planning-icon-api.md`). Timer edits apply to the
  next update only.
- [x] **New Studio Camera Controls (beta)**: Studio's reworked edit camera,
  behind a beta of the same name, off by default (the old camera stays as
  it was). Measured in Studio 0.748 from `workspace.CurrentCamera.CFrame`
  and `Focus` sampled every frame, beta off and on (2026-11-24):
  - Old camera: W/A/S/D/Q/E move 2 studs per rendered frame (no ramp,
    frame-rate bound), Shift a fifth of that; a wheel notch moves 15 studs
    along the cursor's ray; the right button orbits the focus at 0.4°/px
    yaw and 0.3°/px pitch; the middle button pans 0.8 studs/px; F snaps.
  - New camera: time-based flight that ramps up with a 0.137 s time
    constant and stops with 0.040 s; the speed is the multiplier (2.00x)
    times the focus distance while orbiting, kept as it was once flying;
    right button + wheel steps the multiplier by 2^(1/4); the wheel zooms
    by 2^(1/5) per notch (5 notches halve the distance), towards the focus
    while orbiting and towards the surface under the cursor while flying,
    easing in over about a quarter second; the right button turns 0.65°/px
    about the focus while orbiting and in place while flying; Alt + right
    drag dollies, doubling the distance every 150 px; the middle button
    pans at the focus depth while orbiting; F glides in and frames the
    selection's box at 70% of the view on whichever axis fills first, then
    orbits its centre. Adaptive, FPS and Orbit modes sit under the View
    Selector like in Studio.
- [x] **Next-Gen Draggers (beta)**: Studio's redesigned Move and Rotate
  handles as a second skin on the same gizmo code, behind a beta of the
  same name, off by default. Read off Studio 0.748's DraggerFramework and
  checked against screenshots at fixed cameras: the Dragger Visualization
  colours (X 237,77,59, Y 71,184,79, Z 68,127,253, view 230,230,230),
  handles sized as Studio's (arrows reaching 0.188 x sin(fov) x depth,
  rings 0.147 x, thin shafts and small heads), Move's arrows on the
  positive ends only with a square per plane that slides the selection in
  it, a hovered arrow 30% thicker, and Rotate's rings drawn and grabbed on
  their near half inside a white view ring (turns about the line from the
  camera) with a trackball inside for a free turn. Scale's balls take the
  colours; their shape doesn't change with the beta. Arrows and squares
  are built as the adornments Studio draws them with (handle scale s =
  0.033 x sin(fov) x depth): the shaft starts 0.7 s out of the pivot
  whatever the part's size, runs 4 s at radius 0.1 s, the head adds s at
  radius 0.3 s, and the squares are 0.7 s across, centred 1.75 s out on
  both axes. While a drag holds a square, an arrow, a ring or the view
  ring only that handle stays drawn (the held ring whole), and a trackball
  drag hides every ring, as in Studio. Transform and Edit Pivot keep their
  combined classic handles.
- [x] **CSG on meshes** (`rbx_lua::csg::mesh`, behind the "Solid Modeling
  On Meshes" beta, default off). Union, Intersect and Negate take
  `MeshPart`s: the mesh (`rbx_mesh`, LOD 0) carves as its own triangles,
  fitted to the part the way the renderer fits it (`InitialSize` to
  `Size`), painted the part's colour. A mesh that isn't closed (an open
  edge, or an edge three or more triangles share, collapsed triangles
  counted) is refused with Studio's "The mesh has non-manifold geometry
  and cannot be used in solid modeling.", both measured in Studio 0.748
  (an open 40-triangle box and its own `headA.mesh`). What Studio 0.748
  does, measured with the beta on and off (it behaves the same either
  way): the Model tab's Union, Intersect and Negate with any `MeshPart`
  operand make a `MeshPart` named "MeshPart", white, Plastic, framed on
  the result's bounds, whose mesh lives only in memory (`MeshContent`
  empty, no tree), so Separate stays greyed, and the saved `.rbxl` or
  `.rbxlx` keeps only its collision (`PhysicalConfigData`, Default
  fidelity) and mass: it reopens as a plain box.
  `GeometryService:SubtractAsync`, `UnionAsync` and `SubtractAsync` with
  a mesh return a `MeshPart` the same way. Here the result stays a
  `UnionOperation`/`IntersectOperation` with the `MeshPart` in its
  `ChildData2` (a negated one as the `MeshPart` itself tagged
  `rbxNegated`: Studio refuses to separate one wrapped in a
  `NegateOperation`, "Part type not supported in CSG"), so the shape
  saves in its `SolidMeshHolder`, real Studio opens it with the same
  geometry, and Separate gives the `MeshPart` back in both. Open: a mesh
  made of nested shells (asset 3587876365, an outer and an inner surface
  both facing out) leaves about 1% open edges in our BSP, and Studio
  draws a bake that isn't closed as a small stand-in; the tree is fine
  and separates. The viewer draws a tree with
  a `MeshPart` leaf from the union's own bake, since it has no mesh to
  carve it with. Studio's own mesh unions read back as the box Studio
  reopens them as. The runtime half (`GeometryService` returning a
  `MeshPart`, `FragmentAsync`) is Local Run's.

- [x] **Language support (UI translation)** (`src/i18n.rs`,
  `i18n/<language>/*.ftl`): every bit of the editor's own text (menus,
  ribbon, docks, Settings, Home, wizards, dialogs, toasts, Output messages)
  comes from a Fluent-style catalog compiled in by `build/i18n.rs`, in
  English, French, German, Spanish, Brazilian Portuguese, Breton (beta,
  waiting on a native speaker's review) and Pirate English (picker only).
  The language follows the OS (`LANG`/`LC_MESSAGES`, or the platform's
  locale list) and Settings › Appearance › Language overrides it, switching
  live like themes. `tn!` picks plural forms by each language's CLDR rule
  (Breton's one/two/few/many included). A missing translation falls back to
  English; tests check every key the code names exists in English, no
  translation has keys or placeables English lacks, and translated plurals
  have every form their language uses. Roblox names, Luau and the user's
  place are never translated. `i18n/README.md` has the glossary of Roblox's
  localized terms and says how to add a language;
  `scripts/i18n-draft.py` drafts a new one through a local LibreTranslate,
  shown as "(machine translated)" until reviewed.

### Play / Test (`rbx_play`, `shell::play`)
Everything in this section is the real Roblox client. Settings › Files &
recovery › Play client picks it: Automatic (the default) plays there when
signed in, online and with a client installed, and in Local Run (below)
otherwise.
- [x] **Automatic Play client** (`shell/play/picks.rs`): one function decides
  what Play starts, and the button's tooltip says which and why. A network
  that goes away before the game opens carries on in Local Run; what Roblox
  refuses stays an error. Agents (`start_stop_play`) stay in Local Run unless
  the setting says Real Roblox.
- [x] **Play without Roblox Studio** (`crates/rbx_play`, `shell/play`):
  Play publishes a probed copy of the place over a private sandbox
  experience (Settings › Account), restarts its servers, opens it in the
  Roblox client (Sober on Linux) and embeds that window frameless over the
  3D view, following the editor window and taking the keyboard when
  clicked. The probe reports back through a bundled cloudflared tunnel kept
  open between sessions (a second Play is up in ~4 s). Stop, Roblox
  closing and your player leaving end the session; a running Roblox is
  closed after a confirmation (each client allows one instance); Invite
  copies a link to the exact test server. Research and live results:
  `docs/research/play-sandbox/`.
- [x] Play publishes places up to 150 MiB, what Open Cloud really takes
  (measured to the byte). It used to stop at 10 MiB because the OpenAPI
  spec still says so.
- [x] Server and client `print`/`warn`/`error` reach the Output dock
  during Play, tagged like Studio's context labels (Server blue, Client
  green). An error shows the Luau message itself, its `Script:line`, and
  its stack frames underneath; clicking any of them opens the place's
  script at that line (`shell/output/game.rs`). Joins and leaves drive the
  session but are not shown yet.
- [x] **Client / Server views during Play** (`shell/play/live.rs`,
  `rbx_play::{live, value}`, the probe's shared `live`/`codec` modules):
  the Explorer and Properties show the running game's tree for the
  tester's client or the server (ribbon toggle; tests open on Client), with
  properties polled for the selection, and property edits, renames,
  deletes, reparents and inserts made there go to the game in real time.
  The edited place is stashed and comes back untouched on Stop. Tags
  edit live too. Opening a script there opens the place's copy (Roblox's
  join-time copies mapped back to their Starter containers); its edits
  land in the place when the test stops.
  `docs/research/play-sandbox/live-views.md`.
- [x] Live stats on the Test ribbon: frame rate, ping and memory for the
  client, heartbeat rate, players and memory for the server, every
  reported number in the tooltip.
- [x] Editor menus, dropdowns, tooltips and dialogs draw above the
  embedded game (X Shape holes from `gpui_base::occlusion`).
- [x] **"In Studio" on Roblox** (Settings › Account): the heartbeat real
  Studio sends, signed in with Roblox's code sign-in (code + QR, no web
  view); the session lives in the system keychain.
- [x] The embedded game hides while another document (Scripts, UI
  Editor, Animation) has the 3D view's room.
- [x] **Test purchases (game passes, developer products, catalog items,
  bundles, subscriptions)**
  (`rbx_play::market`, the probe's `market`/`market_ui` modules): the
  sandbox is a real published place, so `MarketplaceService`'s own prompts
  would charge real Robux. Play rewrites every
  `GetService("MarketplaceService")` in the published copy's scripts
  (in place, so lines and breakpoints hold) into a proxy, and game code
  needs no change. Every `Prompt…Purchase` (product, pass, `PromptPurchase`,
  bundle, subscription; from the server or the client) opens a copy of
  Roblox's test-purchase dialog, matched to the pixel against Roblox's own
  (its layout, the 0.3 s slide and fade, the backdrop, the 0.65 s Buy
  delay, hovers, "Get subscription", "Purchase completed", and the Error
  view for an id with nothing behind it). A bought pass, catalog item,
  bundle or subscription is owned for the session (`UserOwnsGamePassAsync`,
  `PlayerOwnsAsset(Async)`, `PlayerOwnsBundle(Async)`,
  `GetUserSubscriptionStatusAsync` on both sides); a product goes to the
  game's `BindReceiptHandler` handlers or `ProcessReceipt` with a `DEV-`
  receipt, retried on the next purchase until it is granted; every
  `…PurchaseFinished` signal fires. No `IsStudio()` patch and no separate
  DataStore scope are needed: game code is untouched and the sandbox
  universe's DataStores are already apart from production. Not covered:
  `Players.UserSubscriptionStatusChanged` (an engine event a script cannot
  fire), bulk purchases and Roblox Plus/Premium prompts, which still go to
  the real ones, and a service name built at runtime (not a string
  literal), which is not rewritten. `examples/market_place.rs` writes the probed copy for a
  check in real Studio.
- [x] **Network Simulator equivalent**: real Studio's tool
  (`studio/network-simulator.md`): a **Network** tile in the Test ribbon
  with the connection-type pill opens a **Network simulation** popover,
  Preset (Studio's five built-ins plus saved customs, which persist in
  settings), **Inbound** and **Outbound** groups with **Latency**,
  **Jitter** and **Packet loss** in Studio's ranges, and **Apply** /
  **Save** (Replace & Apply for an existing name) / **Reset** (**Delete**
  for a saved preset). The relay idea this bullet first had would only
  have delayed the editor's view; instead, on Linux with Sober, Play runs
  the real client inside an unprivileged user + network namespace with
  the bundled `slirp4netns` for internet and `tc netem` on its UDP in each
  direction (`rbx_play::netsim`), so the game itself lags and Apply
  changes a running test. TCP (asset downloads) and the editor's live view
  are not shaped, as in Studio. Default is Off, not Studio's Ideal Fiber.
  Shaping is measured by a UDP-echo integration test through the
  namespace; **not yet live-tested against a real Sober session.**
- [x] **Network Simulator on Windows and macOS** (`rbx_play::netsim`
  `windivert` and `dummynet`): the Network tile works on both. Windows
  relaunches the editor once as an elevated helper (a UAC prompt) that
  loads WinDivert 2.2 at runtime (`WinDivert.dll` and `WinDivert64.sys`
  beside the exe, not bundled), finds RobloxPlayerBeta's UDP ports with
  `GetExtendedUdpTable` without ever opening the client's process, and
  delays, jitters and drops them in its own delay line, in order. macOS
  asks for an administrator password once and runs a root script that
  loads pf `dummynet` rules into the `com.apple/rbxnative` anchor for the
  client's UDP ports (found with `lsof`), takes and releases its own
  `pfctl -E` token and removes only its own pipes; macOS dummynet has no
  jitter, so jitter is spread over four pipes when pf accepts
  `probability` on those rules, and Output says so when it does not.
  Research and a live-test checklist for each:
  `docs/research/play-sandbox/network-simulator-windows-macos.md`.
- [x] **Device Simulator**: a Device menu in the Test ribbon: phones
  (flagship, mid-range, entry level), tablets, desktops, consoles and a
  headset with real logical resolutions and iPhone safe-area insets, a
  Custom device (size and platform, kept in settings), Rotate for phones
  and tablets, and "Current device" for none. In Edit the 3D view shows
  the device's screen letterboxed in a bezel, with every `ScreenGui` laid
  out at its size and kept clear of its notch and home indicator per
  `ScreenInsets`; a badge names the device and orientation. In Play the
  embedded client is sized to the device at 1:1, centred on a plain
  backdrop and resized live on rotate, and Sober is launched in the
  device's input mode (touch for phones and tablets, the console
  experience for consoles), with a restart prompt when the class changes
  mid-test. Nothing is faked: a script cannot override what the client
  reports, so the real client reports the device's values. The Play half
  is not yet live-tested.
- [x] **Device Simulator: keyboard cover, Android back, display scaling
  and a client self-report**: the Device menu gains an **On-screen
  keyboard** toggle (our own key grid at each phone's and tablet's
  approximate keyboard height per orientation, cut out of the Play client
  and also shown while the game has a TextBox focused; the game is not
  told, `OnScreenKeyboardSize` stays 0), Studio's **Android back button**
  for Android devices during Play (Escape sent to the embedded client
  through XTest, Linux only), and **Display scaling**: Fit to window,
  Actual resolution or Physical size (each device's PPI against 96 dpi ×
  the window scale, as Studio's auto-detect does), for Edit; Roblox
  exposes no DPI to scripts, so how big the screen looks is the only
  effect pixel density has. During Play the client probe reports its
  `ViewportSize`, `TouchEnabled`, `IsTenFootInterface`, input kinds and
  TextBox focus; the badge shows them and turns to a warning with the
  expected size when the viewport does not match, and the first report
  goes to Output, so any Play is a live test. Run live through Sober: the
  client reports the device's size, follows rotation live, gives
  `TouchEnabled` for phones and `IsTenFootInterface` for consoles, Escape
  through the back button opens Roblox's menu, and the cover follows a
  focused TextBox. Research, verdicts and measurements:
  `docs/research/play-sandbox/device-simulator.md`.
- [x] **Device Simulator: the keyboard cover and the preferred input,
  told to game scripts**: during Play on a simulated phone or tablet, game
  scripts read the editor's keyboard cover through the touch stand-in's
  `UserInputService`: `OnScreenKeyboardVisible`, `OnScreenKeyboardPosition`
  and `OnScreenKeyboardSize`, in the client's pixels (the cover's height
  across the bottom of the screen, zero while it is down), with `Changed`
  and `GetPropertyChangedSignal` firing as it moves. On a simulated console
  `PreferredInput` reads `Gamepad`; touch devices already read `Touch`,
  with `TouchEnabled` true and `MouseEnabled` and `KeyboardEnabled` false.
  Roblox's own CoreGui reads the real service, so it still picks its UI by
  the real values. Checked in Roblox's engine (a Studio playtest with the
  stand-in switched on); not yet run end to end through Sober, since Play
  had no working Open Cloud key that day.
- [x] **Controller Emulator** (`rbx_play::gamepad`,
  `shell/controller_emulator`; Test › Controller): Studio's widget,
  Generic Gamepad, PS4, PS5, Xbox and Generic Handheld, drawn with the
  editor's own shapes, with clickable buttons, draggable analog sticks and
  triggers, keyboard forwarding while the window has focus (WASD / IJKL
  sticks, arrows D-pad, Space/F/R/T face buttons, Q/E bumpers, Z/C
  triggers), and a per-device mapping editor (Save, Restore Defaults,
  taken keys moved with a warning) persisted in
  `controller_emulator.json`. No script API can fabricate gamepad input,
  so the pad is a Linux uinput device carrying the kernel drivers' own
  names, USB ids and evdev layouts (`xpad` 045e:028e, `hid-playstation`
  054c:09cc and 054c:0ce6), connected while the window is open during
  Play; a Play started with it open (or "Prepare every Play" on) sets
  Sober's `allow_gamepad_permission` and runs it with `--device=input`.
  When `/dev/uinput` isn't writable the window says why and gives the
  udev rule. Linux only; live pickup by Sober not yet tested (see the
  planned item).
- [x] **Controller Emulator: the pad drives a real Play** (2026-10-28):
  Sober reads the uinput pad fine (SDL3 inside its sandbox, without udev,
  sees an Xbox 360 Controller and every press), but drops a pad's input
  while its window lacks the keyboard focus, ignoring
  `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS`, and using the emulator window
  takes the focus. The emulator now sends the embedded client a synthetic
  `FocusIn` before each change of the pad (`Embedded::lend_focus`), so the
  client keeps reading it while the emulator keeps the keyboard. Measured
  on Xephyr with Sober joined into the sandbox place: focus elsewhere,
  nothing moves; with the `FocusIn`, the stick walks the character, A
  jumps it and Roblox's gamepad cursor shows (touch mode on or off)
  (`docs/research/play-sandbox/device-simulator.md`). Windows: the pad is
  a ViGEmBus Xbox 360 or DualShock 4 target (PS5 too, ViGEmBus has no
  DualSense), through `ViGEmClient.dll` loaded at runtime from beside the
  executable, never shipped. **UNTESTED**: it was compile-checked for
  Windows, never run.
- [x] **Server Authority, editor side (Studio Beta, announced 2026)**,
  checked against the Creator Hub's `projects/server-authority` page. It is
  a workspace mode, not an editor feature: `Workspace.AuthorityMode = Server`
  turns on client prediction, misprediction detection and rollback with
  resimulation, and sets five companion `Workspace` properties in one go.
  The embedded API dump already carries all of them (`AuthorityMode`,
  `NextGenerationReplication`, `PlayerScriptsUseInputActionSystem`,
  `UseFixedSimulation`, `StreamingEnabled`, and `SignalBehavior`, which a
  file saves as `SignalBehavior2`), and the Properties panel lists them
  under their dump categories (`NotScriptable` hides nothing). Shipped:
  - Setting `AuthorityMode` to `Server` writes the five companions
    (`NextGenerationReplication`, `PlayerScriptsUseInputActionSystem`,
    `UseFixedSimulation` Enabled, `SignalBehavior` Deferred,
    `StreamingEnabled` on) in the same undo step. Switching back to
    `Automatic` leaves them as they are; the docs do not say Studio reverts
    them.
  - On a `Server` place the Attributes section states the replication
    limits (first 64 attributes, names and string values of 50 characters
    at most) and flags each attribute a predicted instance will not
    replicate, with a warning line.
  - Play on such a place writes one Output info line: prediction and
    rollback run in the real client and server, so playtest results are the
    real engine's, and the Network Simulator shapes real UDP traffic.
  - Sandbox audit of the probe and mirror Luau: the mirror batches
    `DescendantAdded`/`DescendantRemoving`/`Changed` into sets flushed on a
    timer and re-checks the tree at flush time, so `SignalBehavior =
    Deferred` (handlers run late, possibly after the instance moved again)
    changes nothing; the editor-side `LiveTree` already tolerates a child
    before its parent and an unknown id. Under `StreamingEnabled` the
    client tree holds only what streamed in, the mirror never assumes a
    part exists (it walks `GetChildren` and listens for additions), and an
    edit aimed at an instance that has streamed out now fails with "(it may
    be streamed out)" rather than a bare "not in the client tree". The
    probe's own modules live in `ReplicatedStorage`, which is not streamed.
    Nothing in the probe depends on `Heartbeat` ordering (it only counts
    beats for the server FPS metric).
  - Not yet live-tested: Play on an `AuthorityMode = Server` place through
    Sober (the probe, live tree, stats and the new Output line). Whether
    the server `fps` metric (a `Heartbeat` count) stays meaningful under
    `UseFixedSimulation` is likewise unchecked.

### Local Run (`rbx_sim`, `rbx_lua::server`, `shell::local_run`)
Our own Roblox runtime, written from scratch. It graduated out of Beta
Features in 0.3.0 and is always on, and since 0.3.4 it's what Play starts
(the legacy Sober / Roséline client stays a Settings choice until 1.0.0). Nothing in it is copied or translated
from Roblox code: behaviour is measured against a real server and client
and written down as goldens. Plan and status in
`docs/research/local-run/PLAN.md`.
- [x] **Play, Play Here, Run and Server & Clients** in the Test tab, the
  Test menu and on Studio's keys (F5, F8, F7, Shift+F5 to stop): the place
  plays in the 3D view with no Roblox client, Play Here puts the first
  character where the camera is (measured in Studio 0.748), Run is the
  server alone, Server & Clients is a server plus 1 to 8 players in
  detachable tabs. Collaborators join a run as players over the co-edit
  room. The MCP tools (start_stop_play, execute_luau on Client and
  Server, the tree tools, character_navigation and the keyboard and
  mouse tools) work on it too.
- [x] **Runtime**: a server VM and a client VM per player on Luau 0.750
  with Roblox's flags, Deferred signals, Roblox's wait and timeout rules,
  our own replication (FilteringEnabled, ordering, network ownership,
  RemoteEvent/RemoteFunction argument rules), StreamingEnabled.
- [x] **Big maps in Play (local)**: the client view draws through the
  editor's culling (`renderer::cull`), shadows included. A mesh part that
  streams out and back in draws its mesh again rather than its box. Each
  client keeps its streaming units between looks (`streaming::Units`),
  walking Workspace again only when the tree changes shape, and name
  labels start from the simulation's Humanoid list. `examples/bench_view`
  in `rbx_sim` times the view from four sides. Far meshes stay at LOD 0:
  the real client still drew a 3,500-triangle mesh at full detail 670
  studs away, though the `RenderFidelity` docs give 250 and 500 stud
  steps. `Model.LevelOfDetail` StreamingMesh and SLIM need Roblox's
  cloud-baked meshes, which a local place doesn't have.
- [x] **Physics and characters**: Rapier stepped at Roblox's adaptive
  rates, contacts, constraints and movers, terrain collision and water,
  unions through `rbx_csg`; Humanoids (R6 and R15, walk, jump, climb,
  seats, swimming, death), avatars (yours when signed in, cached offline,
  the Rig Builder noob otherwise), our own PlayerModule and Animate.
- [x] **Game API**: 92% of the members game scripts can reach (functions
  93%, events 93%, properties 92%), counted from the API dump in
  `docs/research/local-run/COVERAGE.md`. What's left is mostly Studio's
  importer, test runner and debugger classes and Roblox-side services
  (feature matching, web streams, queues). The Command Bar has every
  `LocalUserSecurity` member real Studio's reaches (47 of 71; the rest is
  `IXPService`, which Studio's Command Bar can't get either). DataStores and MemoryStore are
  live online and local offline, with a read-only guard for real games.
- [x] **Conformance**: about 3,500 goldens recorded from a real server and
  client (`docs/research/local-run/CONFORMANCE.md`), 56 rows still off,
  re-recorded weekly by `scripts/rerecord-goldens.sh`; a daily watchdog
  files what a new API dump adds.
- [x] **Look and sound**: lighting, sky, materials, shadows and particles
  fitted to the real client (mean ΔE 1.55 over 76 scenes in
  `crates/rbx_viewer/fidelity`), runtime GUI with a clean-room core GUI,
  3D sound, video and text-to-speech.
- [x] **Escape menu Settings, like the real client**: Audio, Chat &
  Language, Display & Graphics and View & Controls with the client's rows,
  wording, sizes and colours (measured side by side with the real client),
  mouse, keyboard and gamepad navigation. Every row works in a run: volume
  and output device, Fullscreen, Performance Stats, MicroProfiler, Graphics
  Quality on our quality levels, Maximum Frame Rate, camera and movement
  modes, sensitivity, inverted camera, Shift Lock, People's Names, text size,
  background transparency, reduced motion, UI navigation (`\`) and Game
  Language over the place's localization tables, all through
  `UserGameSettings` and `GuiService`, saved per user. Voice chat,
  translations and badge visibility need Roblox's servers and say so.
- [x] **Emotes menu, like the real client**: the wheel on `.` (measured on
  Sober and the macOS client: size, slots, pictures, hover, text, the R15
  and unavailable notices, no animation), the signed-in player's equipped
  emotes from the avatar API (cached) or the game's own, picks by click or
  1 to 8, movement closing it and ending the emote, the top bar menu
  button's dropdown with its Emotes entry (Select, A and the D-pad on a pad),
  the left stick, A and B on the open wheel, `GuiService`
  `EmotesMenuOpen`, `SetCoreGuiEnabled(EmotesMenu)`, `UserEmotesEnabled`,
  `Humanoid:PlayEmote` (conformance test `Emotes`).
- [x] **Character sounds**: our own `RbxCharacterSounds`, measured on the
  real client (conformance test `CharacterSounds`): footsteps, jump,
  landing, falling, climbing, swimming, splash, getting up and death, the
  falling, landing and splash volumes following the speed. A place's own
  script replaces it. The files come through the `rbxasset://` chain, the
  death sound through Roblox's catalogue upload of it.
- [x] **Local Run loudness and panning like the real client**: measured on
  Sober at six Volume steps (a straight line) and across the pan range,
  equal power panning with no boost, 2D stereo files as they are, 3D stereo
  folded to one channel, for Sound and the Audio API alike.
- [x] **Falling into water like the real client** (conformance test
  `WaterEntry`): the fall keeps its speed until the root is in, R15
  swimmers stop harder than R6 ones, a swimmer bounces off a pool's bottom
  and keeps swimming, and swimming out the side gets up and falls.
- [x] **Swimming like the real client** (conformance test `SwimMove`):
  Move's vertical part dives and climbs, the camera steers in 3D, the root
  leans into the stroke, swimmers turn faster, an R6 glides to a stop, Jump
  held under water rises, and jumping out only works near the surface.
  Jump held from deep hops out like Roblox's, an R6 stands on a shelf it
  stops over, the R6 jump-out state sequence and the 3 stud ledge match.
  Still off: the 1 stud ledge (the colliders don't tilt with the lean),
  the R15 3 stud ledge's second hop, steering up at 45 degrees, level
  swim drift, and the R6 24 stud drop's bottom bounce.
- [x] **Underwater look** (fidelity refs recorded in Roséline on the Play
  sandbox): fog in `WaterColor` that closes in with `WaterTransparency`,
  and the surface seen from below. Roblox has no built-in underwater
  muffle (games add an `EqualizerSoundEffect` themselves), so neither do we.
- [x] **Terrain a script fills at run time shows in every Local Run view**,
  Play and Server & Clients alike, including a fill on the server's first
  frame before anyone joined, clears and material swaps, re-meshing only
  the chunks that changed.
- [x] **Orthographic Play camera**: with the Orthographic Camera beta on, a
  game camera set to Orthographic draws flat over black, and
  `WorldToViewportPoint`/`WorldToScreenPoint`/`ViewportPointToRay`/
  `ScreenPointToRay` project per `OrthographicMode` (measured in Studio
  Play 2026-11-25: rays start on the 0.1 stud near plane and run down the
  look vector, `OrthographicSize` spans the named axis). With the beta off
  the `ProjectionType` write is ignored, like Studio. `DiagonalFieldOfView`
  reads `2·atan((1 + aspect²)·tan²(FOV/2))` (Studio squares the tangent,
  checked at two aspect ratios) and `MaxAxisFieldOfView`
  `2·atan(max(aspect, 1)·tan(FOV/2))`; writing either sets `FieldOfView`.
- [x] **Debugging a run**: Remote Inspector (calls per player with
  arguments, size, rate and the firing script, flagged over Roblox's
  limits), Leak Finder (connections never disconnected, nil-parented
  instances, growing tables), MicroProfiler and ScriptProfiler, the
  Network Simulator over the run's own link.
- [x] **Integration tests**: `*.integration.spec` files run from
  `rbxlua test` on a fresh server with clients (add and remove players,
  act, run for, wait until, eval on a client), seeded, with the same JUnit
  output (`docs/testing.md`).
- [x] **Bot players for load tests**: `rbxlua loadtest` and the Load test
  dock drive scripted players that walk, jump, click and fire remotes,
  watching server step time, memory and DataStore calls.
- [x] **Record and replay**: a run saves a `.rbxnrec` and replays it with a
  per-frame hash, so a replay that drifts says where. File › Open, a drop
  or the command line opens a `.rbxnrec` in a read-only window of its own
  over a copy of the place it started from, replaying at once.
- [x] **Offline**: Test › Offline packs a place's meshes, textures,
  sounds, animations and packages; with them a run needs no network.
- [x] **`EditableMesh` and `EditableImage`**: every `AssetService`
  constructor (`CreateEditableMesh`/`Image`, the `Async` ones from an asset
  id, an object or DataModel content, `CreateMeshPartAsync`, which stays
  local, and `CreateDataModelContentAsync`), every vertex, face, normal, UV,
  colour, bone and FACS method, the batch calls, queries and raycasts,
  EditableImage's pixel buffers and draw calls with every supported
  `ImageCombineType`, and the client memory budget. Ids, error messages and
  results checked against goldens from a real Roblox server and client. The
  viewport redraws what a script changes, in Play (local) and in the command
  bar and plugins (no beta needed there, Studio has them in Edit too, and
  fixed-size meshes grow in Edit like Studio's). OpenArena's MD3 models
  render and animate. The asset ownership check is real (the signed-in
  user, the groups their key manages and the experience owner, from Open
  Cloud, kept on disk for offline), `ViewportFrame`s draw their meshes,
  textured Neon and see-through MeshParts draw like Studio, and the event
  re-entrancy cap only counts a handler firing its own event. An opaque
  textured MeshPart shows its image's own colour where the image is clear
  (only an R15 body part shows its Color there), and a see-through Neon part
  draws at Studio's brightness with no glow, both measured in Studio 0.748.
  Every other see-through part mixes over the scene in the square root of
  radiance like the real client (a Transparency ramp over black and grey
  walls, measured in Sober, the `see_through` fidelity scene).
- [x] **Server Authority** (`Workspace.AuthorityMode = Server`), checked
  against the ServerAuthority conformance test recorded on Sober (Play
  sandbox, four recordings, one of them behind 50 ms each way through the
  Network Simulator's shaping). The server runs every player's character
  from the inputs their client sends for each frame (its controls and its
  `InputAction` states); a client runs ahead of the server by its uplink
  plus 3 frames (the real client was 4 to 10 frames ahead over a 1 to 2
  frame round trip, 11 behind 50 ms each way), predicts its character and
  the loose assemblies near it, keeps its recent frames, and when the
  server's state for a frame differs it goes back to it and replays the
  frames since with their inputs. Like the real client it does that
  without telling scripts: no `Rollback`, no `Misprediction`, no bound
  function run again, for a server script's teleport, a server-only
  binding's change or a client-only push (which shows at once and is put
  back). The Network Simulator's latency, jitter and loss set the lead, so
  the effect shows in Play. Scripts get `BindToSimulation` (frequency,
  priority, disconnect, run between `PreSimulation` and `PostSimulation`
  reading the step's start time), `GetPredictionStatus` (a client's
  predicted assembly roots, models and humanoids `Predicted`, the rest
  `None`; the server's characters and anchored parts `Authoritative`,
  loose parts `None`), `SetPredictionMode` (`On`, `Off`, `Automatic`, a
  no-op on the server), and the network ownership API errors like Roblox's.
  A bound function may read anything, write only Simulation Access
  properties of instances in the DataModel and call anything but
  `ServiceProvider`'s methods, with Roblox's error texts. Under Server
  Authority the default controls move the character in the simulation, so
  a `Humanoid:Move` from a render step does nothing, as measured. Three
  more goldens cover the rest. PredictionRadius: the radius is a sphere
  around the character's root that starts at nothing, grows 4 studs a
  second up to 32, then 5% a second up to about 988 (the real client
  stopped between 984 and 992), held once the simulation step costs about
  5 ms and cut by 30% a second at 8 ms or more, judged once a second on
  bound functions, physics and replays (render work doesn't count).
  PredictedAttributes: SetAttribute errors past 64 attributes, past 1024
  bytes, on names and string values over 50 characters, on every instance,
  with Roblox's texts; a place's own attributes lose long text, what's
  past 1024 bytes and then all but the last 63 as the game starts (the
  Attributes section says which); a client-only write is put back.
  InstanceStitching: what `Instance.new`, `Clone` and the new
  `Instance.fromExisting` make in a bound function on a client stands
  until the server's state for that frame comes, then the server's copy
  arrives and the client's own goes in the same frame, or it just goes if
  the server made none. The Server Authority visualizer is in Local Run
  (Ctrl+Shift+F6, with the timeline on Ctrl+Shift+I and stitching on
  Ctrl+Shift+S, boxes, labels, pause and scrubbing); Studio's sort,
  resimulation compensation, pre-rollback and post-resim boxes, hover and
  non-spatial toggles aren't, since what they show can't be seen from
  outside. Not matched: the radius thresholds are our own step costs,
  not Roblox's, so a game that's slow here shrinks it at its own pace;
  the stitch id is ours (class, source, frame and call order per script),
  Roblox's isn't documented.
- [x] **The session runs on its own thread**: the server, the clients
  and their Luau VMs are made and stepped on a `local-run` thread
  (`shell::local_run::worker`), and the editor only posts jobs to it and
  shows the frames it answers with: the shown peer's changes as
  `rbx_dom` snapshots, a whole tree when a view switches, output, sound,
  the docks' figures (`shell::local_run::frame`). Play on Gluttany went
  from a 214 ms hitch at start, 182 at the join and 494 when the map
  reaches the client to 40 at most. Not moved: building a Server &
  Clients window's renderer, which is still on the editor's thread.
- [ ] 📋 **Still open**: the off conformance rows (buoyancy, terrain
  edges, BallSocket drift, jump apex; pathfinding is down to one cost that
  depends on where Roblox's navmesh tiles fall), plugins inside a run, and
  `ControllerManager` character controllers.

### Platform
- [x] **Sign in with Roblox, no API key** (`rbx_cloud::session`): the
  first run is one Quick Log In step (code, link, QR) and every feature
  that used the Open Cloud key goes through the signed-in session now:
  Home's games and groups, opening, saving, version history, game and
  place settings, voice, server restarts, inventory, Toolbox search and
  insert, uploads (decals, meshes, Freeze, Figma, UGC), avatars, Local
  Run's web reads, Team Create joins. One auth layer does CSRF and its
  retry, surfaces Roblox's challenge and 2-step answers, notices expiry
  and brings sign-in back, and only ever attaches the session to https
  `roblox.com` hosts. The session lives in the OS keyring only, per
  account, and sign-out wipes it everywhere. A key an older version
  stored is offered for removal, not deleted, while the routes below
  still need it.
- [x] **Publishing live, data stores and memory stores signed in**:
  moved onto the routes real Studio uses, watched from Studio's own
  traffic on the sandbox places: the Assets user-auth PATCH with
  `published`, gamepersistence v2 (standard) and v1 `sorted` (ordered),
  which need the place header and Studio access to API services, and
  `ums-service/studio` for sorted maps and queues. That last one is the
  experience's Studio memory store, kept apart from live servers' (no
  signed-in route reaches those), so the window and Local Run say so.
- [ ] **Key-only routes left**: MessagingService's publish (Studio only
  sends it from a game server, over the server's own credentials) and
  Luau execution. They still read `RBX_API_KEY` or the old stored key,
  with no key UI.
- [x] **Offline mode** (`rbx_net`): every outside request goes through
  one gate, which refuses at once while offline (no network detected,
  Settings › Account's switch, or `RBX_NATIVE_OFFLINE=1`) and re-probes
  when a request fails to connect; a title bar pill shows it. Checked with
  the whole editor under `unshare -n` on 2026-11-25: startup, Home, My
  Games, Free kits, Rig Builder, plugins and Play (local) work from the
  cache; Creator Store searches, plugin installs and the key check say
  they're offline.
- [x] **Offline: grey out what can't work**: every command that needs
  Roblox (Save/Publish to Roblox, Publish All, Link to Roblox Place,
  Version History, Game Settings, Data Stores, the imports, Upload Item,
  Reimport, and Home's downloads, New experience, Add by link, Configure
  and Archive) is greyed out with "You're offline" in the menus, ribbon,
  command palette, Explorer menu and Home, and the MCP tools that call
  Roblox refuse at once. All of it comes back live with the network.
- [x] Linux (X11), the daily-driven target.
- [x] Windows: asset cache and settings now fall back to
  `%LOCALAPPDATA%`/`%APPDATA%` when no `XDG_*`/`HOME` is set; the
  rendering/editor stack (`wgpu`, GPUI Kit) is cross-platform by
  construction. Never built on a real Windows machine yet, see
  the Windows items below.
- [x] Windows-native texture fallback, when `setup.rbxcdn.com` cannot
  serve an `rbxasset://` file (offline, or absent from its packages),
  `rbx_assets` reads it off a Roblox/Studio install on the same machine:
  every `%LOCALAPPDATA%\Roblox\Versions\version-*` folder, newest first,
  looking in `content\`, then `PlatformContent\pc\`, then
  `PlatformContent\pc\textures\`. The last two are not optional: a real
  install keeps the default skybox panels (`sky\sky512_*.tex`) only under
  `PlatformContent\pc\textures\sky\` (checked against a real Studio
  install), so `content\textures\` alone would still have left a place with
  no `Sky` black when offline. The CDN stays the primary source; this is
  tried after it and the Sober fallback have both failed, and never writes
  to or installs anything. What it reads is deliberately not kept in the
  asset cache either: that cache is keyed by path alone, so a copy taken
  from an old version folder would otherwise become the permanent answer
  for that path once the CDN is back. The path comes from a place file, so
  unlike the zip-backed fallbacks it is refused outright when it contains
  `..`, `\`, `:`, an empty or `.` segment, a root or drive prefix, or a
  Windows device name (`NUL`, `CON`, `COM1`…), rather than handed to the
  filesystem.
- [x] A first real build on Windows, and CI coverage for it, every
  change now runs `cargo clippy -D warnings`, `cargo build` and
  `cargo test --workspace` on `windows-latest`
  (`.github/workflows/ci.yml`). The workspace compiles and its tests pass
  there. What that job cannot answer is anything about the editor
  *running*: it is headless, so no window, GPU surface or input path has
  been exercised on Windows. Launching the editor there is still open.
- [x] Daily API-Dump sync (`.github/workflows/sync-api-dump.yml`).
- [x] The viewer in a browser, `rbx_viewer` builds for
  `wasm32-unknown-unknown` (`scripts/build-web.sh`) and runs on WebGPU
  with the same renderer, streaming loader, legacy-union booleans,
  fallbacks, quality levels (`Automatic` included) and camera controller
  as `rbxview`, plus a read-only Explorer (Studio's service order and
  default filter, shared through `rbx_viewer::services`) and Studio's
  click selection (`pick::from_click`, now shared with `rbxstudio`).
  Switches for GUIs, local lights, shadows, bloom, colour correction,
  decals, materials, particles, beams, trails and the development GUI.
  Roblox's CDNs send no CORS headers, so a page cannot fetch assets
  itself: `rbxview --serve` hosts the page and resolves assets for it
  through the same cache, anonymous delivery, Open Cloud key and
  `rbxasset://` content as the desktop tools, on loopback only. What it
  shares with the desktop build is verified against it: a close-up of a
  union-heavy place differs from `rbxview --screenshot` by 0.24/255 on
  average, the overlay chips aside. Two things it needed that the native
  build had silently: WGSL's derivative-uniformity check, which a
  browser's compiler enforces and naga never did (turned off per module in
  `gpu::shader`, which is what native already got), and a fallback when a
  GUI shapes text before any font face exists (no system fonts in a
  browser). Rebuilding the material arrays after a pack streams in now
  copies every layer the old arrays already hold on the GPU instead of
  mip-mapping it again on the CPU, about a second per landing in the
  browser, and a real cut to every native swap-in too.
  Not there yet: WebGL2 (the renderer needs storage buffers and compute),
  threads (union booleans and decodes run on the page's one thread), and a
  size diet (the wasm is ~10 MB, mostly the embedded API dump).
- [x] Mouse capture in the free-flight camera, a Win32 backend beside the
  X11 one in `pointer_lock::server`: `ShowCursor` hides, `SetCursorPos`
  warps back to the viewport centre after every move. No `ClipCursor`:
  GPUI already `SetCapture`s on button press, so moves keep arriving
  between warps. Type-checked for `x86_64-pc-windows-msvc` and built by
  the Windows CI job, but not yet driven on a real Windows desktop.
- [x] A job that rebuilds against the current Studio version and
  compares parsed output to reference dumps, to catch a format drift
  before a user does, the nightly API-dump sync now runs
  `rbx_parser_cli`/`rbx_reflection`/`rbx_lua`'s tests with Studio's newest
  dump embedded before committing it, including a golden comparison of
  every fixture's `rbxdump` output against `assets/tests/dumps/`. A
  failure blocks the commit. Ceiling: the fixtures are old saves, so this
  catches reflection drift (renamed/dropped enums, defaults), not a new
  binary chunk that only a fresh Studio save would contain.
- [x] macOS build CI, a `macos-latest` job beside the Windows one:
  clippy, build and test. macOS is a supported target now, tested on
  Apple Silicon; the job keeps it from breaking between test runs.
- [x] Releases and an auto-updater. A `v*` tag runs
  `.github/workflows/release.yml`: it fails unless the tag matches
  rbx_studio's Cargo.toml version and CHANGELOG.md has notes for it, builds
  Windows, macOS and Linux with `RBX_NATIVE_RELEASE` set, packs
  `rbxstudio-<version>-<target>.zip`/`.tar.gz` (an ad-hoc signed
  `RbxNative.app` on macOS, with its icon) with the README, a cargo-about
  `THIRD-PARTY-LICENSES.html` and `THIRD-PARTY-EMBEDDED.txt` (luau-lsp,
  cloudflared, slirp4netns and the GPL/LGPL source offer), writes
  `SHA256SUMS`, signs it with minisign and publishes the Release.
  `crate::updater` reads it: at launch a background check of the latest
  non-prerelease, then download, signature and SHA-256 check, and a swap so
  the next launch runs the new version and says "Updated to vX.Y.Z" with a
  link to the notes. Linux and a bare macOS binary rename over the running
  file, Windows moves the running exe to `rbxstudio.old.exe` (deleted on
  the next launch), a macOS bundle is swapped whole. Off in a Flatpak, when
  the install folder isn't writable, and in any build without a release
  version; Settings › Files & recovery › Updates has the switch and Check
  now. Tested end to end on Linux against a local mock of the releases API
  (`RBX_UPDATE_API`), tampered package refused. The Windows rename dance
  and the macOS bundle swap are unit tested as file logic only, never run
  on a real Windows or Mac. The workflow hasn't run on a real tag yet, but
  `gh workflow run release.yml -f dry_run=true` runs all of it except the
  Release (the packages come back as a workflow artifact): it went green on
  2026-11-03, `SHA256SUMS` verified against the updater's public key, the
  Linux binary needs glibc 2.35, and the embedded luau-lsp 1.70.0 and
  cloudflared 2026.10.0 match the Flatpak's. The macOS icon is in the
  signed bundle but nobody has looked at it on a Mac yet.
- [x] A Flathub-ready Flatpak, `packaging/flatpak/`
  (`io.github.chteau.rbx_native.Editor`, Freedesktop 26.08). Builds offline
  from source: `cargo-sources.json` for the workspace, luau-lsp from its tag
  with CMake, cloudflared from its tag with Go modules from
  proxy.golang.org, and `RBX_BUNDLE_PROGRAMS=0` so `rbx_studio/build.rs`
  embeds nothing and the editor finds those two on `PATH`. Permissions are
  Wayland/X11, `--device=dri`, network and Discord's IPC socket; files,
  keyring (oo7 over the Secret portal), `roblox://` and screenshots go
  through portals. No `org.freedesktop.Flatpak` talk-name, so what needs
  the host degrades with a message (`rbx_play::sandbox::is_flatpak`): Play
  opens Sober through OpenURI without the device/controller options or
  exit tracking, the Linux network simulator, the controller emulator and
  update planning's systemd timer are off, and Vinegar/Sober installs
  aren't read. Figma sign-in isn't in it (the secret can't be in a public
  manifest). The `flatpak` workflow builds and lints it on PRs that touch
  packaging. Not done yet: the Flathub submission itself, which waits for
  a tagged release.
- [x] **Credits for the free assets we ship.** `CREDITS.md` lists every
  third-party font, icon set, 3D model source, built-in data set and
  embedded program, plus the projects ideas came from: owner, link,
  licence, whether the credit is required, and what it's used for. It's
  generated from `assets/credits.toml`, which Help › About RbxNative
  (Settings' About page) also reads, and a test keeps the two in step.
  Every package (release zips and tarballs, the AppImage, the Windows
  setup, the macOS app, the Flatpak and test builds) carries `CREDITS.md`
  and a `licenses/` folder with the texts that have to travel with the
  files (the fonts' OFL, Lucide's ISC, Twemoji's CC BY 4.0, Loren's and
  Promise's MIT, csg.js and rbx-dom's MIT). Free kits model cards name
  each model's own artists.

### Collaboration (`rbx_presence`)
- [x] **Live co-editing between rbx-native editors, and with Studio
  through the Team Presence plugin (beta)**: edits travel as operations
  through the hosted presence relay's op log, end-to-end encrypted like
  presence itself (HKDF from the place secret → ChaCha20-Poly1305; the
  plugin's Luau implementation was checked against the shared test vectors
  inside Studio 0.743). Instances by `UniqueId` (paths for Studio, which
  cannot read it), last-writer-wins per property on a Lamport clock, script
  text merged three ways, remote edits undoable as steps of their own, and
  a late joiner replays the log. Live-tested between two rbx-native editors
  and between Studio and rbx-native on a real place; see
  `crates/rbx_presence/README.md` for what was and was not verified.
- [x] **Native Team Create keeps up with Studio releases (`rbx_tc`)**: the
  join picks the live Studio release's handshake values (clientsettings) or
  the newest it has, the values come from `crates/rbx_tc/builds.json`
  fetched from `dev` at join time (cached, compiled-in fallback) so a new
  release needs a JSON entry instead of an app release, a refused handshake
  retries once with the newest values and on a newer release says Roblox
  updated the handshake, an eviction by the same account elsewhere (`0x114`)
  opens Studio's "Multiple Sessions Detected" box (Studio's wording, our
  dialog) with Rejoin and Close, and the daily watchdog keeps a `team-create-watchdog`
  issue open while live Studio has no values. Checked with real Studio on
  the same account: Studio shows "Multiple Sessions Detected" (RCC-276)
  when RbxNative takes its session, and RbxNative says so after joining
  when the account was already in the session.

## What's planned

### Script authoring: the biggest real gap
- [ ] ⚠️ **Inline AI code completion**, matching what real Studio calls
  **Code Assist** (`studio/script-editor.md`), suggests a line/block of
  code inline as you type or pause, distinct from `luau-lsp`'s
  diagnostics/autocomplete above. Explicitly not attemptable as *Studio
  parity*: Roblox's version is backed by a model Roblox trained and hosts
  itself, nothing this project has access to. A workaround exists in the
  same shape as the Material/Texture Generator item under
  [Possible via a workaround](#ai-content-generation) below, wire the
  editor's completion request to any third-party or
  locally-hosted code-completion API instead, but that's a distinct,
  lower-priority idea worth its own decision on which backend (if any),
  not a default this project should ship opinionated about.

### Editor
- [ ] 📋 **The MCP server's AI generation tools and the package flag**:
  `generate_mesh`, `generate_material`, `generate_procedural_model`,
  `segment_mesh` and `generate_texture` are listed with Studio's schemas
  and check their arguments, then refuse, because Roblox runs that
  generation only for Studio and no public API reaches it
  (`wait_job_finished` never finds a job for the same reason).
  `insert_asset` always answers `isPackage: false`, since Open Cloud does
  not say whether an asset is a package.

- [ ] 📋 **Update planning: live check and what's left**: the shipped beta
  has never talked to Roblox. Still to prove with a real key: that the
  `legacy-universe:manage` icon route accepts the experience's source
  language (its documented error 26 says it may not), that an image
  approved as a decal ahead of time makes the swap skip review, and that
  the OS helper fires and removes itself on Windows and macOS. Windows has
  no desktop notification yet. Later, the same plan could also restart
  servers onto the new version and send an in-game announcement through
  MessagingService.

- [x] **Accessory Fitting Tool** (Avatar › Accessory): pick a `MeshPart` or
  `Model`, Accessory or Clothing, the asset type and body scale, fit it on
  the test body, try it on Normal, Slender, Classic, Player and My Avatar
  bodies with the default animations, body scale sliders and other items
  layered on, then Generate writes the `Accessory` the way Studio's tool
  does (checked against its output on the same bow) and Upload Item takes
  it from there. Clothing gets `<item>_InnerCage` / `_OuterCage` made from
  the Mannequin's cages, an overlay with a nudge by region and the
  `WrapLayer` settings. The live check runs on every step.
- [x] **Cage-to-cage layered clothing fit**: garments pair their inner cage
  with the body cage by template UV and keep their clearance over it, layer
  over layer. Same jacket and pants on the same blocky bodies as real
  Studio: silhouette XOR 0.78 down to 0.12. `BindOffset` moves the fitted
  garment about the root part, like Studio; `Puffiness` and
  `ShrinkFactor` change nothing in Studio, so they change nothing here.
  The body and lower layers hide under the clothing by Roblox's own HSR
  data, like Studio: XOR 0.07 on the blocky bodies, 0.05 to 0.06 on the
  Mannequin.
- [ ] 📋 **UGC creator workflow, the rest**: the validator (now with
  Studio's schema, tag, attribute, Anchored, HSR, eyebrow/eyelash and shoe
  rules, matched against Studio 0.745), Import 3D's decimation past 20k
  triangles, Model upload, the dynamic head side (FACS checks, landmarks,
  Avatar › Face Preview) and the fitting tool above are done. The stock
  bodies' HSR assets did download and parse with an API key on 2026-10-28
  (all 44). Still not mirrored: Studio's cage coverage and distance
  numbers, the per-type cage UV regions and the eyebrow deform box (they
  need Studio's own fit of the item on its body), the server-side
  ownership checks, and whether Studio refuses an open mesh (no owned open
  mesh to try it on yet). Whether the Creator Hub turns an API-uploaded
  Model into an avatar item, and whether Roblox accepts cages made from
  the Mannequin template, can't be tested here: both need an account in
  the UGC program, and mine isn't in it. The upload fee, moderation and
  Marketplace publish have no documented Open Cloud endpoint, so the last
  step stays a handoff to the Creator Hub. Gap analysis, staged plan and
  what each stage was checked against in real Studio:
  `docs/research/ugc-creators/README.md`.

Asked for on the DevForum and not built yet (the whole pass, with what was
shipped or built and what can't be: `docs/research/devforum-requests/README.md`):

- [x] **Colour in Output, opt in**: Studio Settings › Explorer & Output ›
  Rich text colours draws a printed line's `<font color>`, `<b>`, `<u>`
  and `<s>` tags (the `RichText` label parser) instead of showing them;
  `<i>` is stripped but draws upright, the UI font has no italic face. Off by default, since a printed string is the game's own text
  ([Colors in the output window](https://devforum.roblox.com/t/colors-in-the-output-window/51196)).
- [x] **Insert parts anchored**: a Studio Settings › Explorer switch (also
  in the insert picker's `⋯`) that makes every inserted `Part`/`MeshPart`
  (ribbon tiles, Insert Object, the Explorer's `+`, a lone part or mesh
  from the Toolbox) start anchored
  ([Have parts anchored by default](https://devforum.roblox.com/t/have-parts-anchored-by-default-when-inserting-in-studio/347169)).
- [x] **Multi-line Command Bar**: Enter for a new line, the script
  editor's highlighting, and Ctrl+Enter to run
  ([Multiple Lines in the Command Bar](https://devforum.roblox.com/t/multiple-lines-in-the-command-bar/233343),
  [too hard to edit multiline code](https://devforum.roblox.com/t/it-is-too-hard-to-edit-multiline-code-in-the-command-bar/3013101)).
- [x] **Replace in every script of the place**, not only the open ones:
  the Find in Place dock (Ctrl+Shift+F, Ctrl+Shift+H), one undo step for
  the whole Replace All
  ([Ctrl+Shift+H to find and replace in all scripts](https://devforum.roblox.com/t/ctrlshifth-to-find-and-replace-in-all-scripts/35255)).
- [x] **Search the installed plugins** in the Plugins window: Manage
  Plugins opens with the cursor in a search field over the Installed tab,
  which filters as you type by name, creator (for store plugins) or kind,
  shows how many match, and says so when nothing does. Studio's Plugin
  Management window has no search at all
  ([search bar for plugin management](https://devforum.roblox.com/t/please-add-a-search-bar-for-the-plugin-management-window/2016337)).
- [x] **Select a locked part while holding a key**: Ctrl+Alt+click
  (Cmd+Option on macOS) selects a `Locked` part without unlocking it,
  Shift on top adds it to the selection; a plain click still passes
  through, as in Studio
  ([Allow selecting locked parts by holding a key combination](https://devforum.roblox.com/t/allow-selecting-locked-parts-by-holding-a-key-combination/977989)).
- [x] **Code folding in the script editor**, remembered per script between
  sessions. Block extents come from a `full_moon` parse (functions, each
  `if`/`elseif`/`else` branch, `for`, `while`, `repeat`, `do`, multi-line
  tables, comments and long strings), so a half-typed script still folds
  what parsed. Markers are Studio's filled triangles in the gutter, always
  shown, and a fold keeps its opener and closer line visible. Collapsed
  folds are saved per script on this machine (`script-folds` in the config
  dir, keyed like the graph layout) and only come back on a line that still
  opens a block with the same text. Find, Go to Definition and the debugger
  open a fold that hides their target
  ([Script Editor should save which folds are collapsed](https://devforum.roblox.com/t/script-editor-should-save-which-folds-are-collapsed-and-expa/31297)).
- [x] **Format Document with StyLua** in the script editor and the Command
  Bar, StyLua built in (Shift+Alt+F)
  ([Build stylua into Roblox Studio](https://devforum.roblox.com/t/build-stylua-into-roblox-studio/3645518)).
- [x] **An image's resolution** shown beside an image id in Properties
  (`512×512`), and the image itself with its size in that label's tooltip.
  Studio's Properties show the bare id with no preview or size. Every image
  property counts, by name (`Texture`, `Image`, the `SurfaceAppearance`
  maps, the skybox faces, ... and their `…Content` twins); the image comes
  the way the viewport gets it, the shared asset cache first, so one the
  place already shows costs no download, and a decal id is followed to its
  image the way Roblox does for `Image`/`Texture`
  ([Easier way of getting an image's resolution](https://devforum.roblox.com/t/easier-way-of-getting-an-images-resolution/4225605)).
- [x] **Search in Version History**, by date and by who saved it: a search
  box that matches every word against the version number, the date as
  listed (or its month's name), who saved it, its notes and its local
  label, beside Studio's All time / Today / This week / This month presets.
  Studio's own box only searches notes. A name for a version can only be a
  local label, Roblox stores none: the tag button on a row gives it one,
  kept per place in `version-labels.json` in the config folder. The search
  covers the pages loaded so far and says so, Load more reaches further back
  ([Version History needs naming, search, and folders](https://devforum.roblox.com/t/version-history-needs-naming-search-and-folders/4382404)).
- [x] **A Loren lint for scripts that index an instance by a name two
  siblings share**: `workspace.Part`, `["Part"]`, `:FindFirstChild("Part")`
  and `:WaitForChild("Part")` all hand back the first of the two in child
  order (checked in Studio), so which one you get changes when one is
  re-parented. Chains starting at `game`, `workspace`, `script`,
  `GetService` or a `local` alias are followed through the place; a
  property or method of the class wins over a child, like in Roblox, and a
  recursive `FindFirstChild` is skipped. Shows in Script Analysis and as
  squiggles (source "Loren", works without luau-lsp) and in `loren doctor`
  as a warning with file and line
  ([Warn when two instances share the same name](https://devforum.roblox.com/t/warn-when-two-instances-share-the-same-name-and-are-accessed-by-scripts/2698911)).
- [x] **Fullbright viewport toggle**: the Test tab's Fullbright tile, the
  Viewport panel's Camera section or Alt+L (Customize Shortcuts) draws
  Edit mode with flat ambient light and no shadows, renderer only,
  `Lighting` untouched and nothing saved
  ([Fullbright Option in Studio](https://devforum.roblox.com/t/fullbright-option-in-studio/4622596)).
- [x] **Preview button for `Sound`/`AudioPlayer`** in Properties, as Studio
  draws it: `SoundId` (an `AudioPlayer`'s `Asset`, or its older `AssetId`)
  opens onto a Preview row with play/pause and a rail that follows the sound
  and seeks it; a pause keeps its place. The asset comes through the shared
  cache like a texture, is decoded in pure Rust (`symphonia`: OGG Vorbis,
  MP3, WAV, FLAC) and plays at the instance's `Volume` (`crate::audio`):
  through the PulseAudio protocol on Linux (PipeWire speaks it, nothing to
  link), `cpal` on Windows and macOS. The Windows and macOS output has only
  been type-checked, never heard
  ([AudioPlayer should have Play button](https://devforum.roblox.com/t/audioplayer-should-have-play-button-in-properties-pane/3790735)).
- [x] **`plugin:SetClipboard(text)`** as an rbx-native plugin API addition:
  puts text on the system clipboard, and takes its argument like Roblox's
  own string parameters (nil errors, a number is its text, anything else
  warns and goes in through `tostring`). Studio doesn't have it, so a plugin
  for both checks for it first (`docs/plugins.md`)
  ([Allow Studio plugins to copy things to clipboard](https://devforum.roblox.com/t/allow-studio-plugins-to-copy-things-to-clipboard/638682)).
- [x] **FBX export** beside OBJ and glTF: File > Export as FBX… and the
  Explorer's right-click write one binary FBX 7.4 file with the instance
  tree, each part's mesh, UVs and normals, a material per surface with
  the textures packed inside and the part's colour baked in, at one stud
  to the metre. No skinned rigs, since the glTF export has none either
  ([FBX Exporting Option](https://devforum.roblox.com/t/fbx-exporting-option/231566)).

- [x] **Pre-publish check**: View › Pre-publish Check runs the Security
  Audit plus broken asset ids, deprecated calls, unanchored parts that fall
  at start, DataStore/MemoryStore calls outside `pcall`, mesh, union, part
  and instance budgets and streamed parts read without `WaitForChild`, each
  linking to where it is. Save/Publish to Roblox runs it first, and
  `rbxaudit --prepublish` does the same in CI. Rules in
  `docs/prepublish-check.md`.
- [x] **Free model kits in the Toolbox**: Poly Haven's CC0 models
  (public API, no key) browsed and imported in one click, scaled to studs
  with pivots set and a credit attribute; Kenney packs (CC0, but no
  automated downloads) added from a downloaded zip. Quaternius moved to a
  non-CC0 licence and Poly Pizza's API needs a key, so neither is listed.
  The MCP `import_model` tool lets an assistant pull a kit in itself.
  Shipped as the Toolbox's Free kits tab.
- [ ] 📋 **Blender integration, someday**: building with Parts covers
  modeling for now. Later, a live link to Blender (send a selection over,
  get the mesh back as a MeshPart, keep the two in sync) for anything
  Parts and CSG can't do.

### Platform
- [ ] 📋 **Android port of the whole app**: most of the people asking
  about RbxNative are on phones and tablets, so the full editor should run
  there too, not just a viewer. The renderer (wgpu on Vulkan/GLES) and the
  file formats port as they are; the big pieces are a GPUI back end for
  Android (or a touch shell around the same views), a touch-first layout
  (bigger hit targets, the docks as sheets and tabs, a gizmo you can drag
  with a finger, an on-screen modifier row for shortcuts), the Android
  Keystore in place of the OS keyring, the system file picker for places
  and models, and Play through Local Run since the Linux clients can't be
  embedded there. Plugins, luau-lsp and File Sync need their own check.

### Play / Test workflow
- [x] **Shareable bug repros**: the Playtests dock's Export repro… writes
  one `.rbxrepro` (the recording, the place or just its id and hash, the
  editor version and a note), which opens read-only in its own window with
  the session on the timeline and its errors, chat and marks in Output.
  Copy bug report puts a Markdown summary on the clipboard. Format in
  `docs/repro-format.md`. A Local Run `.rbxnrec` opens the same way, in a
  read-only window that replays it (see Local Run under "What's been
  implemented").
- Integration tests, the Remote Inspector, bot players and the Leak Finder
  landed with Local Run, see its section under "What's been implemented".
- [x] Play on Windows (RobloxPlayerBeta) and macOS: run in the 0.3.0
  Windows and Mac test rounds. Windows embeds the client through
  `SetParent`; on macOS the client keeps its own window and opens full
  screen (see Platform support in the README).
- [ ] 📋 **Network Simulator on Windows and macOS: never run**, neither
  shaper has run on a real Windows PC or Mac (only their platform-free
  parts are unit-tested, and a scripted pf/dnctl stand-in on Linux):
  WinDivert's address bit layout, driver loading under Secure Boot or
  Memory Integrity, the elevated helper reaching the editor's pipe, pf
  accepting `probability` and port lists on dummynet rules in the
  `com.apple/*` sub-anchor, and whether Roblox's anti-cheat reacts to
  either.
- [ ] 📋 **Device Simulator: what is still open**, known caveats of Play
  through Sober, measured live: a click reaches the game as `MouseButton1`,
  never a touch (no multi-touch), and Roblox's own UI chosen by
  `PreferredInput` (which stays `KeyboardAndMouse` on the real service) is
  not simulated; a virtual uinput touchscreen does not help, Sober drops
  X11 touch input (tried live). Roblox's thumbstick and jump button are
  stood in for by the probe's own, mouse-driven copies, and game scripts
  see the mouse as a finger (gestures included, on the service and on
  GuiObjects) and the wheel as a pinch or rotation, and a drag over the
  world turns the camera. A second Play in one editor session crashed
  GNOME Shell on X11 once, on the real desktop, when the second client was
  reparented (mutter 46.2 assertion), although the window was already
  withdrawn from the window manager first. It did not happen again in GNOME
  Shell 46 (mutter 46.2) nested in Xephyr: three Sober windows in a row,
  on its home screen and in a game, embedded into the editor and dropped
  again, no crash. That desktop session also had a uinput touchscreen
  attached; whether that matters is untested. The Android back button
  arrives as `KeyCode.Escape`. Also open: input modes on
  Windows, where RobloxPlayerBeta has no switch and no allowlisted FFlag
  gives one (whether injected synthetic touch makes `TouchEnabled` true is
  untested); a headset in Play (Sober has no VR; on Windows an OpenXR
  runtime such as Meta's XR Simulator might stand in, untested); a Play
  client larger than the 3D view, still refused: an XComposite capture of
  the client works under Mutter but costs 7 ms a frame at 1920×1044 and its
  input cannot be forwarded cleanly.
- [ ] 📋 **Controller Emulator: what is still open**: a real controller
  through Sober cannot be tried on the machine it was built on (none is
  plugged in), nor lighting the drawing from one. The editor's own Play
  with the emulator open was not run (the test session had no API key to
  publish with); the live run used the same embedding, pad and call from a
  harness. `GetLastInputType` was
  not read in the live run (the gamepad cursor showed and the stick and A
  moved the character; `examples/gamepad_demo.rs` logs it, for the next
  run through the editor's Play), and which `Enum.GamepadType` / button
  images each device gets is unmeasured. A client left in its own window
  (embedding failed) still loses the pad while the emulator window is
  used. The Windows back end (ViGEmBus) has never run: it needs Windows,
  the ViGEmBus driver and a `ViGEmClient.dll` built by the user, and
  whether RobloxPlayerBeta also ignores a pad while unfocused is untested.
  macOS (a DriverKit HID extension, which needs Apple's entitlements),
  Quest2/Quest3 (Sober has no VR runtime) and the TV Remote (the desktop
  client reads a remote's keys as a keyboard; Roblox maps them to gamepad
  keycodes only on Android TV) stay unbuilt.

### From Roblox's own Creator Roadmap (2026 fall update)

Roblox's [Creator Roadmap fall 2026 update](https://devforum.roblox.com/t/creator-roadmap-2026-fall-update/4880208)
(read in full on 2026-09-22) added 72 items after RDC 2026. Every one of
them is **announced, not shipped**: the date after each is Roblox's own
target, and the same post pushed 32 earlier items back, some by more than a
year. None of this should be built against a guessed property name. Where an
item brings a new class, property or enum value, the work starts once it is
in the API dump and a real place file carrying it can be read. Until then
these bullets hold the idea so it isn't lost. They are grouped by the part of
this project each one would touch, not by Roblox's headings. The items that
give a Studio replacement nothing to build are listed at the end, so it is
clear they were considered and not missed. On 2026-10-19 the Renderer and
GUI items were checked against API dump version-4f087c32742644ab and real
Studio: upgraded UI gradients and emissive `SurfaceAppearance` have shipped
and moved to "What's been implemented". Several others are in the dump but
not yet honoured by the engine, which each bullet notes.

#### Checked 2026-11-20: Studio 0.748, version-8d7a1009c17e4ff8

Everything that changed in the API dump between 2026-10-19 and 2026-11-20
was tried in real Studio (0.748.0.7481526 through Vinegar), not just looked
up: a property was written and read back, then drawn, collided with or
looked for in Studio's own UI. Being in the dump has meant nothing twice
now (the in-game orthographic camera and `UIBlur` last month), and it means
nothing for most of this batch too.

| Item | In Studio | Here |
|---|---|---|
| `HandleAdornment.DoubleSided` (Box, Cone, Cylinder, Sphere, Image) | **Live.** Defaults to off, which culls the back faces: from inside a `BoxHandleAdornment` it vanishes, a transparent one loses its far side, and a single-sided `ImageHandleAdornment` only shows to an eye its `LookVector` points at | Built |
| `Folder.ExplorerIconContent`, `Model.ExplorerIconContent` | **Live.** Explorer draws the image as the row's icon, a Properties row edits it, and `Folder.IconTint` doesn't tint it | Built |
| `Enum.PartType.Capsule` (value 5) | Inert. The enum takes it and `Shape` reads back `Capsule`, but the part draws as a block, raycasts and `GetPartBoundsInRadius` hit its box corners, and its mass is the box's. No beta switches it on | Draws as a block too, with the Output note |
| `Enum.EasingStyle.Bezier`, `Spring` | Inert. `TweenInfo.new` and `TweenService:GetValue` both throw "does not support Enum.EasingStyle.Spring or Enum.EasingStyle.Bezier", and `UIPageLayout.EasingStyle` turns either into `Back` | Nothing to build |
| `Lighting.LightAttenuationMode` | Inert. Writes read back, but a `PointLight` over a grey floor at night renders pixel for pixel the same in `Legacy` and `Realistic`, and Properties doesn't list it | Nothing to build |
| `ColorCorrectionEffect.ColorLutContent`, `ColorLutIntensity` | Inert. Neither an `EditableImage` LUT nor an image asset changes a single pixel (the same effect's `Saturation` does) | Nothing to build |
| 7 new `ImageCombineType` modes (Darken, Lighten, Screen, Overlay, SoftLight, HardLight, Difference) | Inert. `EditableImage:DrawImage` throws "the requested Enum.ImageCombineType is not yet supported" | Nothing to build |
| `SerializationService` | Inert. `SerializeValue` throws "not yet enabled" | Nothing to build |
| `FollowRotationBoneBehavior`, `FollowTwistBoneBehavior` | Locked. Creating one needs `InternalTest` | Nothing to build |
| `TestCoordinatorService`, `AppHandle`, `ParticipantHandle` | Inert. `GetService` returns nil | Nothing to build |
| `CollectionService:GetCollections`, `GetAllCollections` | `GetCollections(instance)` lists the enabled collections an instance is in, as a live server does; `GetAllCollections` needs `RobloxScript`. The Collections beta is off | See the betas below |
| `RunService.BindToSimulationParallel`, `BindToAnimationParallel` | Callable. Gameplay only | Local Run runs them (serially) |
| `Workspace.NextGenerationPhysicsSolver` | A `RolloutState` (`Default`), not a bool. Gameplay only. Played on and off in 0.751 (2027-01-02): a bounce and a slide come out about the same, joints under a heavy load stretch 0.001 studs instead of 0.006, and a light box stays under a heavy one instead of being squeezed out | Round-trips, and plays the same either way |
| `AvatarCollisionRules` hitbox, `BodyPartsCollidableOnDeath`, `TouchAndQueryDetectionMode` | Gameplay only | Round-trips |
| `AudioStreamReader`, `AudioStreamWriter` | Creatable. Nothing plays audio here | Round-trips |
| `WrapLayer` scale contents, `TargetShaping` | Readable, empty by default. Not checked against a real layered garment | Round-trips |
| `ScriptDocument` read-only reasons | Plugin API. Not checked | Round-trips |
| Custom terrain materials | Checked again 2027-01-02, out in 0.751: `SetMaterialSlot`, `GetMaterialSlot`, `ResetMaterialSlot`, 64 slots a voxel can name, saved in `Terrain.Materials` | Built: scripts, drawing, grass, raycasts, the terrain tools. Not yet: making a slot from the tools, and slots in a Team Create session |
| Asset Manager | Now one library: Recent and Uploads, then every inventory the account can reach (its own and each group's) in a sidebar, a search per inventory, back and forward, a filter and an Import button | Home › Assets has the inventory, each group's uploads, a search and Import, next to what the place itself uses. No Recent yet |

Studio's File › Beta Features on 2026-11-20, with "Auto-Enable Upcoming
Features" on (✓ = switched on for this account):

| Beta | What Studio says it does | |
|---|---|---|
| Animation Generation in Assistant | Upscale R6 animations or generate new animations in Assistant | ✓ |
| Animation Graph State Machines | Create state machines and use Luau expressions in animation graphs | ✓ |
| Auto-Reimport | A toggle to reimport an instance automatically when its local file changes | ✓ |
| AvatarAbilities Character Controller Library | A Luau character controller system, an extensible alternative to the Humanoid state machine, built on ControllerManager physics | ✓ |
| Collections | Query-based Collections through `CollectionService:CreateCollection`, tracking query results and per-instance callbacks | |
| CreateAssetAsync Lua API | `AssetService:CreateAssetAsync` and `CreateAssetVersionAsync` for uploading assets from Luau | |
| Face Capture | A "Face Capture" button in the Animation Editor that records your face onto an avatar | |
| If Local/Const Bindings | Luau named conditional bindings | |
| InputActionLabel | A UI instance that shows an `InputAction`'s preferred active keybinding | |
| Live Animation Creator | Import a 3D pose from a video onto an avatar in the Animation Editor | ✓ |
| Luau Exports and Cyclic Requires | Exporting values from modules and cyclic requires between them | |
| MaterialVariant Alpha Mode | `AlphaMode` on `MaterialVariant`s, plus an Opaque mode | |
| Mixed Content for CreateSurfaceAppearance | `SurfaceAppearance`s made at runtime from asset ids, DataModel content and `EditableImage`s | ✓ |
| New Studio Camera Controls (Updated) | Improved camera controls for Studio | ✓ |
| New Video API | `VideoPlayer` for videos on several surfaces, working with the new Audio API | ✓ |
| Next-Gen Draggers | Redesigned Move, Rotate and Scale draggers | |
| Orthographic Camera | Orthographic camera support, from `Camera.ProjectionType` | |
| Package Overrides | Local changes to a package link that override package updates | |
| Party Simulator | Testing Party API game logic in Server & Clients playtests | |
| Playtest Agent | An Assistant subagent for automated playtesting | |
| Prompt-to-Avatar | An avatar generated from a text prompt | ✓ |
| Remote Breakpoints | Debugging Team Test servers from Studio | ✓ |
| Scene Generation | A 3D scene from text and image prompts | ✓ |
| Server Inspection | A read-only view of the server while testing with your team | |
| SLIM Debug Tints | A SLIM debug tint mode in the Visualization Modes options | |
| Solid Modeling On Meshes | `MeshPart` support in Studio and in-game CSG tools, with new in-game destruction APIs | ✓ |
| UI Particles | `ParticleEmitter2D`, particles from GUI objects | ✓ |
| Video Uploads | Video uploads through the Asset Manager for eligible users | ✓ |
| Visualizing UGC Validation | Visual feedback for UGC validation checks on bodies, clothing and accessories | ✓ |

The ones this project already has an answer for: Animation Graph state
machines and Luau expressions (see "What's been implemented" → Animation),
Prompt-to-Avatar and Scene Generation (AI content generation
below), the Orthographic Camera (the item under Renderer), Package
Overrides, InputActionLabel, UI Particles and Solid Modeling On Meshes
(their items below). The rest are items in "Studio Beta Features not
mirrored yet" at the end of this section.

On 2026-11-21 every one of them was switched on in Studio 0.748 and tried
there. What each does live, and where it stands here:

| Beta | What it does in Studio, switched on | Here |
|---|---|---|
| UI Particles | `ParticleEmitter2D` emits, animates in edit, `Emit`/`Clear` work from Luau | Built behind a beta of the same name (PR #397) |
| Orthographic Camera | `ProjectionType` Orthographic flattens the edit view and Play over black; `OrthographicSize` spans the axis `OrthographicMode` names; a new Camera's size is 35; a `ViewportFrame`'s camera stays perspective | Built behind a beta of the same name (PR #398) |
| Luau Exports and Cyclic Requires | `export local`/`const`/`function` make a module return a table of them; modules that export may require each other; `export` plus a top-level `return` is a compile error | Built behind a beta of the same name (PR #399) |
| If Local/Const Bindings | `const x = 1` and `if local y = f() then` both run | Not built: `if local` needs Luau 740, newer than the 736 mlua ships |
| InputActionLabel | A `GuiObject` (TextColor3 0.105, 0.164, 0.207, ImageColor3 white, TextSize 8); in edit it draws a white box with a placeholder cube glyph | Not built: the keybinding glyph set is Roblox's art, and what it shows in Play is unmeasured |
| MaterialVariant Alpha Mode | `MaterialVariant.AlphaMode`, default Opaque (Overlay 0, Transparency 1, TintMask 2, Opaque 3); the row shows under Appearance only with the beta on | Built behind a beta of the same name (PR #407) |
| Collections | `CollectionService:CreateCollection(query, root)` returns a `CollectionHandle` (`Query`, `Root`, `Enabled`, `ForEach`, `Destroy`), no `GetInstances` | Local Run runs it as a live server does (CreateCollection golden); no Collections view in the editor yet |
| CreateAssetAsync Lua API | `AssetService:CreateAssetAsync` exists | Not built: an upload API, nothing for the editor to draw |
| Mixed Content for CreateSurfaceAppearance | `AssetService:CreateSurfaceAppearanceAsync{ColorMap = Content}` returns a `SurfaceAppearance`; local `rbxasset://` content is refused in the client | Local Run has it (runtime API) |
| Solid Modeling On Meshes | `GeometryService:SubtractAsync` takes a `MeshPart` and returns a `MeshPart`; `FragmentAsync` is new | Editor half built behind a beta of the same name ("CSG on meshes" under Editor); Local Run has the runtime half |
| New Video API | `VideoPlayer` (Looping, PlaybackSpeed, Volume, TimeLength, IsPlaying, Resolution) and a `VideoDisplay` GuiObject (VideoColor3, VideoTransparency, ScaleType, ResampleMode, TileSize) | Not built: no video decoding here |
| AvatarAbilities Character Controller Library | No new creatable class beyond `ControllerManager` | Not built: nothing to mirror yet |
| Animation Graph State Machines | `AnimationGraphDefinition` creatable | Already here (Animation) |
| New Studio Camera Controls (Updated) | Time-based flight with a ramp, speed from the focus distance, log zoom to the cursor, Alt + right dolly, F glides and frames at 70%, Adaptive/FPS/Orbit modes | Built behind a beta of the same name (PR #410) |
| Next-Gen Draggers | New colours, smaller handles, positive Move arrows plus plane squares, near-half rings in a view ring with a trackball | Built behind a beta of the same name (PR #410) |
| Face Capture, Live Animation Creator, Animation Generation, Prompt-to-Avatar, Scene Generation, Playtest Agent | Assistant/camera/AI tools in Studio | Not built: Roblox's cloud AI services |
| Party Simulator, Remote Breakpoints, Server Inspection | Team Test and server tooling | Not built: needs real Roblox servers |
| Video Uploads | Asset Manager › Import's file picker gains "Video Files (*.mp4 *.mov)"; a picked video joins the Import Queue as "Ready to Import" with no length check (a 5:30 clip was queued) | Built behind a beta of the same name, through Import |
| Auto-Reimport | Explorer › Reimport › Auto-Reimport, shown once the model has saved reimport settings (an `RBX_ReimportId` attribute plus a file path kept on the device); on, it reimports at once and again on every save, for the session | Built behind a beta of the same name |
| Visualizing UGC Validation | Clicking a check's row draws it on the item: edges and dots on the flagged vertices, nothing for checks without per-vertex data; hovering draws nothing | Built behind a beta of the same name for the checks the validator here has (open edges, cage UVs, degenerate triangles, mesh outside cage, cage distance) |
| Package Overrides, SLIM Debug Tints | Package and engine-debug tooling | Not built: see their items |

#### Checked 2026-12-11: Studio 0.750, version-1c723b482cbb4ba4

The API dump from 2026-11-17 (e1efbe3d) to 2026-12-10 (0065eeb0), release
notes 748 to 750, the DevForum announcements since mid-November and Studio
0.750's own Beta Features list, each tried in real Studio through Vinegar
(Command Bar, Properties, the viewport) before anything was built here.

| Item | In Studio | Here |
|---|---|---|
| `UIBlur` (Studio beta, 2026-12-09) | Draws in edit with the beta on: a Gaussian blur of what's behind the frame (sigma 5/10/20 px for Light/Medium/Heavy, the last two at half and quarter resolution), tinted by `Color` and blended at 1 − `Transparency` in encoded space, in the frame's `UICorner` shape, at most 10 blurs and 1.5 screens of them. Nothing on `SurfaceGui`/`BillboardGui`; games using it can't be published during the beta | Built behind a beta of the same name (PR #556) |
| UI Particles (full release, 2026-12-09) | The beta is gone from Studio's list and `ParticleEmitter2D` is in Insert Object for everyone, though the dump still tags it `NotBrowsable` | Beta removed: always listed |
| Animation Graph State Machines (full release, 2026-11-19) | Out of beta | Already here (Animation) |
| `Atmosphere.StartDistance` | Live: listed in Properties, negative writes store 0. Studio under Vinegar draws no Atmosphere haze on geometry at all (Density 0 to 1 changed no pixel), so there was nothing to compare against | Listed, and the haze starts that many studs further out. Unverified against pixels |
| `TextChatCommand.MatchMode`, `DeliverMessage` | Live: listed in Properties, StartsWith and off by default | Listed; Local Run matches StartsWith/Exact/WholeWord, primary alias first, and a command with `DeliverMessage` on fires with its alias and lets the message through. A command under a `TextChannel` only hears that channel. The shortest alias Exact and WholeWord accept is unmeasured |
| `ProximityPrompt.CollisionGroup` | Live, `Default` by default | Local Run's line-of-sight ray collides as that group |
| `game.ServerRegion` | `""` in the edit Command Bar, a region on a live server | `""` in the Command Bar (was `Local`), still `Local` in Local Run |
| `Lighting.AmbientOcclusionIntensity` | Live, default 1. Studio under Vinegar (wined3d) draws no AO and no shadows at all, so 1, 0.5 and 0 gave the same pixels | Round-trips. Nothing to scale: the renderer has no ambient occlusion pass, and there is no Studio AO on this machine to fit one against |
| 7 `ImageCombineType` modes (Darken to Difference) | Live now | Already here (EditableCombine golden) |
| `SerializationService:SerializeValue` | Works from the Command Bar now. Measured every type, limit and error (`docs/research/serialization-service.md`) | Built for the Command Bar, plugins and Local Run, byte for byte with Studio's output. `AcousticAbsorption` and `SecurityCapabilities` aren't datatypes here yet, so those two don't round-trip |
| Pixelated `ResampleMode` on `Decal`, `Texture`, `SurfaceAppearance` (2026-11-24) | Live: Pixelated samples the nearest texel. Studio under Vinegar refuses a local image on a SurfaceAppearance, so only Decal and Texture were compared | Drawn per instance: Pixelated images bind a nearest sampler, checked side by side on a 32 px Decal and Texture |
| `DataModel.ClientMemoryPressureChanged` | An `RBXScriptSignal` | Never fires: no memory pressure to report offline |
| Buffer attributes | `buffer is not a supported attribute type` | Nothing to build |
| ParticleEmitter `Warp*`/`Detail*`/`AlphaErosion` (ParticleEmitter Detail & Warp Effects beta) | Listed and drawn with the beta on: the detail replaces the colour by its alpha, warp shifts by `(rg*2-1)*strength*0.1` UV, erosion rescales alpha above the floor | Behind a beta of the same name: listed and drawn on 3D and UI particles, checked side by side on a grid image (detail, warp, rotation, squash, size, scroll, erosion) |
| `StarterGui.InteractionMode` | Still not listed in Properties | Still hidden |
| `VirtualFileSystem` | Rechecked 2026-12-11 in the Command Bar: the service is there but every plugin method says `VirtualFileSystem:<name> is not yet enabled` (after the usual `Argument 1 missing or nil`), and `MountAsync`/`GetRealPathAsync` lack RobloxScript | Same refusals in the Command Bar and plugins. Game scripts weren't measured |
| `TextChannelWindow.ShowAvatars`, `CustomFaceControls`, `Navigation*`, `LoadedFile`, sensor `KeyCode`s | Rechecked 2026-12-11. A `TextChannelWindow` with `ShowAvatars` on and `RBXGeneral` as its `Target` draws only its own frame, in edit and in Play, with three messages sent. `CustomFaceControls` and `NavigationLink`/`Modifier`/`Generator` can't be created (RobloxScript, InternalTest), `NavigationService` is nil, `LoadedFile` can't be made. The sensor `KeyCode`s come only from a phone's sensors | Already the same, nothing to draw |
| `AvatarAnimationRules` emote overrides | A fresh one reads `-1` for `CheerEmoteOverride` and `WalkAnimationOverride` in Studio 0.750. Avatar Settings only opens on a published place | Ours reads 0. Not changed: only two of the seventeen overrides were read, and what Play does with an emote override needs a published place to watch |
| Betas: SoundAsAShim, Next Gen Physics Solver, Acoustic Simulation, Grab/Throw Character Controller, Draft Status | Studio betas, off by default | Not built yet: each needs its own measuring pass |
| AnimatedImages beta | AnimationPlayer + an AnimatedImage asset, imported by the 2D Animation tool | Not built: the AnimatedImage asset format is undocumented and asset delivery refuses it without a sign-in, so there is nothing to decode yet |
| High-Fidelity Motion beta | A motion-matching mode of the Character Controller Library (AvatarAbilities), 150+ Roblox clips with root motion, set in Avatar Settings > Movement | Not built: it is a runtime character controller fed by Roblox's own clip set, Local Run work rather than rendering |
| Fitting Maps beta | Grayscale maps on `WrapLayer` that weight how far a cage point follows the body | Not built: the viewer has no layered clothing cage deformation for a map to weight |
| Memory Stores hash maps | Roblox-hosted | Already in Local Run since M12: `GetHashMap` with Set/Get/Update/Remove and `ListItemsAsync` pages, matched against a live server recording (`crates/rbx_sim/conformance/goldens/MemoryStore.json`, recorded on sandbox 3086963177 through Sober), live server's odd `ListItemsAsync(0)` error included |
| Web Play, Cloud Play, Badges updates, private servers, Spawn Effects, Team Test output | Roblox-hosted | Not built: they need Roblox's servers |
| Copy/Paste instances as JSON (2026-11-18) | Copy puts JSON on the system clipboard, Paste reads it back. Measured the layout, spellings and errors in Studio 0.750 | Built: Copy, Explorer › Copy as JSON and Paste speak Studio's JSON both ways (`shell/clipboard/json.rs`). Members come sorted rather than in Studio's hash order |

#### Renderer
- [ ] 📋 **New primitive shapes: Capsule, Cone, Disc and rounded
  primitives** (Early 2027). These are new `Enum.PartType` values, and
  `scene::shape::part_type` sends any value it does not know to
  `ShapeKind::Box`. A place using one would draw as a block. Each shape needs its own mesh generator and has to go through the
  silhouette selection cue. Each also needs a decision on the Scale gizmo's
  `Alt` lock: a Capsule, a Cone and a Disc all have a round cross-section,
  like a Cylinder does. Which local axis is the length has to come from
  Roblox's own geometry once it ships, the way the Cylinder's did, and not
  from a guess. Checked against API dump version-4f087c32742644ab on 2026-10-19: not
  shipped yet (`Enum.PartType` is still Ball, Block, Cylinder, Wedge,
  CornerWedge, confirmed in Studio). A `shape` value outside those is no
  longer silent: it still draws as a block, and the first load that meets
  it says so once in Output. Checked again on 2026-11-20 against
  version-8d7a1009c17e4ff8: `Enum.PartType.Capsule` (value 5) is in now,
  and nothing else from this item. Studio accepts it and reads it back, but
  draws the part as a block, and raycasts, spatial queries and mass all
  treat it as its box. There is no capsule geometry to measure yet, so a
  Capsule draws as a block here as well, which happens to be exactly what
  Studio shows today.
- [ ] 📋 **An in-game orthographic `Camera` projection** (Late 2026), for
  2D, isometric and precision games. This is different from the editor's
  own Orthographic viewport toggle (see "What's been implemented" →
  Renderer), which is a view setting and never touches the file. This one is
  a property a place's `Camera` carries. Once it exists, the Properties
  panel shows it as an ordinary row, and anything that draws from the
  place's own camera honours it through the same
  `Camera::orthographic_projection` path. Checked against API dump version-4f087c32742644ab on 2026-10-19: the names are
  in (`Camera.ProjectionType` with `Enum.ProjectionType`
  `Perspective`/`Orthographic`, `OrthographicSize`, default 300, and
  `OrthographicMode` `Vertical`/`Horizontal`/`Diagonal`/`MaxAxis`), but the
  engine does not honour them yet: in Studio, writes are ignored and read
  back `Perspective`/300 in edit and in Play, and neither the edit camera
  nor a `ViewportFrame`'s camera draws orthographically. With no behaviour
  to measure what `OrthographicSize` spans, nothing is built on it yet.
  On 2026-11-20 it turned up as a Studio beta, "Orthographic Camera"
  ("Select the Camera object and change its ProjectionType to
  Orthographic"), off by default. Measured with it on (2026-11-21):
  `OrthographicSize` is the full span of the side `OrthographicMode` names
  (Vertical the height, Horizontal the width, Diagonal, MaxAxis the longer
  side), a new Camera's size is 35, switching to Orthographic keeps the
  size, changing the mode keeps the picture and rewrites the size, and the
  view draws over black with no sky. Built behind an "Orthographic Camera"
  beta here (PR #398): the 3D view follows the place camera, the wheel
  writes the size back. Checked again with the beta on (2026-11-24): a
  `ViewportFrame` never draws orthographically, whether its camera sits
  under the frame or in `Workspace`. It stays perspective at the camera's
  `FieldOfView` over the frame's own background, whatever the size or mode,
  and our frames (screen GUI, UI Editor canvas, `BillboardGui`,
  `SurfaceGui`) already draw it that way. With the beta off Studio ignores
  the writes and reads back Perspective. In Play the client's camera does
  go flat over black. Nothing on `dev` draws a Play camera itself (Play is
  the real client, live views only swap the Explorer's tree, replays draw
  the recorded camera as a dot and a line over the edit view, and the
  Device Simulator shows the edit camera or the embedded client). Local
  Run's Play camera does it now too, measured against Studio Play (see
  Local Run under "What's been implemented").
- [ ] 📋 **Material layering and finer PBR response** (Mid 2027): PBR
  textures layered under custom masks, plus controls for specular response
  and more accurate scattering and reflection. This lands in the material
  pass that was calibrated against real captures (`rbx_materials`,
  `MaterialVariant`, `SurfaceAppearance`). It needs new captures from real
  Studio once it ships, the same discipline the lighting model was built
  under, and not a stretch of today's constants.

#### GUI (renderer and UI Editor)
- [x] **UI backdrop blur** (Early 2027): blur whatever is behind a GUI
  element, at a chosen strength or colour. The 3D `BlurEffect` pass already
  exists. A backdrop blur is that pass run over the region under the element
  before the element is composited on top, inside the GUI renderer. Checked against API dump version-4f087c32742644ab on 2026-10-19: the class is in
  (`UIBlur`, a `UIComponent` with `Strength` `Light`/`Medium`/`Heavy`,
  `Color`, `Transparency`, `Enabled`), but Studio draws nothing for it yet,
  in edit or in Play, so there is no blur width or tint rule to match.
  Not shipped yet.
  Roblox opened it as a Studio beta on 2026-12-09 ("UIBlur"). Measured
  in Studio 0.750 with it on and built behind a "UIBlur" beta here: a
  Gaussian of sigma 5, 10 and 20 px (Light, Medium, Heavy; the last two
  over a half and a quarter resolution copy, filtered back up), run on the
  encoded bytes, sampling outside the frame and cut hard at its edge,
  tinted by `Color` and blended at 1 − `Transparency`. It takes the
  frame's `UICorner`, rotation and its own `UIGradient`; the frame's
  shadows, background and children draw over it; only the first enabled
  one counts; the 10 topmost blurs under 1.5 screens of on-screen area
  draw. Screen GUI, the UI Editor canvas and Local Run; `SurfaceGui` and
  `BillboardGui` draw none, as in Studio, and neither do blurs inside a
  `CanvasGroup`. Studio's low-end approximations aren't mirrored.
- [ ] 📋 **Animated image containers and direct sprite sheet import** (both
  Late 2026). Containers group frames into named clips and play them as
  native 2D animation. Import brings a sprite sheet in with its loops and
  metadata attached. The GUI renderer already samples
  `ImageRectOffset`/`ImageRectSize`, which is one frame of a sheet.
  Playback runs into the same problem as the `ForceField` shimmer: it puts a
  clock in a pass that `--screenshot` needs to be repeatable. So the likely
  split is a still frame (the clip's first) in the viewer and live playback
  only in the UI Editor's preview. Import is an upload through `rbx_cloud`,
  like the 3D asset import item. The nearest existing relative is
  `ParticleEmitter`'s `Flipbook*` properties, which the particle renderer
  does not read yet either. Checked against API dump version-4f087c32742644ab on 2026-10-19: not shipped
  yet. Only an `AnimatedImageService` with `RobloxScriptSecurity` members
  is there; no image property or class a place could carry.
- [x] **2D particles** (Late 2026): sparks, smoke and fireworks in screen
  space, on UI surfaces. The CPU particle simulation behind
  `ParticleEmitter` already exists in 3D. A GUI emitter would reuse it in
  screen space, with the same still-frame question as above. Checked against API dump version-4f087c32742644ab on 2026-10-19: the class is in
  (`ParticleEmitter2D`, tagged `NotBrowsable`, with the 3D emitter's
  properties in 2D form), but Studio renders none of its particles yet, in
  edit or in Play. Not shipped yet. Roblox opened it as a Studio beta on
  2026-11-19 ("UI Particles"). Measured with it on and built behind a "UI
  Particles" beta here (PR #397): screen GUI, UI Editor canvas,
  BillboardGui and SurfaceGui, every property, `Emit` and `Clear`.
  Full release on 2026-12-09: the beta is gone here too, and
  `ParticleEmitter2D` is always in Insert Object and the UI Editor's +.
- [ ] 📋 **Input action label** (Early 2027): UI that shows the right
  hotkey or button hint for the player's device. In the viewer and the UI
  Editor, the device picked by the Screen setting (the one both of them
  share) is the natural choice for which set of hints to draw. A Studio
  beta since at least 2026-11-20 ("InputActionLabel", off by default).
  Switched on 2026-11-21: a `GuiObject` with TextColor3 (0.105, 0.164,
  0.207), white ImageColor3 and TextSize 8, drawing a white box with a
  placeholder cube in edit. The per-device glyphs are Roblox's own art, so
  this needs our own glyph set and a look at what it shows in Play.

#### Editor
- [ ] ⚠️ **Package overrides** (Late 2026): inspect, diff, selectively
  revert or publish deliberate edits to a package copy, from the Properties
  panel. The diff itself is local: a `PackageLink`'s subtree compared,
  property by property, against the package's published version. Getting
  that published version is the catch. It has to come from Roblox, and Open
  Cloud only serves the user's own assets, which is the same wall as
  Toolbox parity for everyone else's. A Studio beta ("Package Overrides",
  off by default) as of 2026-11-20.
- [ ] 📋 **Project window** (Early 2027): game content organized into
  folders you can navigate, with readable paths, named asset references and
  automatic versioning. It overlaps the Argon/Rojo file-tree item (readable
  paths) and the asset manager below. This one should be decided against the
  shape Roblox actually ships, not against its one-line description.
- [ ] ⚠️ **Asset manager with a game inventory** (Late 2026): assets
  uploaded straight to a game's inventory instead of the account's. The
  Asset Manager here (Home › Assets) lists the account's inventory and its
  groups' uploads. Its upload path would be the 3D import
  item's Open Cloud client. The unknown is whether Open Cloud's Assets API
  gains a game inventory as a place to upload to. Studio's own Asset
  Manager, as of 2026-11-20, is one library: Recent and Uploads, then
  every inventory the account can reach (its own and each of its groups')
  in a sidebar, with a search per inventory, back and forward, a filter, a
  list or grid view, and Import. A details view (right-click › View
  Details) shows an asset's info, previews, sharing and actions. Matching
  it needs a way to list everything in a user's or a group's inventory
  over Open Cloud, which is what decides whether a panel like it can be
  built here.
- [ ] ⚠️ **Scene generation and a new texture generator** (Late 2026)
  belong under [AI content generation](#ai-content-generation) below. They
  have the same backend-agnostic shape, and a generated scene is, in the
  end, an ordinary instance tree written through the DOM.

#### Animation
- [ ] 📋 **What the Animation Graph still lacks**: motion matching (Early
  2027) and root motion (Mid 2027), which Roblox has not shipped yet.
- [ ] 📋 **Avatar Schema changes**: procedural bones (Early 2027), higher
  mesh resolution (Mid 2027), more FACS controls including individual eyes
  (Mid 2027), and silhouette-preserving fit for clothing and accessories
  (Early 2027). These feed into Rig insertion and into the triangle budget
  the 3D import item checks, once Roblox publishes the new numbers.

#### Terrain
- [ ] 📋 **Terrain signed distance fields, virtual texturing, path splines,
  projected decals and scattering** (all Mid 2027). Every one of them
  depends on voxel storage (see Terrain above). SDF terrain may well
  *replace* the `SmoothGrid` format that this roadmap already calls its
  riskiest reverse-engineering item. That is a reason to see what format a
  Mid-2027 place file actually carries before starting on the old one. Path
  splines and scattering are tools for the Terrain Editor. Projected decals
  and virtual texturing are renderer work.

#### Play / Test
- [ ] ⚠️ **Multiple client views** (Late 2026), **Teleports in Studio** and
  **on-device testing** (both Early 2027), and **early testing** with up to
  10 friends (Late 2026). All four ride on the
  [sandbox Play](#play--test-workflow). Locally, Local Run already covers
  the first two (Server & Clients with up to 8 players, teleports between
  mapped places) and collaborators joining a run as players.
  - Multiple clients means several real clients joined to the same sandbox
    server. Each mirror `LocalScript` already reports its own state.
  - Teleports need a second sandbox place in the same universe.
  - On-device testing works because the sandbox is already a real published
    place a phone can join. Debugging it from the editor goes through the
    probe's tunnel.
  - Early testing is the most directly useful. If a private game can grant
    friends access, testing as a team becomes a setting on the sandbox place
    instead of a new mechanism.
- [ ] 📋 **Client sessions & logs** (Late 2026) would feed the Output dock's
  sandbox-dependent half, if they can be reached over Open Cloud. **Audio
  debug tools** (Late 2026) have nothing to attach to: this project plays no
  audio at all today.

#### Studio Beta Features not mirrored yet
Studio's own betas as of 2026-11-20 that nothing here answers yet. Each one
is a beta, so its shape can still change; the work starts by switching it
on in real Studio and measuring it there, the same as everything above.
- [ ] 📋 **AvatarAbilities character controller library**: a Luau
  character controller on `ControllerManager` physics instead of the
  Humanoid state machine. For the editor that is a Rig insertion option
  and, once its instances are known, their Properties rows; running it is
  Local Run's business.
- [ ] 📋 **Collections** (`CollectionService:CreateCollection`):
  query-based collections. The Tags editor already sits on
  `CollectionService`; a Collections view (and the "Collections Debugger"
  Roblox announced with it) would sit beside it. Local Run runs the API
  itself as a live server does, measured 2026-12-09 (CreateCollection
  golden): the query language (class with subclasses, `.Tag`, `#Name`,
  `[Prop = v]`, `[$Attr = v]`, `>`, `>>`, `,`) with Roblox's parse errors,
  `Root`, `Enabled`, `ForEach` (once per member there is now, never again),
  `Destroy`, and `GetCollections(instance)`. One gap: a part that moves
  out of a `> Part` collection's reach stays in it live, and leaves it here.
- [ ] 📋 **Face Capture** and **Live Animation Creator**: the Animation
  Editor recording a face from a camera, and posing an avatar from a video.
  Both need a pose tracker running locally; neither has a Roblox format of
  its own beyond the keyframes it writes, which this editor already saves.
- [ ] 📋 **If Local/Const Bindings** and **Luau Exports and Cyclic
  Requires**: Luau syntax. Exports and cyclic requires are built behind a
  beta here (PR #399), from the `LuauExportValueSyntax` flag the shipped
  Luau 736 already has. `if local` needs Luau 740, so it waits for an mlua
  release carrying it. The bundled `luau-lsp` still needs to accept both.
- [ ] 📋 **New Video API** (`VideoPlayer`): videos on several surfaces,
  wired into the new Audio API. Nothing here plays video or audio yet; a
  still first frame is what the viewer could draw.
- [ ] 📋 **Party Simulator**: Party API logic in Server & Clients
  playtests. That rides on the sandbox Play's multiple clients.
- [ ] 📋 **Playtest Agent**: an Assistant subagent that playtests by
  itself. The MCP server already drives Play; an agent running a playtest
  is a client of it.
- [ ] 📋 **Remote Breakpoints** and **Server Inspection**: breakpoints in a
  Team Test server's scripts, and a read-only view of that server. The
  script debugger here steps local Luau, and the sandbox Play already
  mirrors a running server's tree into the editor; both would grow a
  server half, through the probe that sandbox Play already talks to.
- [ ] 📋 **SLIM Debug Tints**: a visualization mode tinting what SLIM
  merged. SLIM runs in Roblox's engine; the tint has nothing to show here.
- [ ] 📋 **Animation Generation in Assistant**, **CreateAssetAsync Lua
  API** and **Mixed Content for CreateSurfaceAppearance**: an Assistant
  feature (AI content generation below) and two in-game APIs. Nothing in
  the editor changes for the last two beyond round-tripping what they
  create.

#### Nothing for a Studio replacement to build
- **Engine and cloud runtime**: the improved physics solver, efficient
  collision pipeline, collision summaries, native object interaction,
  improved navigation, Instance Streaming's adaptive radius and path
  pre-fetching, SLIM for NPCs and welded items, the 500-stud minimum draw
  distance, acoustic simulation, offline play, in-game creation persistence,
  push notifications, `QueueService`, compute functions, player data
  management, motion-sensor input and `OrderedDataStore` histograms. These
  run inside Roblox's engine or cloud (see
  [Explicitly impossible](#explicitly-impossible-without-robloxs-engine)).
  Whatever they leave in a place file, such as new properties or service
  instances, is read and round-tripped like everything else once it reaches
  the API dump. The Command Bar's Luau DataModel does not fake how they
  behave.
- **Platform, discovery, safety, monetization and Creator Hub**: name checks
  and promotional text, text-to-speech translation, Dutch support, quick
  words, badge improvements, every moderation and anti-cheat item, the Kids
  & Select changes, the Safety Callback API, the Wallet, passes surfaced
  outside the game, observability, the analytics agent and journey
  analytics. These live on Roblox's website and servers. Three of them touch
  work already planned here:
  - The **streamlined publishing flow** and the **pre-publish asset
    moderation signals** would show up in Save/Publish, if Open Cloud
    exposes them.
  - **Free trials for passes** is one more case for Play's test purchases
    (see [Play / Test workflow](#play--test-workflow)), whose passes already
    last exactly one session.

## Maybe

Ideas worth keeping that aren't committed to. Each one has a cost (an extra
account, a second app, a service to run) that most Roblox developers
wouldn't want to pay.

- [ ] 🤔 **Update planning with the PC off**: a cloud runner for the
  countdown-icon steps above. The images are uploaded and approved before
  the plan starts, so a step is one small "set the icon" request, and any
  free scheduler could send it. The candidates:
  - **Cloudflare Workers.** Free cron triggers, or Durable Object alarms
    for an exact minute, but it needs a Cloudflare account and a token.
  - **GitHub Actions** in the user's own private repo. Free, but the
    scheduled runs can start 5–30 minutes late, and most Roblox developers
    don't use GitHub.
  - **A phone companion** (the original's "Send to phone"), which would be
    a second app to build and keep alive through battery savers.

  All of them depend on Roblox letting an Open Cloud API key with narrow
  scopes set an experience's icon. If only the account cookie can, no
  third-party runner should ever hold it.

## Explicitly impossible without Roblox's engine

These aren't missing features, they require Roblox's own closed-source
game engine (rendering, physics, replication, anti-cheat) to exist at all,
and no amount of reverse engineering changes that:

- **Playing a game on Roblox's own engine without Roblox.** Local Run plays
  places on our own clean-room runtime, physics and replication included,
  close to the real thing but never bit-exact; the
  [sandbox Play](#play--test-workflow) stays the reference.
- **Team Create**: proprietary real-time collaboration, no public
  equivalent API.
- **Toolbox/marketplace parity**: the Toolbox dock searches the Creator
  Store and inserts what's free there through Open Cloud's asset
  delivery, but no public API downloads a paid or off-sale third-party
  asset the way Studio's Toolbox does, and Studio's Inventory and Recent
  tabs (Inventory is being retired for the Asset Manager anyway) aren't
  there.
- **A pixel-faithful plugin UI**: `DockWidgetPluginGui` is rendered by
  Roblox's own UI engine (`GuiBase2d`/`LayerCollector`); reproducing it
  means reimplementing that whole subsystem, which is out of scope. A
  headless, DataModel-only plugin subset is reachable instead (see above).
- **Bit-exact CSG results** (`PhysicalConfigData`, and carving a tree
  exactly as Roblox's own boolean does), undocumented and
  version-unstable; not worth chasing when a real from-scratch boolean
  already exists. Roblox's baked `MeshData` itself is read where a union
  has no tree or its tree will not carve (versions 2, 4 and 5, see
  "What's been implemented").
- **Roblox's exact physics and anti-cheat**: Local Run simulates physics
  with Rapier, fitted to recorded goldens, but Roblox's solver itself is
  closed. Local Run's server authority, Roblox's Server Authority model
  included (prediction, rollback and resimulation, see Local Run), runs on
  that Rapier physics, not Roblox's.
  The simulation half of an `AnimationConstraint` (a limb driven by
  `MaxForce`/`MaxTorque` with `IsKinematic` off, ragdolls) falls here as
  well: its pose is edited and played like a `Motor6D`'s, but nothing
  pushes it.

## Possible via a workaround

### AI content generation

Real Studio's **Material Generator** and **Texture Generator**
(`studio/material-generator.md`, `studio/texture-generator.md`, the
latter still in beta) turn a text prompt into a paintable
`MaterialVariant` or a mesh-specific texture within seconds. Both are
backed by an image-generation model Roblox trained and hosts itself,
nothing about the *model* is reachable here, so this can never be Studio
parity in the sense of reproducing Roblox's own generations. What *is*
reachable is the same workflow shape with a different backend:

1. A prompt box in the Material/Texture picker UI (same entry points real
   Studio uses, the `Material` widget's picker popup, or a selected
   `MeshPart`) sends the user's text prompt to any external text-to-image
   API the user configures (their own key, their own choice of provider,
   this project shouldn't hardcode or default to one, the same stance the
   Inline AI code completion item under "Script authoring" above takes).
2. The returned image is saved locally and, critically for staying
   format-compatible, **uploaded as a real Roblox image asset** through
   the existing `rbx_cloud` Open Cloud client, the same path the 3D
   asset import item already uses, never embedded or referenced as a
   local file path inside the saved place.
3. The result is applied through ordinary, real properties: a generated
   material becomes a real `Class.MaterialVariant` (`BaseMaterial`,
   `ColorMap`/`NormalMap`/`MetalnessMap`/`RoughnessMap` pointing at the
   uploaded asset ids) assignable to `BasePart.MaterialVariant`; a
   generated texture becomes a real `Class.Texture`/`Class.SurfaceAppearance`
   asset reference. From a saved-file standpoint this is indistinguishable
   from a developer manually uploading custom art and wiring it up by
   hand, which is exactly the property this whole document holds every
   write path to.

Not implemented, not even designed in detail yet, recorded here as a
real, workable shape rather than a rejected idea.

### Studio fallback

A literal "Open in Studio" button (Vinegar/Wine) for anything rbx-native
genuinely can't do yet, with sync via a Rojo/Argon-style plugin. Reparenting
the real Studio window into rbx-native's own was considered and rejected,
Wine + Qt + X11 stacked together isn't worth it as an integrated Play
engine, just as an escape hatch.

### Collaboration

- [x] **Co-editing without an rbx-native host, and at scale**: the Worker
  relay keeps the op log (ciphertext only), so Studio users alone can
  co-edit; a new host is handed the log by the peers that read it instead of
  starting empty; a 12,000 part change is posted in 16 requests instead of
  632 (see [the measurements](docs/research/coedit-hostless.md)).
- [ ] 📋 **Co-editing hostless, still unproven live**: Studio-only
  co-editing ran against a local `wrangler dev`, not a deployed Worker, and
  the handover between two real hosted relays is covered by tests over
  HTTP, not run live. The 12,000 part sync still spends about 10 s in the
  plugin collecting and sealing in Luau before anything is sent.

Neither replaces **Team Create**, Roblox's actual real-time multi-user
editing, that stays proprietary with no public protocol to build against
(see [Explicitly impossible](#explicitly-impossible-without-robloxs-engine))
the sandbox above covers testing as a team instead of editing as one.

---

For more detail on anything above, what was actually tried, what was
measured, what a fix turned out to really be, see [CHANGELOG.md](CHANGELOG.md).
