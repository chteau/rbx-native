# AI page: client setup steps
mcpconnect-client-other = Other
mcpconnect-how-claude-code = Run this once in a terminal. It adds the server for every project, and claude mcp list should then show it connected, arr.
mcpconnect-how-claude-desktop = Merge this into the config file below, or let Add to Claude Desktop do it, then quit and reopen Claude Desktop, matey.
mcpconnect-how-cursor = Merge this into Cursor's global MCP file (Settings › MCP › Add new global MCP server opens it), arr.
mcpconnect-how-vscode = Stow this as .vscode/mcp.json in yer project, or run MCP: Open User Configuration and merge it there. Copilot Chat lists the tools in Agent mode.
mcpconnect-how-other = Any MCP client that launches a stdio server: give it this command and these arguments, savvy?
# Add to Claude Desktop errors
mcpconnect-invalid-json = it ain't valid JSON ({ $error }), so it were left as it be
mcpconnect-not-object = it don't hold a JSON object, so it were left as it be
mcpconnect-servers-not-object = its mcpServers ain't an object, so it were left as it be
mcpconnect-folder-missing = { $folder } don't exist. Install Claude Desktop and open it once, or copy the snippet by hand.
mcpconnect-read-failed = couldn't read { $path }: { $error }
mcpconnect-unchanged = { $path } weren't changed: { $why }
mcpconnect-backup-failed = couldn't back up { $path }, blimey: { $error }
mcpconnect-write-failed = couldn't scrawl { $path }: { $error }
# Test connection errors
mcpconnect-start-failed = couldn't launch { $path }: { $error }
mcpconnect-no-pipes = the bridge's pipes weren't opened, arr
mcpconnect-stopped-reading = the bridge quit readin': { $error }
mcpconnect-timeout = the bridge didn't answer within 20 seconds, matey
mcpconnect-exited = the bridge jumped ship before answerin'
mcpconnect-unknown-error = unknown blunder
mcpconnect-error-answer = the bridge answered with a blunder: { $error }
mcpconnect-wrong-answer = somethin' other than RbxNative's bridge answered
