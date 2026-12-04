# AI page: client setup steps
mcpconnect-client-other = Other
mcpconnect-how-claude-code = Run this once in a terminal. It adds the server for every project, and claude mcp list should then show it connected.
mcpconnect-how-claude-desktop = Merge this into the config file below, or let Add to Claude Desktop do it, then quit and reopen Claude Desktop.
mcpconnect-how-cursor = Merge this into Cursor's global MCP file (Settings › MCP › Add new global MCP server opens it).
mcpconnect-how-vscode = Save this as .vscode/mcp.json in your project, or run MCP: Open User Configuration and merge it there. Copilot Chat lists the tools in Agent mode.
mcpconnect-how-other = Any MCP client that launches a stdio server: give it this command and these arguments.
# Add to Claude Desktop errors
mcpconnect-invalid-json = it isn't valid JSON ({ $error }), so it was left as it is
mcpconnect-not-object = it doesn't hold a JSON object, so it was left as it is
mcpconnect-servers-not-object = its mcpServers isn't an object, so it was left as it is
mcpconnect-folder-missing = { $folder } doesn't exist. Install Claude Desktop and open it once, or copy the snippet by hand.
mcpconnect-read-failed = couldn't read { $path }: { $error }
mcpconnect-unchanged = { $path } wasn't changed: { $why }
mcpconnect-backup-failed = couldn't back up { $path }: { $error }
mcpconnect-write-failed = couldn't write { $path }: { $error }
# Test connection errors
mcpconnect-start-failed = couldn't start { $path }: { $error }
mcpconnect-no-pipes = the bridge's pipes weren't opened
mcpconnect-stopped-reading = the bridge stopped reading: { $error }
mcpconnect-timeout = the bridge didn't answer within 20 seconds
mcpconnect-exited = the bridge exited before answering
mcpconnect-unknown-error = unknown error
mcpconnect-error-answer = the bridge answered with an error: { $error }
mcpconnect-wrong-answer = something other than RbxNative's bridge answered
