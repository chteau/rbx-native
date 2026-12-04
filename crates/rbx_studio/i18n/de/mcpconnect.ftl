# AI page: client setup steps
mcpconnect-client-other = Andere
mcpconnect-how-claude-code = Führen Sie dies einmal im Terminal aus. Der Server wird für jedes Projekt hinzugefügt, und claude mcp list sollte ihn dann als verbunden anzeigen.
mcpconnect-how-claude-desktop = Fügen Sie dies in die Konfigurationsdatei unten ein oder überlassen Sie das „Zu Claude Desktop hinzufügen“, dann beenden Sie Claude Desktop und öffnen es erneut.
mcpconnect-how-cursor = Fügen Sie dies in die globale MCP-Datei von Cursor ein (Settings › MCP › Add new global MCP server öffnet sie).
mcpconnect-how-vscode = Speichern Sie dies als .vscode/mcp.json in Ihrem Projekt, oder führen Sie MCP: Open User Configuration aus und fügen Sie es dort ein. Copilot Chat listet die Werkzeuge im Agent-Modus auf.
mcpconnect-how-other = Jeder MCP-Client, der einen stdio-Server startet: Geben Sie ihm diesen Befehl und diese Argumente.
# Add to Claude Desktop errors
mcpconnect-invalid-json = sie ist kein gültiges JSON ({ $error }) und wurde daher nicht verändert
mcpconnect-not-object = sie enthält kein JSON-Objekt und wurde daher nicht verändert
mcpconnect-servers-not-object = ihr mcpServers ist kein Objekt, daher wurde sie nicht verändert
mcpconnect-folder-missing = { $folder } existiert nicht. Installieren Sie Claude Desktop und öffnen Sie es einmal, oder kopieren Sie das Snippet von Hand.
mcpconnect-read-failed = { $path } konnte nicht gelesen werden: { $error }
mcpconnect-unchanged = { $path } wurde nicht geändert: { $why }
mcpconnect-backup-failed = { $path } konnte nicht gesichert werden: { $error }
mcpconnect-write-failed = { $path } konnte nicht geschrieben werden: { $error }
# Test connection errors
mcpconnect-start-failed = { $path } konnte nicht gestartet werden: { $error }
mcpconnect-no-pipes = die Pipes der Bridge wurden nicht geöffnet
mcpconnect-stopped-reading = die Bridge liest nicht mehr: { $error }
mcpconnect-timeout = die Bridge hat nicht innerhalb von 20 Sekunden geantwortet
mcpconnect-exited = die Bridge wurde beendet, bevor sie antwortete
mcpconnect-unknown-error = unbekannter Fehler
mcpconnect-error-answer = die Bridge antwortete mit einem Fehler: { $error }
mcpconnect-wrong-answer = etwas anderes als die Bridge von RbxNative hat geantwortet
