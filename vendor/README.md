# Vendored crates

## `gpui-base` (0.6.1, Apache-2.0, `longbridge/gpui-kit`)

Unmodified crates.io 0.6.1 source (its `tests/` and `benches/` dropped, and
their `[[test]]`/`[[bench]]` entries with them), patched in through the
root `Cargo.toml`'s `[patch.crates-io]`, plus three public methods on the
editor state in `src/input/base/state.rs`, each marked "rbx-native
addition":

- `selected_ranges` — every selection's range, primary first.
- `add_selection` — add a secondary selection from outside the widget.
- `reveal_range` — select a range and scroll it into view on the next paint
  (applied in `src/input/base/element.rs`, marked the same way), since
  `set_selected_range` only scrolls one line toward it, and not at all in a
  tab that hasn't been laid out yet. Script Analysis, the Security Audit and
  the debugger open scripts at a line with it.
- `undo`/`redo` propagate when the input has nothing to undo or redo, so
  Ctrl+Z in a search field with no typing to take back still reaches the
  place's own Undo instead of doing nothing.

And one fix in `src/input/editor/highlighting.rs`, marked the same way:
`InputEditorStyle::resolved` fills unset (transparent) diagnostic colours
from the palette, as it already does for every other colour. Built without
its tree-sitter highlighter, GPUI Kit's status colours are a stub that is
always transparent, so `luau-lsp`'s squiggles painted in nothing. For the
same reason `on_mouse_move` in `src/input/base/state.rs` no longer raises the
kit's diagnostic popover (painted boxless in those colours); rbx_studio's
hover provider shows the problem's message instead.

And, in `src/tree.rs`, a click on a row only selects it rather than also
expanding it (Roblox Studio expands from the arrow alone), plus a public
`TreeState::toggle_expanded` for the Explorer's chevron to call, and
`rebuild_entries` keeping the selection on its item (by id) rather than on
a bare index that expanding a row above it would shift, and remembering
it (`hidden_selection`) while a collapsed parent hides its row, so
expanding the parent selects it again, and a keyboard cursor apart from
the selection (`focused_ix`, with `focused_index`/`set_focused_index` and
`TreeEntryState::is_focused`, and `aria_active_descendant` on its row) so the
Explorer can move focus without selecting, as a multi-selecting tree must,
and `set_selected_ids`/`is_selected` so every row of the caller's
multi-selection reports itself selected (`aria_selected`).
`TreeState::set_subtree_expanded` opens or closes a row and everything under
it for the Explorer's Expand All / Collapse All.
`TreeItem::children` is an `Rc<Vec<TreeItem>>` rather than a `Vec` (marked
"rbx-native change"): a row is cloned wherever a list of rows is handed
on, and a place's Explorer is hundreds of thousands of them, so a clone
shares the rows under it instead of copying every one.
`TreeState::refresh_items` is `set_items` for a tree whose rows changed
under a reader's eyes (a game adding and removing instances): it keeps the
selection and the cursor on their rows by id where `set_items` drops both.
Selecting a row moves the cursor to it; the toolkit's own key handlers act
on the cursor. All are marked
"rbx-native addition"; the last is tested from `rbx_studio`
(`shell/tree_keys/tests.rs`), since this crate's own tests do not run
inside the workspace.

And one gutter slot, `src/input/base/gutter.rs` plus `set_gutter` on the
editor state and the hooks marked the same way in `src/input/base/element.rs`:
a per-line marker cell over the line-number column that reports mouse
presses, and one line painted edge to edge. The script debugger draws its
breakpoints and the paused line through it; upstream's gutter only has line
numbers and fold chevrons. While a gutter is set the line-number column
grows by `gutter::MARKER_ROOM` and the numbers move right by as much, so a
marker never sits on a digit.

And two setters on the editor state in `src/input/base/state.rs`, marked the
same way, for an editor set into a card of its own (the Script Templates
window): `set_line_number_gutter(width, gap)` lays the line-number column out
at least `width` wide with the numbers right-aligned `gap` before the text
(upstream sizes it to the digits plus a fixed 10 px), carried to painting as
`LastLayout::line_number_offset`; and `set_surface_colors(background,
active_line)` keeps that editor's background, gutter and current-line colours
over the theme's, which the component otherwise re-projects every frame.

And code folding for the script editor, marked the same way:
`set_fold_markers` draws every fold candidate as a small filled triangle
(Studio's), always visible and dimmed until the pointer is over the gutter,
in place of the component's hover-only chevron (`element.rs`);
`folded_lines`, `foldable_lines` and `set_folded` on the editor state expose
the otherwise private fold set so the Shell can save and restore it;
`set_selected_range` (so `reveal_range`) and the search's next/previous match
open a fold hiding their target (`unfold_offset`); fold candidates are
replaced rather than merged after an edit, and a collapsed fold follows its
candidate's new extent (`fold_map.rs`), because a parse-based highlighter
answers with the whole file and an edit can change a block whose opener is
outside the edited lines.

The two selection methods exist because the script editor's Ctrl+D / Shift+Alt+L (add a cursor
to the next / every match of the selection) has to add selections, and
upstream keeps the selection list private (still true in 0.6.6).

To upgrade GPUI Kit: re-copy the matching `gpui-base` from
`~/.cargo/registry/src/*/`, re-apply the two methods, the two diagnostic fixes, the tree changes (selection by id, the focus cursor, the subtree expand) and the gutter slot, and bump the version.
Delete this directory and the patch once upstream has an equivalent.

And `src/occlusion.rs` (new, marked "rbx-native addition"): a per-window
registry of where floating layers painted this frame. `popup.rs` and
`tooltip.rs` wrap their content with `occlusion::wrap`, and `dialog.rs`'s
host carries `occlusion::probe()`; rbx_studio's own `deferred` popups do
the same. During Play the editor reads `occlusion::rects` to cut those
areas out of the embedded Roblox window (X Shape), so popups draw above it.

And one fix in `src/input/base/blink_cursor.rs`, marked the same way: the
caret blinks only between `start` (focus) and `stop` (blur). Upstream, any
edit pauses the blink and the pause's timer then starts blinking whether or
not the input has focus, so `set_value` on an unfocused field (the Toolbox
clears its search field on every source switch) left a 500 ms timer
repainting the window forever (about 10% idle CPU). Tested from
`rbx_studio` (`shell/toolbox/tests.rs`).

## `gpui-pre` (0.3.4, Apache-2.0, `zed-industries/zed`'s GPUI as published)

Unmodified crates.io 0.3.4 source (its `examples/`, `tests/` and `docs/`
dropped, and their `[[example]]`/`[[test]]` entries with them), patched in
through the root `Cargo.toml`'s `[patch.crates-io]`, plus hover styles that
ease instead of snapping, two window fixes and finer cached views, each
piece marked "rbx-native addition":

- `src/hover_transition.rs` (new): the `HoverTransition` global (a
  duration), `HoverFade` (one element's blend: which way it is heading and
  since when, reversing from where it got to), `mix_colors` (premultiplied,
  so a fill fading in from clear never passes through another hue) and
  `blend_refinement` (a hover refinement's fill, border, text and shadow
  colours blended toward the resting style; everything else in it applies
  at once, while hovered).
- `src/elements/div.rs`: `compute_style_internal` hands its `hover` and
  `group_hover` refinements to `refine_hover` instead of refining with
  them outright, and `InteractiveElementState` keeps the two `HoverFade`s.
  A running fade asks for the next frame; a settled one asks for nothing.
  Only the paint pass (the one with the hitbox) steers a fade; the layout
  passes read it as paint left it, since their mouse-event hover can
  disagree with the hitbox and would otherwise restart it every frame.
- `src/gpui.rs`: the module and its re-export.
- `src/window.rs`: `Window::new` maps the platform window only when
  `WindowOptions::show` asks for it. X11 and Wayland mapped every window
  regardless, so Home's hidden Settings host flashed over the screen.
- `src/window.rs`: `prepaint_tooltip` drops a tooltip asked for by the
  element tree when it would overlap anything drawn in the deferred
  layers (menus, popovers, pickers). The tooltip layer is painted over
  all of them, so a tooltip still waiting out its delay when its trigger
  opened a menu, or one shown again over a trigger the menu leaves
  uncovered, sat on top of the open menu. Tooltips from inside those layers
  are kept. Tested in `rbx_studio`'s `shell/tooltip.rs`.
- `src/window.rs`: the `on_hit_test_window_control` callback (Windows'
  `WM_NCHITTEST`) answers from the pointer's position now
  (`window_control_at`), not from the hit test of the last mouse event.
  When the pointer jumped (a click with no move before it, as a tablet or
  remote desktop sends) the stale test could still say "title bar", and
  Windows turned the press into a window drag, so the click did nothing.
- `src/window.rs`, `src/view.rs`: a cached view is reused only if nothing
  it read while it rendered has been notified since
  (`Window::notified_entities`, the notified entities before `dirty_views`
  widens them to their ancestors). Upstream only checks the view itself and
  the views drawn inside it, so a cached view rendering another entity's
  state had to observe it or go stale. This is what lets the editor's docks
  and bars render from the shell and still be cached (`shell::part_view`).
  Only notifies made outside a draw count (`WindowInvalidator::notified`):
  `gpui-component`'s `Input` notifies the window's root every time it
  renders, so counting those rebuilt every dock with a text field on every
  frame, forever.
- `src/view.rs`: `Entity::cached_to_content`, a cached view as tall as what
  it holds. Whenever it renders it is laid out from its contents, like an
  uncached view; reused, it keeps the height it was last laid out at.
- `src/app.rs`, marked "rbx-native fix": `detect_accessed_entities` returns
  every entity the callback read, not only those nothing read earlier in
  the frame, so a cached view rendering from the root view's state counts
  the root as read. Both tested in `rbx_studio`'s `shell/part_view/tests.rs`.
- `src/view.rs`, `src/window.rs`: a `cached_to_content` view keeps the
  element state its render read (`Window::reuse_layout`, and
  `ViewElementState::layout_range`). It renders while it is laid out, ahead
  of the prepaint range a reused view carries over, so every frame the view
  sat out dropped that state: the next render made each popup's anchor,
  hover blend and `use_state` anew, and the popups asked for another frame
  to find their triggers again. Tested in the same file.
- `src/frame_times.rs` (new), `src/window.rs`: `frame_times()`, the frames
  the windows have drawn and what `Window::draw` and the present after it
  took, as totals. The 3D viewport's statistics line reads it
  (`workspace_view::stats`): a view fed pictures from another thread cannot
  time the frame they land in from its own code.

GPUI has no property transitions of its own, so this is what lets every
`hover`/`group_hover` style in the editor — and in `gpui-base`'s widgets —
fade without each call site animating a value by hand. With no
`HoverTransition` set (or a zero duration, or `App::reduce_motion`), and for
elements without an id (no element state to keep a blend in), hover snaps
exactly as upstream's does. `rbx_studio` sets it in `scale::install`
(`tokens::DURATION_HOVER`) and tests it in `scale/hover_tests.rs`, since
this crate's own tests need fonts from outside it and do not build here.

- `src/assets.rs`: `RenderImage::into_frames`, an image's frames back, so
  the 3D viewport's render thread can read its next frame into the buffer of
  one the UI thread has finished with (`workspace_view::pump::handed`)
  instead of allocating 8 to 33 MB per frame. Tested there.

To upgrade GPUI: re-copy the matching `gpui-pre` from
`~/.cargo/registry/src/*/`, drop the example and test targets from its
`Cargo.toml`, re-apply the marked pieces, and bump the version.

## `gpui-pre-apple` (0.3.4, Apache-2.0, `zed-industries/zed`'s `gpui_apple` as published)

Unmodified crates.io 0.3.4 source (its `Cargo.lock` and `.cargo-ok` dropped)
but for one fix in `src/metal_renderer.rs`, marked "rbx-native fix": the
sprite and path pipelines blend the destination alpha with
`OneMinusSourceAlpha` instead of `One`. Upstream adds the alphas of
stacked shapes, so on macOS a 67% dock over a 67% background came out fully
opaque (Linux and Windows composite them as 89%), and see-through themes
showed nothing behind the docks, ribbon or text boxes. Colour blending is
unchanged; only the window's coverage, which the macOS compositor reads,
is. Re-apply it (two lines) when upgrading with `gpui-pre`.


## `gpui-pre-windows` (0.3.4, Apache-2.0, `zed-industries/zed`'s `gpui_windows` as published)

Unmodified crates.io 0.3.4 source (its `Cargo.lock` and `.cargo-ok` dropped)
but for the same fix as `gpui-pre-apple`, in `src/directx_renderer.rs` and
marked "rbx-native fix": the main and path-sprite blend states use
`D3D11_BLEND_INV_SRC_ALPHA` for the destination alpha instead of
`D3D11_BLEND_ONE`. Upstream adds the alphas of stacked shapes, so on
Windows the DirectComposition swap chain came out opaque under every
see-through theme. Re-apply it (two lines) when upgrading with `gpui-pre`.

Also marked "rbx-native fix", in `src/directx_renderer.rs`:
`CreateTargetForHwnd` gets `topmost: false`, so the editor's composition
tree sits behind child windows. Upstream draws it on top, which hid the
embedded Roblox client (a child `HWND` over the 3D view) under the editor.

And in `src/platform.rs`, the save dialog's file types come from the
suggested name's extension (`place.rbxl` offers Roblox place, Roblox XML
place, then All files) instead of only "All files", and a dialog with no
active window of ours to hang off uses our first window, so it opens over
the editor rather than in the screen's corner.

And one more in `src/window.rs`, marked the same way: `WindowBorderOffset`
measures how far the client area sits in from the window's left and top
edge (`ClientToScreen`) and `calculate_window_rect`/`calculate_client_rect`
use that instead of half of each offset. A window with a hidden title bar
has no frame at the top, so upstream opened it half the bottom frame
(about 4 px at 125%) above the bounds it was given, and a window reopened
at its saved bounds crept up every time.

And, in the same file, a `WindowKind::Floating` window is created owned by
the root owner of the window active when it opens (`GetActiveWindow`,
`GetAncestor(GA_ROOTOWNER)`) and without `WS_EX_APPWINDOW`. Upstream made it
a plain top-level window, so a torn-out plugin dock went behind the editor
the moment the editor was clicked. Owned, it stays above the editor, hides
with it when minimized and has no taskbar button of its own.

And in `src/events.rs`, `handle_mouse_move_msg` drops a `WM_MOUSEMOVE` at
the position the last one had (`WindowsWindowState::last_move`, reset when
the pointer leaves). Windows sends one without any movement after
`ReleaseCapture`, a window showing or hiding and so on; clicking a dialog's
Cancel then reached the 3D view under it as a fresh hover at the click
point, which looked like the click went through. Tested in `events.rs`'s
`rbx_native_tests`.

And in `src/window.rs`, `zoom` restores a maximized window (`SW_RESTORE`)
and maximizes any other, the toggle macOS's `zoom:` and the Linux backends
already do. Upstream always sent `SW_MAXIMIZE`, so the maximize button the
editor and Home draw in their own title bars could maximize a window but
never restore it; only a title-bar double click or the snap keys could.

And in `src/direct_write.rs`, marked the same way: `DrawGlyphRun` starts a
left-to-right glyph run at the `baselineOriginX` DirectWrite gives it when
that is further right than the advances summed so far, and `layout_line`
takes the layout's `widthIncludingTrailingWhitespace` when it is wider than
that sum. DirectWrite places a tab stop by moving the next run's origin,
not through the tab glyph's advance, so upstream drew every tab zero-wide:
a tab-indented script showed flush left in the Script Editor while the
caret's column still counted the tabs.
DirectWrite also draws no glyph for a tab, so `DrawGlyphRun` puts an
invisible one (the font's space) for each character it skipped across the
gap: `LineLayout::x_for_index` looks for the first glyph at or past an
index, and without them the caret at a tab was drawn after it.


## `gpui-pre-wgpu` (0.3.4, Apache-2.0, `zed-industries/zed`'s `gpui_wgpu` as published)

GPUI's renderer on Linux. Unmodified crates.io 0.3.4 source (its `benches/`,
`Cargo.lock` and `.cargo-ok` dropped, and the `[[bench]]` entry with them)
but for two changes to the sprite atlas in `src/wgpu_atlas.rs`, both marked
"rbx-native addition", for an image replaced every frame (the 3D viewport's
frame, read back from the viewer's own GPU device):

- A texture left holding nothing is kept as `WgpuAtlasState::spare` and
  taken again by the next texture of its size and format. Upstream freed it
  and made a new one, so every viewport frame destroyed and created a
  whole-frame texture.
- Tiles whose format needs no swizzle (`Bgra8Unorm`, what the surface uses)
  are written with `write_texture` as they are inserted, from the image's
  own bytes. Upstream first copied every upload into a `Vec` and wrote it at
  the start of the next draw: one more whole-frame copy per frame. Writes
  are queue-ordered, so they still land before the frame that draws them.

Tested in the file's own test module (`a_whole_frame_replaced_reuses_its_texture`).
The crate's tests don't run in the workspace, and as published its other
test modules don't build (they want a font file and `naga` it doesn't
ship), so run them in a copy of the crate with those modules cut off and
a `[workspace]` table added: `cargo test --lib wgpu_atlas`, on a machine
with a GPU. Re-apply both when upgrading with `gpui-pre`.

## `luau0-src` (0.24.5+luau751, MIT, `mlua-rs/luau-src-rs`)

luau0-src 0.24.0+luau747 (its `testcrate` dropped, and its `[workspace]`
with it) with the Luau sources under `luau/` (`Ast`, `Bytecode`, `CodeGen`,
`Common`, `Compiler`, `Config`, `Inliner`, `Require`, `VM`) replaced by
upstream `luau-lang/luau`'s 0.751 release, unmodified, and the version
raised to 0.24.5+luau751 so mlua-sys's `luau0-src = "0.24.0"` takes it.
`luau/Custom` (mlua's `luau_setfflag` and two helpers) is luau0-src's own,
plus `luau_getfflag` and `luau_getfint` in `lflags.cpp`, marked `rbx-native
patch`, which read a flag back for the Command Bar's `game:GetFastFlag` and
`GetFastInt`. Raise the patch version along with a change under `Custom`:
mlua-sys only rebuilds the C++ when the package's version moves (the same
goes for the patches below).
A patch, marked `rbx-native patch` in `Compiler/src/Compiler.cpp`: the
fast `pcall`/`xpcall` call is only compiled for a global left out of
`mutableGlobals`. Scripts run in a safe environment, where the fast call
goes straight to the builtin; `rbx_lua` lists `pcall`/`xpcall` as mutable
so a call reaches its own `pcall`, which hands scripts a binding error's
message rather than its error object. Re-apply it on a bump.
A third, marked `rbx-native patch` in `VM/src/ltablib.cpp` and
`VM/src/lbuiltins.cpp`: `table.unpack` stops at 8000 values, Roblox's
`LUAI_MAXCSTACK`, where mlua builds with 1000000 ("too many results to
unpack" for `table.unpack({}, 1, 10000)`, as in Studio). And a fourth in
`VM/src/loslib.cpp`: `os.date("!...")` before 1970 is nil, as the local
form already was (Roblox's Windows `gmtime` has no such date). Re-apply
both on a bump.
(Up to 0.750 a second patch in `VM/src/lmem.cpp` kept `luaM_toobig`'s old
"memory allocation error: block too big", which a live Roblox server still
gives for `buffer.create(2^30 + 1)`, the `ScriptLimits` golden. 0.751 put
the detailed message behind `LuauToobigErrorDetails`, which Roblox has
off, so it's gone.)
Patched in through the root `Cargo.toml`, which also takes `mlua` and
`mlua-sys` from mlua's master at a pinned commit: no mlua release has the
Luau 0.747 C API yet (the `integer` type is gone, so the type tags moved),
and 0.747 to 0.751 changed no `VM` or `Compiler` header.

Why: scripts must parse and run as on live Roblox, the day Roblox turns a
feature on. `rbx_lua::LUAU_VERSION` records the Luau live Roblox runs, and
`luau::tests::the_linked_luau_is_not_behind_roblox` fails when this build
links an older one.

Finding Roblox's version: every fast flag a Luau release adds is in the
Studio binary that ships it and every flag it removes is gone, so compare
`strings RobloxStudioBeta.exe` against each release's
`LUAU_FASTFLAGVARIABLE`s (Studio 0.749 has none of the six flags 0.749
removed and six of the seven it added; the missing one, `LuauCompileTableFoldConditionLocals`,
only touches the experimental `if local` syntax). The flags
Roblox has on are in `https://clientsettingscdn.roblox.com/v2/settings/application/PCStudioApp`.

Bumping:

1. Download the release
   (`https://codeload.github.com/luau-lang/luau/tar.gz/refs/tags/0.NNN`) and
   replace each of the nine directories above with its `include` and `src`.
2. Raise the version here and in `vendor/luau0-src/Cargo.toml`
   (`+luauNNN`; keep it semver-compatible with what mlua-sys asks for),
   then `cargo update -p luau0-src`.
3. If the release changed `VM/include` or `Compiler/include`, mlua-sys's
   bindings must change with it: move the `mlua`/`mlua-sys` pin to an mlua
   commit that bumped to that Luau, or back to crates.io once a release has.
4. Raise `rbx_lua::LUAU_VERSION`, and refresh `ROBLOX_FFLAGS` in
   `crates/rbx_lua/src/luau.rs` from the live settings (the flags Luau's
   VM, compiler and code generator define that Roblox has on).
5. Run `cargo test -p rbx_lua luau::` and `-p rbx_bytecode` (the Bytecode
   dock's shim compiles against these headers).

Once an mlua release bundles a Luau at least as new as Roblox's, drop this
directory and the two patch lines.

## `rapier3d-f64` (0.36.1, Apache-2.0, `dimforge/rapier`)

Unmodified crates.io 0.36.1 source (its `tests/` dropped, and their
`[[test]]` entry with them), patched in through the root `Cargo.toml`'s
`[patch.crates-io]`, plus one public method in `src/geometry/collider.rs`,
marked "rbx-native addition":

- `Collider::shift_in_parent`: moves a collider in its body as a move. The
  crate's own `set_position_wrt_parent` flags a change of parent, for which
  the broad phase files the collider anew and refits its tree of the whole
  world: 4 ms a step in a city of 117,000 parts for the wheels of a few cars
  scripts drive by.

## `rustls` (0.23.44, Apache-2.0/ISC/MIT)

Unmodified crates.io source (its `tests/`, `benches/` and `examples/` dropped,
and their Cargo entries with them), patched in through the root
`Cargo.toml`'s `[patch.crates-io]`, plus one marked "rbx-native addition":
`ClientConfig::rbx_hello_extensions` makes the client send Roblox's two
private ClientHello extensions, 0xff00 and 0xff02 (RbxTransport
capabilities). Native Team Create (`crates/rbx_tc`) needs them: without them
the Team Create server answers a downgraded handshake and hangs up. Unset, it
changes nothing. Drop this once rustls can send arbitrary ClientHello
extensions.

## `wgpu-hal` (30.0.1, MIT/Apache-2.0, `gfx-rs/wgpu`)

Unmodified crates.io source (its `examples/` dropped, and their Cargo entries
with them), patched in through the root `Cargo.toml`'s `[patch.crates-io]`,
plus two changes marked "rbx-native addition". In `src/gles/egl.rs`, the
desktop OpenGL context is asked for as 4.5, then 4.3, then 3.3, where
upstream asks for 3.3 only. Mesa answers a 3.3 request with its newest
version, but the NVIDIA driver gives exactly 3.3, so naga wrote GLSL 330 for
it, which has no storage buffers, while the adapter still reported compute
shaders through `GL_ARB_compute_shader`. wgpu-core's indirect-call
validation then failed to build its compute pipelines and every
`request_device` on NVIDIA's OpenGL failed with "Parent device is lost"
(issue #575). The 3D view also reads storage buffers in its fragment shaders,
which GLSL 330 can't do either. In `src/gles/adapter.rs`, float formats
count as renderable on any desktop GL, which has had them in core since 3.0:
upstream only looks for the extension, which Mesa's llvmpipe doesn't list in
a core profile, so `R32Float` (the depth copy the 3D view reads on OpenGL)
couldn't be drawn to there. Both are still the same in wgpu-hal 31.0.1; drop
each once upstream has it.
