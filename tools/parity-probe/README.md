# Parity probe

Runs the same scenes and Luau probes in real Roblox Studio and in rbx-native,
side by side, and writes one ranked list of where rbx-native differs:
lighting and visuals, performance, behaviour.

It only drives the two editors through their own MCP servers (the same tools
on both sides: `execute_luau`, `screen_capture`, `start_stop_play`,
`get_console_output`) and compares what comes out. It never saves, publishes
or uploads anything, and it only builds into its own throwaway place.

## What it checks

- **lighting**: 16 scenes built by Luau into the probe place: each
  `Lighting.Technology` (Future, ShadowMap, Voxel, Compatibility), sunset,
  Brightness/Exposure, flat light with no environment light, Ambient /
  OutdoorAmbient / ColorShift, fog, Atmosphere + Sky, post effects
  (ColorCorrection, Bloom, SunRays, DepthOfField) with a Neon bar, night
  with shadow-casting Point/Spot/Surface lights, a 39-material grid,
  transparency and glass, Decal and Texture, and SurfaceGui / BillboardGui /
  ScreenGui text with UICorner and UIStroke. Each scene is shot from the same
  camera (`screen_capture` with a fixed camera position) in both editors; the
  shots are lined up (same height, the wider one trimmed at the sides, so the
  70 degree vertical field of view matches) and diffed.
- **perf**: an empty scene, the props scene, 5000 parts, 800 unanchored
  falling parts, 200 shadow-casting lights with 150 BillboardGuis. Each is
  measured in Edit and in Play: frame rate and frame time p50/p95/max from
  RenderStepped (Heartbeat where that isn't allowed), physics rate
  (`workspace:GetRealPhysicsFPS()` on the server), `Stats` memory, and the
  editor process's own RSS and CPU read with `ps`. Frame rates are compared
  capped at 60, so a 240 Hz Studio doesn't make a 60 fps rbx-native a gap.
- **behaviour**: Luau probes run as Edit code (value printing, CFrame math,
  property coercion and clamping, instance tree and attributes, event and
  task ordering, services and strings, raycasts and bounding boxes), a print
  probe read back through the Output (`get_console_output`), and in Play a
  physics drop and server/client world checks. Every line each probe returns
  is diffed.

## Output

`runs/<date-time>/` holds:

- `REPORT.md`: the ranked gap list, then every scene's numbers and pictures,
  the perf table and each behaviour diff;
- `gaps.json`: the same gaps for fix agents (`rank`, `severity`, `category`,
  `summary`, and `evidence` with the metrics, image paths and the probe's
  Luau);
- `lighting/<scene>-studio.jpg`, `-rbxn.jpg`, `-compare.png` (Studio,
  rbx-native, difference heatmap);
- `scripts/`: every Luau script it ran, to replay one by hand in either
  command bar;
- `*-mcp.log` and `*-tools.json`: the raw MCP traffic and each side's tools.

Severity: lighting by mean pixel difference (8, 18, 35 out of 255 for low,
medium, high); perf when rbx-native is under 80% / 50% of Studio's frame or
physics rate, or uses 1.4x / 2x its memory; behaviour is high when one side
errors and the other doesn't, else medium.

## Running it on a Mac

You need Python 3 (`python3 --version`; the Xcode command line tools have
one). Nothing to install: images are decoded with macOS's own `sips`.
Pillow is used instead when it's installed.

1. **Turn on Studio's MCP server.** In Roblox Studio open the Assistant,
   then `...` > Manage MCP Servers, and turn on **Enable Studio as MCP
   server**. Restart Studio. (Roblox's docs: Studio > MCP.)
2. **rbx-native**: install it in `/Applications` (the app is
   `RbxNative.app`). Its MCP is always on; Settings > MCP shows the exact
   command if yours lives somewhere else, pass it with `--rbxn-cmd`.
3. **Write the probe place**:

   ```sh
   cd tools/parity-probe
   python3 parity_probe.py --prepare
   ```

   That writes `runs/probe-base.rbxlx`.
4. **Open it in both editors** (Studio: File > Open from File; rbx-native:
   File > Open), and close any other place, so each editor has exactly one
   window. Make the two windows the same size and put them side by side,
   both fully visible. Don't touch them while the probe runs (about 15
   minutes for everything).
5. **Run it**:

   ```sh
   python3 parity_probe.py
   ```

   or one part at a time: `--only lighting`, `--only perf`,
   `--only behaviour` (repeatable). `--scenes fog materials` limits it to
   some scenes or probes, `--no-play` skips everything that needs a
   playtest, `--dry-run` writes the scripts and prints the plan without
   connecting to anything.
6. When it ends, **close both editors without saving**. Send me the whole
   `runs/<date-time>/` folder (zip it), not just REPORT.md: the shots and
   gaps.json are what fixes start from.

Optional: `python3 parity_probe.py --user-place` measures performance on
whatever place you already have open in both editors (Edit and Play). It
builds and changes nothing, but don't save afterwards anyway.

### If Studio's screen_capture fails

The probe falls back to a shot of the editor's window with `screencapture`.
macOS asks once for **Screen Recording** permission for your terminal
(System Settings > Privacy & Security > Screen Recording, tick Terminal or
iTerm, then quit and reopen it). `--capture window` forces window shots for
both sides. For the exact window id it uses `pyobjc` if installed
(`python3 -m pip install --user pyobjc-framework-Quartz`), else the front
window's bounds from System Events, so keep the editor windows unobstructed.

### If something goes wrong

- "doesn't have probe-base.rbxlx open": that editor has another place in
  front, or several windows. Pass `--studio-id` / `--rbxn-id` with the id
  `list_roblox_studios` gives (it's in `runs/<run>/<side>-mcp.log`).
- Studio's MCP command is
  `/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP`; pass another
  path with `--studio-cmd` if Studio lives elsewhere.
- Lots of "Dangerous command" or permission prompts in rbx-native: allow
  MCP scripts in Settings > Permissions for the run.

## Linux and Windows

The same script runs anywhere both MCP commands do. On Windows the Studio
default is `cmd.exe /c %LOCALAPPDATA%\Roblox\mcp.bat`. On Linux there is no
default Studio command (Studio only runs there under Wine): pass
`--studio-cmd`, and window shots use `xwininfo` + ImageMagick `import`.
