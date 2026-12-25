#!/usr/bin/env python3
"""Parity probe: drives Roblox Studio and rbx-native through their MCP servers
with the same scenes and probes, and writes one ranked list of where
rbx-native differs (lighting and visuals, performance, behaviour).

Read README.md first. Nothing here saves, publishes or uploads anything.
"""

import argparse
import datetime
import json
import os
import re
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import behaviour  # noqa: E402
import imaging  # noqa: E402
import scenes  # noqa: E402
from mcp_client import McpClient, McpError  # noqa: E402

SIDES = ("studio", "rbxn")
NAMES = {"studio": "Roblox Studio", "rbxn": "rbx-native"}
RANK = {"high": 3, "medium": 2, "low": 1}
ARGS = None


def default_command(side):
    if side == "studio":
        if sys.platform == "darwin":
            return "/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP"
        if os.name == "nt":
            return ["cmd.exe", "/c", os.path.expandvars(r"%LOCALAPPDATA%\Roblox\mcp.bat")]
        return None
    if sys.platform == "darwin":
        return "/Applications/RbxNative.app/Contents/MacOS/RbxNative --mcp"
    return "rbxstudio --mcp"


# Process names (start of the executable's name) whose memory and CPU the
# perf probe samples from outside the editor.
PROCESS = {"studio": ("RobloxStudio",), "rbxn": ("RbxNative", "rbxstudio")}


def unwrap(text):
    """The payload a probe script returned between its <<PP>> markers."""
    found = re.search(r"<<PP>>(.*?)<<PP>>", text, re.S)
    if not found:
        raise McpError(f"no probe answer in: {text.strip()[:300]}")
    body = found.group(1)
    if "\n" not in body and "\\n" in body:
        body = body.encode().decode("unicode_escape")
    return body.strip()


class Side:
    def __init__(self, side, args, run_dir):
        self.side = side
        command = getattr(args, f"{side}_cmd") or default_command(side)
        if not command:
            raise SystemExit(f"--{side}-cmd is needed on this OS (see README)")
        self.client = McpClient(side, command, os.path.join(run_dir, f"{side}-mcp.log")).start()
        self.client.pick_studio(getattr(args, f"{side}_id"))
        self.args = args

    def luau(self, code, datamodel="Edit", timeout=150):
        return unwrap(self.client.text("execute_luau", {"code": code, "datamodel_type": datamodel}, timeout))

    def capture(self, path_stem):
        """A viewport shot from the fixed camera; returns the saved file."""
        if self.args.capture == "mcp" and self.client.has("screen_capture"):
            try:
                wanted = {"capture_id": os.path.basename(path_stem), "camera_position": list(scenes.EYE), "look_at_position": list(scenes.TARGET)}
                # Newer Studios need to be told which datamodel to shoot.
                schema = self.client.tools["screen_capture"].get("inputSchema") or {}
                if "datamodel_type" in schema.get("properties", {}):
                    wanted["datamodel_type"] = "Edit"
                data, mime = self.client.image("screen_capture", wanted)
                path = path_stem + (".png" if "png" in mime else ".jpg")
                with open(path, "wb") as file:
                    file.write(data)
                return path
            except McpError as err:
                print(f"  {self.side}: screen_capture failed ({err}); falling back to a window shot")
        return capture_window(self.side, path_stem + ".png", self.args)

    def close(self):
        self.client.close()


# --- window capture (fallback when an editor's MCP has no screen_capture) ---

WINDOW_OWNER = {"studio": "RobloxStudio", "rbxn": "RbxNative"}


def capture_window(side, path, args):
    owner = getattr(args, f"{side}_window") or WINDOW_OWNER[side]
    if sys.platform == "darwin":
        window = mac_window_id(owner)
        if window:
            subprocess.run(["screencapture", "-x", "-o", f"-l{window}", path], check=True)
        else:
            bounds = subprocess.run(
                ["osascript", "-e", f'tell application "System Events" to tell (first process whose name contains "{owner}") to get {{position, size}} of front window'],
                check=True, capture_output=True, text=True,
            ).stdout.replace(" ", "").strip()
            subprocess.run(["screencapture", "-x", f"-R{bounds}", path], check=True)
    else:
        tree = subprocess.run(["xwininfo", "-root", "-tree"], check=True, capture_output=True, text=True).stdout
        best = None
        for line in tree.splitlines():
            found = re.match(r"\s*(0x[0-9a-f]+) \"([^\"]*)\".*?(\d+)x(\d+)\+", line)
            if found and owner.lower() in found.group(2).lower():
                area = int(found.group(3)) * int(found.group(4))
                if not best or area > best[1]:
                    best = (found.group(1), area)
        if not best:
            raise McpError(f"no window titled like {owner!r}; pass --{side}-window")
        subprocess.run(["import", "-window", best[0], path], check=True)
    if not os.path.exists(path) or os.path.getsize(path) == 0:
        raise McpError(
            "the window shot came back empty: on macOS give your terminal Screen Recording "
            "permission (System Settings > Privacy & Security > Screen Recording), then rerun"
        )
    return path


def mac_window_id(owner):
    try:
        import Quartz  # pyobjc, optional
    except ImportError:
        return None
    windows = Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, Quartz.kCGNullWindowID)
    best = None
    for window in windows:
        if owner.lower() in str(window.get("kCGWindowOwnerName", "")).lower():
            bounds = window.get("kCGWindowBounds", {})
            area = bounds.get("Width", 0) * bounds.get("Height", 0)
            if not best or area > best[1]:
                best = (window["kCGWindowNumber"], area)
    return best and best[0]


# --- process sampling ---


def processes():
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss=,time=,args="], capture_output=True, text=True).stdout
    rows = []
    for line in out.splitlines():
        parts = line.split(None, 4)
        if len(parts) == 5:
            rows.append((int(parts[0]), int(parts[1]), int(parts[2]), cpu_seconds(parts[3]), parts[4]))
    return rows


def cpu_seconds(text):
    days, _, rest = text.rpartition("-")
    seconds = 0.0
    for piece in rest.split(":"):
        seconds = seconds * 60 + float(piece)
    return seconds + (int(days) * 86400 if days else 0)


def editor_usage(side, exclude):
    """(RSS MB, CPU seconds) summed over the editor's processes and children."""
    rows = processes()
    executable = re.compile(r"(?:^|[/\\])(?:%s)[\w.-]*(?:\s|$)" % "|".join(PROCESS[side]))
    wanted = getattr(ARGS, f"{side}_pid", None)
    matches = [
        row for row in rows
        if row[0] not in exclude and "--mcp" not in row[4] and "StudioMCP" not in row[4] and executable.search(row[4])
    ]
    if wanted:
        matches = [row for row in rows if row[0] == wanted]
    # Several copies running (another window, a helper): the biggest is the editor.
    roots = {max(matches, key=lambda row: row[2])[0]} if matches else set()
    picked, grew = set(roots), True
    while grew:
        grew = False
        for pid, ppid, _, _, command in rows:
            if ppid in picked and pid not in picked and pid not in exclude and "--mcp" not in command:
                picked.add(pid)
                grew = True
    rss = sum(row[2] for row in rows if row[0] in picked) / 1024
    cpu = sum(row[3] for row in rows if row[0] in picked)
    return (round(rss, 1), cpu) if picked else (None, None)


# --- the three probes ---


def settle(seconds):
    time.sleep(seconds)


def run_lighting(sides, run_dir, args, gaps, notes):
    shots = os.path.join(run_dir, "lighting")
    os.makedirs(shots, exist_ok=True)
    rows = []
    for name, body in selected(scenes.LIGHTING, args.scenes):
        print(f"lighting: {name}")
        built, files = {}, {}
        for side in SIDES:
            built[side] = sides[side].luau(scenes.scene(body))
        settle(args.settle)
        for side in SIDES:
            files[side] = sides[side].capture(os.path.join(shots, f"{name}-{side}"))
        for side in SIDES:
            if built[side] != "ok":
                notes.append(f"{NAMES[side]} refused part of scene `{name}`: {built[side]}")
        if built["studio"] != built["rbxn"]:
            gaps.append({
                "category": "behaviour", "id": f"scene-build/{name}", "severity": "medium", "score": 1,
                "summary": f"building `{name}` went differently: Studio `{built['studio'][:120]}` vs rbx-native `{built['rbxn'][:120]}`",
                "evidence": {"studio": built["studio"], "rbxn": built["rbxn"], "scene_luau": f"scripts/{name}.luau"},
            })
        studio_pic, rbxn_pic = imaging.load(files["studio"]), imaging.load(files["rbxn"])
        metrics, (a, b, heat) = imaging.compare(studio_pic, rbxn_pic)
        pair = os.path.join(shots, f"{name}-compare.png")
        imaging.write_png(pair, imaging.side_by_side([a, b, heat]))
        rows.append((name, metrics, os.path.relpath(pair, run_dir)))
        severity = grade(metrics["mean_abs_diff"], 35, 18, 8)
        if severity:
            tone = "brighter" if metrics["luma_delta"] > 0 else "darker"
            gaps.append({
                "category": "lighting",
                "id": f"lighting/{name}",
                "severity": severity,
                "score": metrics["mean_abs_diff"],
                "summary": f"`{name}`: mean pixel difference {metrics['mean_abs_diff']}/255, {metrics['pixels_off_pct']}% of pixels off; rbx-native is {abs(metrics['luma_delta'])} {tone}; worst in the {metrics['worst_region']}",
                "evidence": {"metrics": metrics, "compare_png": os.path.relpath(pair, run_dir),
                             "shots": {s: os.path.relpath(files[s], run_dir) for s in SIDES},
                             "scene_luau": f"scripts/{name}.luau"},
            })
    return rows


def grade(value, high, medium, low):
    if value >= high:
        return "high"
    if value >= medium:
        return "medium"
    if value >= low:
        return "low"
    return None


def measure(sides, side, datamodel, args, exclude):
    rss0, cpu0 = editor_usage(side, exclude)
    started = time.monotonic()
    text = sides[side].luau(scenes.measure(args.perf_seconds), datamodel, timeout=args.perf_seconds + 120)
    elapsed = time.monotonic() - started
    rss1, cpu1 = editor_usage(side, exclude)
    numbers = {}
    for line in text.splitlines():
        key, _, value = line.partition("=")
        try:
            numbers[key] = float(value)
        except ValueError:
            numbers[key] = value
    numbers["process_rss_mb"] = rss1
    numbers["process_cpu_pct"] = round(100 * (cpu1 - cpu0) / elapsed, 1) if cpu0 is not None and cpu1 is not None else None
    return numbers


def start_play(sides, args):
    for side in SIDES:
        try:
            sides[side].client.text("start_stop_play", {"is_start": True}, timeout=120)
        except McpError as err:
            print(f"  {side}: starting play: {err}")
    for side in SIDES:
        deadline = time.monotonic() + args.play_timeout
        while True:
            try:
                count = sides[side].luau('return "<<PP>>" .. #game:GetService("Players"):GetPlayers() .. "<<PP>>"', "Server", 30)
                if int(count) >= 1:
                    break
            except (McpError, ValueError):
                pass
            if time.monotonic() > deadline:
                raise McpError(f"{side}: the playtest never got a player within {args.play_timeout}s")
            time.sleep(2)
    settle(args.settle + 2)


def stop_play(sides):
    for side in SIDES:
        try:
            sides[side].client.text("start_stop_play", {"is_start": False}, timeout=120)
        except McpError as err:
            print(f"  {side}: stopping play: {err}")
    time.sleep(4)


def run_perf(sides, run_dir, args, gaps, notes, exclude):
    rows = []
    perf = [("user_place", None)] if args.user_place else selected(scenes.PERF, args.scenes)
    for name, body in perf:
        print(f"perf: {name}")
        if body is not None:
            for side in SIDES:
                sides[side].luau(scenes.scene(body), timeout=300)
        settle(args.settle)
        modes = [("Edit", "Edit")]
        if not args.no_play:
            modes.append(("Play", "Client"))
        for mode, datamodel in modes:
            if mode == "Play":
                start_play(sides, args)
            result = {}
            for side in SIDES:
                try:
                    result[side] = measure(sides, side, datamodel, args, exclude)
                    if mode == "Play":
                        server = measure(sides, side, "Server", argparse.Namespace(**{**vars(args), "perf_seconds": 2}), exclude)
                        result[side]["physics_fps"] = server.get("physics_fps")
                        result[side]["server_heartbeat_fps"] = server.get("fps")
                except McpError as err:
                    result[side] = {"error": str(err)}
                    notes.append(f"perf `{name}` {mode} on {NAMES[side]}: {err}")
            if mode == "Play":
                stop_play(sides)
            rows.append((name, mode, result))
            perf_gaps(name, mode, result, gaps)
    return rows


def perf_gaps(name, mode, result, gaps):
    studio, rbxn = result.get("studio", {}), result.get("rbxn", {})
    if "error" in rbxn and "error" not in studio:
        gaps.append({"category": "performance", "id": f"perf/{name}/{mode}/error", "severity": "high", "score": 100,
                     "summary": f"`{name}` in {mode}: rbx-native could not be measured: {rbxn['error'][:200]}", "evidence": result})
        return
    checks = []
    if mode == "Edit" and studio.get("frames", 0) > 0 and rbxn.get("frames", 1) == 0:
        gaps.append({"category": "behaviour", "id": f"perf/{name}/Edit/no-frames", "severity": "medium", "score": 1,
                     "summary": f"`{name}` in Edit: RunService's {studio.get('event')} never fired in rbx-native (Studio: {studio['fps']:.0f}/s), so Edit frame times can't be compared",
                     "evidence": result})
        rbxn = {k: v for k, v in rbxn.items() if k not in ("fps", "frame_p95_ms")}

    def ratio(key, cap=None):
        a, b = studio.get(key), rbxn.get(key)
        if not isinstance(a, (int, float)) or not isinstance(b, (int, float)) or a <= 0 or b < 0:
            return None
        if cap:
            a, b = min(a, cap), min(b, cap)
        return b / a if a else None

    fps = ratio("fps", 60)
    if fps is not None and fps < 0.8:
        checks.append(("high" if fps < 0.5 else "medium", (1 - fps) * 100, f"frame rate (capped at 60) is {fps:.0%} of Studio's ({rbxn['fps']:.0f} vs {studio['fps']:.0f} fps)"))
    p95 = ratio("frame_p95_ms")
    if p95 is not None and p95 > 1.4 and rbxn.get("frame_p95_ms", 0) > 17:
        checks.append(("high" if p95 > 2 else "medium", min(p95, 10) * 10, f"95th percentile frame time {rbxn['frame_p95_ms']:.1f} ms vs {studio['frame_p95_ms']:.1f} ms"))
    physics = ratio("physics_fps", 60)
    if physics is not None and physics < 0.8 and mode == "Play":
        checks.append(("high" if physics < 0.5 else "medium", (1 - physics) * 100, f"physics rate is {physics:.0%} of Studio's"))
    memory = ratio("process_rss_mb")
    if memory is not None and memory > 1.4:
        checks.append(("high" if memory > 2 else "medium", min(memory, 10) * 10, f"process memory {rbxn['process_rss_mb']:.0f} MB vs {studio['process_rss_mb']:.0f} MB"))
    cpu = ratio("process_cpu_pct")
    if cpu is not None and cpu > 1.5 and rbxn.get("process_cpu_pct", 0) > 30:
        checks.append(("medium", min(cpu, 10) * 8, f"CPU {rbxn['process_cpu_pct']:.0f}% vs {studio['process_cpu_pct']:.0f}%"))
    for severity, score, text in checks:
        gaps.append({"category": "performance", "id": f"perf/{name}/{mode}/{text.split()[0]}", "severity": severity,
                     "score": round(score, 1), "summary": f"`{name}` in {mode}: {text}", "evidence": result})


def run_behaviour(sides, run_dir, args, gaps, notes):
    rows = []

    folder = os.path.join(run_dir, "behaviour")
    os.makedirs(folder, exist_ok=True)

    def compare(name, where, outputs):
        for side in SIDES:
            with open(os.path.join(folder, f"{name}-{side}.txt"), "w") as file:
                file.write(outputs[side] + "\n")
        studio, rbxn = outputs["studio"].splitlines(), outputs["rbxn"].splitlines()
        diffs = [(i + 1, a, b) for i, (a, b) in enumerate(zip_longest(studio, rbxn)) if a != b]
        rows.append((name, where, outputs, diffs))
        if diffs:
            erred = any(failed(a) != failed(b) for _, a, b in diffs)
            gaps.append({
                "category": "behaviour", "id": f"behaviour/{name}", "severity": "high" if erred else "medium",
                "score": len(diffs),
                "summary": f"`{name}` ({where}): {len(diffs)} line(s) differ, first: Studio `{diffs[0][1]}` vs rbx-native `{diffs[0][2]}`",
                "evidence": {"diff": [{"line": n, "studio": a, "rbxn": b} for n, a, b in diffs], "probe_luau": f"scripts/behaviour-{name}.luau"},
            })

    def each(code, datamodel):
        outputs = {}
        for side in SIDES:
            try:
                outputs[side] = sides[side].luau(code, datamodel)
            except McpError as err:
                outputs[side] = "PROBE FAILED: " + re.sub(r"^\w+: execute_luau: ([^:]*:\d+: )?", "", str(err))
        return outputs

    for name, body in selected(behaviour.EDIT, args.scenes):
        print(f"behaviour: {name}")
        compare(name, "Edit", each(behaviour.wrap(body), "Edit"))

    print("behaviour: print_output")
    printed = {}
    for side in SIDES:
        try:
            sides[side].luau(behaviour.PRINT)
            time.sleep(1)
            console = sides[side].client.text("get_console_output", timeout=60)
            printed[side] = console_slice(console)
        except McpError as err:
            printed[side] = f"PROBE FAILED: {err}"
    compare("print_output", "Edit console", printed)

    if args.no_play:
        return rows
    for side in SIDES:
        sides[side].luau(scenes.scene(scenes.LIGHTING["gui_text"]))
    try:
        start_play(sides, args)
        for name, body in selected(behaviour.PLAY_SERVER, args.scenes):
            print(f"behaviour: {name} (Play, Server)")
            compare(name, "Play Server", each(behaviour.wrap(body), "Server"))
        for name, body in selected(behaviour.PLAY_CLIENT, args.scenes):
            print(f"behaviour: {name} (Play, Client)")
            compare(name, "Play Client", each(behaviour.wrap(body), "Client"))
    except McpError as err:
        notes.append(f"Play behaviour probes skipped: {err}")
    finally:
        stop_play(sides)
    return rows


def failed(line):
    return line is None or " ERR " in line or line.startswith("PROBE FAILED")


def zip_longest(a, b):
    for i in range(max(len(a), len(b))):
        yield (a[i] if i < len(a) else None, b[i] if i < len(b) else None)


def console_slice(console):
    """The probe's own printed lines, without timestamps or level prefixes."""
    lines = console.splitlines()
    begin = max((i for i, l in enumerate(lines) if f"{behaviour.PRINT_MARK}-BEGIN" in l), default=None)
    if begin is None:
        return "NO PROBE LINES IN CONSOLE OUTPUT"
    picked = []
    for line in lines[begin + 1:]:
        if f"{behaviour.PRINT_MARK}-END" in line:
            break
        line = re.sub(r"^\s*(\[?\d{1,2}:\d{2}:\d{2}(\.\d+)?\]?\s*(-\s*)?)", "", line)
        line = re.sub(r"^\s*\[?(Output|Info|Warning|Warn|Error|print|warn)\]?\s*[:\-]?\s*", "", line, flags=re.I)
        picked.append(line.rstrip())
    return "\n".join(picked)


def selected(table, wanted):
    if not wanted:
        return list(table.items())
    return [(k, v) for k, v in table.items() if k in wanted]


# --- report ---


def write_report(run_dir, info, gaps, notes, lighting, perf, behaviour_rows):
    gaps.sort(key=lambda g: (-RANK[g["severity"]], -g["score"]))
    for n, gap in enumerate(gaps, 1):
        gap["rank"] = n
    with open(os.path.join(run_dir, "gaps.json"), "w") as file:
        json.dump({**info, "gaps": gaps, "notes": notes}, file, indent=2)
    out = [f"# Parity probe report\n", f"Run {info['run']}  ", f"Roblox Studio: {info['versions'].get('studio')}  ",
           f"rbx-native: {info['versions'].get('rbxn')}  ", f"Probes: {', '.join(info['probes'])}\n"]
    counts = {s: sum(1 for g in gaps if g["severity"] == s) for s in RANK}
    out.append(f"**{len(gaps)} gaps**: {counts['high']} high, {counts['medium']} medium, {counts['low']} low.\n")
    out.append("## Ranked gaps\n")
    if not gaps:
        out.append("Nothing over the thresholds.\n")
    else:
        out.append("| # | Severity | Area | Gap |\n|---|---|---|---|")
        for g in gaps:
            out.append(f"| {g['rank']} | {g['severity']} | {g['category']} | {g['summary'].replace('|', '/')} |")
        out.append("")
    if lighting:
        out.append("## Lighting and visuals\n")
        out.append("Each picture is Studio, rbx-native, then the difference (black = same, red to yellow = further apart).\n")
        out.append("| Scene | Mean diff | Pixels off | Luma Studio / rbx-native | Mean RGB Studio / rbx-native | Worst region |\n|---|---|---|---|---|---|")
        for name, m, _ in lighting:
            out.append(f"| {name} | {m['mean_abs_diff']} | {m['pixels_off_pct']}% | {m['luma_studio']} / {m['luma_rbxn']} | {m['rgb_studio']} / {m['rgb_rbxn']} | {m['worst_region']} |")
        out.append("")
        for name, _, pair in lighting:
            out.append(f"### {name}\n\n![{name}]({pair})\n")
    if perf:
        out.append("## Performance\n")
        out.append("Frame times come from RenderStepped (Heartbeat where that can't be used) inside each editor; memory and CPU are the editor's own processes, read with `ps`.\n")
        keys = ("fps", "frame_p50_ms", "frame_p95_ms", "physics_fps", "memory_mb", "process_rss_mb", "process_cpu_pct", "parts")
        out.append("| Scene | Mode | Side | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 3))
        for name, mode, result in perf:
            for side in SIDES:
                r = result.get(side, {})
                if "error" in r:
                    out.append(f"| {name} | {mode} | {NAMES[side]} | error: {r['error'][:80]} |")
                else:
                    out.append(f"| {name} | {mode} | {NAMES[side]} | " + " | ".join(fmt(r.get(k)) for k in keys) + " |")
        out.append("")
    if behaviour_rows:
        out.append("## Behaviour\n")
        for name, where, outputs, diffs in behaviour_rows:
            out.append(f"### {name} ({where}): {'same' if not diffs else f'{len(diffs)} line(s) differ'}\n")
            if diffs:
                out.append("| Line | Studio | rbx-native |\n|---|---|---|")
                for n, a, b in diffs:
                    out.append(f"| {n} | `{(a or '(none)').replace('|', '/')}` | `{(b or '(none)').replace('|', '/')}` |")
                out.append("")
    if notes:
        out.append("## Notes\n")
        out += [f"- {n}" for n in notes]
    with open(os.path.join(run_dir, "REPORT.md"), "w") as file:
        file.write("\n".join(out) + "\n")


def fmt(value):
    if value is None:
        return "-"
    if isinstance(value, float):
        return f"{value:.1f}"
    return str(value)


def write_scripts(run_dir):
    folder = os.path.join(run_dir, "scripts")
    os.makedirs(folder, exist_ok=True)
    for name, body in {**scenes.LIGHTING, **scenes.PERF}.items():
        with open(os.path.join(folder, f"{name}.luau"), "w") as file:
            file.write(scenes.scene(body))
    for name, body in {**behaviour.EDIT, **behaviour.PLAY_SERVER, **behaviour.PLAY_CLIENT}.items():
        with open(os.path.join(folder, f"behaviour-{name}.luau"), "w") as file:
            file.write(behaviour.wrap(body))
    with open(os.path.join(folder, "measure.luau"), "w") as file:
        file.write(scenes.measure(5))


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--only", choices=("lighting", "perf", "behaviour"), action="append", help="run only this probe (repeatable)")
    parser.add_argument("--scenes", nargs="+", help="only these scene or probe names")
    parser.add_argument("--dry-run", action="store_true", help="write the probe place and scripts, connect to nothing")
    parser.add_argument("--prepare", action="store_true", help="write probe-base.rbxlx and stop")
    parser.add_argument("--out", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "runs"))
    parser.add_argument("--studio-cmd", help="command that starts Studio's MCP server")
    parser.add_argument("--rbxn-cmd", help="command that starts rbx-native's MCP bridge")
    parser.add_argument("--studio-id", help="studio_id to use when several Studio windows are open")
    parser.add_argument("--rbxn-id", help="studio_id to use when several rbx-native windows are open")
    parser.add_argument("--studio-window", help="window title/owner to capture for Studio (window capture only)")
    parser.add_argument("--rbxn-window", help="window title/owner to capture for rbx-native (window capture only)")
    parser.add_argument("--capture", choices=("mcp", "window"), default="mcp")
    parser.add_argument("--user-place", action="store_true", help="read-only perf on the place already open in both editors; builds nothing")
    parser.add_argument("--no-play", action="store_true", help="skip everything that needs a playtest")
    parser.add_argument("--perf-seconds", type=float, default=6)
    parser.add_argument("--settle", type=float, default=3, help="seconds to let a scene render before a shot")
    parser.add_argument("--play-timeout", type=float, default=90)
    parser.add_argument("--studio-pid", type=int, help="Studio's process id, when ps finds the wrong one")
    parser.add_argument("--rbxn-pid", type=int, help="rbx-native's process id, when ps finds the wrong one")
    global ARGS
    args = ARGS = parser.parse_args()
    probes = args.only or ["lighting", "perf", "behaviour"]
    if args.user_place:
        probes = ["perf"]

    base = os.path.join(args.out, "probe-base.rbxlx")
    os.makedirs(args.out, exist_ok=True)
    with open(base, "w") as file:
        file.write(scenes.base_place())
    if args.prepare:
        print(f"Wrote {base}. Open it in both Roblox Studio and rbx-native, then run this again without --prepare.")
        return

    run = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    run_dir = os.path.join(args.out, run)
    os.makedirs(run_dir)
    write_scripts(run_dir)
    if "lighting" in probes and imaging.decoder() is None:
        raise SystemExit("No image decoder: install Pillow (python3 -m pip install --user Pillow) or ImageMagick, or use --only perf/behaviour.")

    if args.dry_run:
        print(f"Dry run: probe place {base}, scripts in {run_dir}/scripts")
        print(f"Studio MCP command: {args.studio_cmd or default_command('studio')}")
        print(f"rbx-native MCP command: {args.rbxn_cmd or default_command('rbxn')}")
        print(f"Image decoder: {imaging.decoder()}")
        for probe in probes:
            items = {"lighting": scenes.LIGHTING, "perf": scenes.PERF, "behaviour": {**behaviour.EDIT, **behaviour.PLAY_SERVER, **behaviour.PLAY_CLIENT}}[probe]
            print(f"{probe}: {', '.join(name for name, _ in selected(items, args.scenes))}")
        return

    sides = {}
    try:
        for side in SIDES:
            print(f"connecting to {NAMES[side]}...")
            sides[side] = Side(side, args, run_dir)
            with open(os.path.join(run_dir, f"{side}-tools.json"), "w") as file:
                json.dump(sides[side].client.tools, file, indent=1)
        exclude = {sides[s].client.proc.pid for s in SIDES}
        versions = {}
        for side in SIDES:
            server = sides[side].client.server_info
            luau_version = sides[side].luau('return "<<PP>>" .. version() .. "<<PP>>"')
            versions[side] = f"{server.get('name', '?')} {server.get('version', '')}, version() {luau_version}"
            if not args.user_place:
                marked = sides[side].luau(f'return "<<PP>>" .. tostring(workspace:GetAttribute("{scenes.MARK}")) .. "<<PP>>"')
                if marked != "true":
                    raise SystemExit(f"{NAMES[side]} doesn't have probe-base.rbxlx open (or several windows are open: pass --{side}-id). Nothing was changed.")
        gaps, notes = [], []
        lighting = perf = behaviour_rows = None
        if "lighting" in probes:
            lighting = run_lighting(sides, run_dir, args, gaps, notes)
        if "perf" in probes:
            perf = run_perf(sides, run_dir, args, gaps, notes, exclude)
        if "behaviour" in probes:
            behaviour_rows = run_behaviour(sides, run_dir, args, gaps, notes)
        if not args.user_place:
            for side in SIDES:
                sides[side].luau(scenes.clear())
        info = {"run": run, "versions": versions, "probes": probes, "platform": sys.platform}
        write_report(run_dir, info, gaps, notes, lighting, perf, behaviour_rows)
        print(f"\nDone: {os.path.join(run_dir, 'REPORT.md')} ({len(gaps)} gaps). Close both editors without saving.")
    finally:
        for side in sides.values():
            side.close()


if __name__ == "__main__":
    main()
