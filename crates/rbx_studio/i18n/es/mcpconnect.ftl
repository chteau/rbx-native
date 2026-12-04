# AI page: client setup steps
mcpconnect-client-other = Otro
mcpconnect-how-claude-code = Ejecuta esto una vez en una terminal. Agrega el servidor para todos los proyectos, y luego claude mcp list debería mostrarlo conectado.
mcpconnect-how-claude-desktop = Combina esto con el archivo de configuración de abajo, o deja que Agregar a Claude Desktop lo haga, y luego cierra y vuelve a abrir Claude Desktop.
mcpconnect-how-cursor = Combina esto con el archivo MCP global de Cursor (Settings › MCP › Add new global MCP server lo abre).
mcpconnect-how-vscode = Guarda esto como .vscode/mcp.json en tu proyecto, o ejecuta MCP: Open User Configuration y combínalo ahí. Copilot Chat muestra las herramientas en el modo Agent.
mcpconnect-how-other = Cualquier cliente MCP que inicie un servidor stdio: dale este comando y estos argumentos.
# Add to Claude Desktop errors
mcpconnect-invalid-json = no es JSON válido ({ $error }), así que se dejó como estaba
mcpconnect-not-object = no contiene un objeto JSON, así que se dejó como estaba
mcpconnect-servers-not-object = su mcpServers no es un objeto, así que se dejó como estaba
mcpconnect-folder-missing = { $folder } no existe. Instala Claude Desktop y ábrelo una vez, o copia el fragmento a mano.
mcpconnect-read-failed = no se pudo leer { $path }: { $error }
mcpconnect-unchanged = { $path } no se modificó: { $why }
mcpconnect-backup-failed = no se pudo respaldar { $path }: { $error }
mcpconnect-write-failed = no se pudo escribir { $path }: { $error }
# Test connection errors
mcpconnect-start-failed = no se pudo iniciar { $path }: { $error }
mcpconnect-no-pipes = no se abrieron las tuberías del puente
mcpconnect-stopped-reading = el puente dejó de leer: { $error }
mcpconnect-timeout = el puente no respondió en 20 segundos
mcpconnect-exited = el puente se cerró antes de responder
mcpconnect-unknown-error = error desconocido
mcpconnect-error-answer = el puente respondió con un error: { $error }
mcpconnect-wrong-answer = respondió algo que no es el puente de RbxNative
