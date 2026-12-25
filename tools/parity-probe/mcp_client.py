"""A small MCP client over stdio: launches the editor's MCP command and calls tools.

Both Roblox Studio (StudioMCP / mcp.bat) and rbx-native (`--mcp`) speak MCP
over the launched process's stdin/stdout, one JSON-RPC message per line.
"""

import base64
import json
import os
import queue
import shlex
import signal
import subprocess
import threading
import time


class McpError(RuntimeError):
    pass


class McpClient:
    def __init__(self, label, command, log_path):
        self.label = label
        self.command = command
        self.log = open(log_path, "a", encoding="utf-8")
        argv = command if isinstance(command, list) else shlex.split(command)
        self.proc = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self.log,
            text=True,
            encoding="utf-8",
            bufsize=1,
            # Its own process group, so closing it also ends what it started
            # (Wine's helpers, a Flatpak sandbox).
            start_new_session=os.name != "nt",
        )
        self.replies = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self._read, daemon=True).start()
        self.tools = {}
        self.studio_id = None

    def _read(self):
        for line in self.proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                message = json.loads(line)
            except ValueError:
                self.log.write(f"[non-json stdout] {line[:300]}\n")
                continue
            if "id" in message and ("result" in message or "error" in message):
                self.replies.put(message)
        self.replies.put(None)

    def _send(self, message):
        self.log.write(f">> {json.dumps(message)[:500]}\n")
        self.log.flush()
        self.proc.stdin.write(json.dumps(message) + "\n")
        self.proc.stdin.flush()

    def request(self, method, params=None, timeout=60):
        self.next_id += 1
        wanted = self.next_id
        self._send({"jsonrpc": "2.0", "id": wanted, "method": method, "params": params or {}})
        deadline = time.monotonic() + timeout
        while True:
            left = deadline - time.monotonic()
            if left <= 0:
                raise McpError(f"{self.label}: {method} timed out after {timeout}s")
            try:
                reply = self.replies.get(timeout=left)
            except queue.Empty:
                continue
            if reply is None:
                raise McpError(f"{self.label}: MCP process exited (see its log)")
            if reply.get("id") != wanted:
                continue
            if "error" in reply:
                raise McpError(f"{self.label}: {method}: {reply['error'].get('message')}")
            self.log.write(f"<< {json.dumps(reply)[:500]}\n")
            return reply["result"]

    def start(self):
        try:
            return self._start()
        except Exception:
            self.close()
            raise

    def _start(self):
        self.server_info = self.request(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "parity-probe", "version": "1"},
            },
            # Studio's proxy can wait on Studio itself before it answers.
            timeout=180,
        ).get("serverInfo", {})
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        listed = self.request("tools/list", timeout=60)
        self.tools = {tool["name"]: tool for tool in listed.get("tools", [])}
        return self

    def has(self, tool):
        return tool in self.tools

    def call(self, tool, arguments=None, timeout=150):
        arguments = dict(arguments or {})
        if self.studio_id and tool != "list_roblox_studios":
            arguments.setdefault("studio_id", self.studio_id)
        result = self.request("tools/call", {"name": tool, "arguments": arguments}, timeout)
        text = "\n".join(
            block.get("text", "") for block in result.get("content", []) if block.get("type") == "text"
        )
        if result.get("isError"):
            raise McpError(f"{self.label}: {tool}: {text.strip()[:400]}")
        return result, text

    def text(self, tool, arguments=None, timeout=150):
        return self.call(tool, arguments, timeout)[1]

    def image(self, tool, arguments=None, timeout=150):
        """The first image block a tool answered, as (bytes, mime type)."""
        result, text = self.call(tool, arguments, timeout)
        for block in result.get("content", []):
            if block.get("type") == "image":
                return base64.b64decode(block["data"]), block.get("mimeType", "image/jpeg")
        raise McpError(f"{self.label}: {tool} answered no image: {text[:200]}")

    def pick_studio(self, wanted=None):
        """Settles which editor the calls go to: `wanted`, or the only one listed."""
        if wanted:
            self.studio_id = wanted
            return wanted
        if not self.has("list_roblox_studios"):
            return None
        # Studio's server lists nothing for its first seconds, until the open
        # editors have found it.
        for _ in range(15):
            ids = studio_ids(self.text("list_roblox_studios", timeout=30))
            if ids:
                break
            time.sleep(1)
        if len(ids) == 1:
            self.studio_id = ids[0]
        elif len(ids) > 1:
            raise McpError(
                f"{self.label}: several editors are open ({', '.join(ids)}); "
                f"pass the one with the probe place via --{self.label}-id"
            )
        return self.studio_id

    def close(self):
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=5)
        except Exception:
            pass
        if os.name != "nt":
            try:
                os.killpg(self.proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
        elif self.proc.poll() is None:
            self.proc.kill()
        self.log.close()


def studio_ids(text):
    """Every studio id a list_roblox_studios answer names, whatever its shape."""
    found = []

    def walk(value):
        if isinstance(value, dict):
            for key, item in value.items():
                if key in ("studio_id", "studioId", "id") and isinstance(item, (str, int)):
                    found.append(str(item))
                else:
                    walk(item)
        elif isinstance(value, list):
            for item in value:
                walk(item)

    try:
        walk(json.loads(text))
    except ValueError:
        import re

        found += re.findall(r"studio_id[\"']?\s*[:=]\s*[\"']?([\w-]+)", text)
    return list(dict.fromkeys(found))
