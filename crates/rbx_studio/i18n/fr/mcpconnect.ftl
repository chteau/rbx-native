# AI page: client setup steps
mcpconnect-client-other = Autre
mcpconnect-how-claude-code = Exécutez cette commande une fois dans un terminal. Elle ajoute le serveur à tous les projets, et claude mcp list devrait ensuite l’afficher comme connecté.
mcpconnect-how-claude-desktop = Fusionnez ceci dans le fichier de configuration ci-dessous, ou laissez « Ajouter à Claude Desktop » le faire, puis quittez et rouvrez Claude Desktop.
mcpconnect-how-cursor = Fusionnez ceci dans le fichier MCP global de Cursor (Settings › MCP › Add new global MCP server l’ouvre).
mcpconnect-how-vscode = Enregistrez ceci sous .vscode/mcp.json dans votre projet, ou exécutez MCP : Open User Configuration et fusionnez-le à cet endroit. Copilot Chat liste les outils en mode Agent.
mcpconnect-how-other = Tout client MCP qui lance un serveur stdio : donnez-lui cette commande et ces arguments.
# Add to Claude Desktop errors
mcpconnect-invalid-json = ce n’est pas du JSON valide ({ $error }), il a donc été laissé tel quel
mcpconnect-not-object = il ne contient pas d’objet JSON, il a donc été laissé tel quel
mcpconnect-servers-not-object = sa clé mcpServers n’est pas un objet, il a donc été laissé tel quel
mcpconnect-folder-missing = { $folder } n’existe pas. Installez Claude Desktop et ouvrez-le une fois, ou copiez l’extrait à la main.
mcpconnect-read-failed = impossible de lire { $path } : { $error }
mcpconnect-unchanged = { $path } n’a pas été modifié : { $why }
mcpconnect-backup-failed = impossible de sauvegarder { $path } : { $error }
mcpconnect-write-failed = impossible d’écrire { $path } : { $error }
# Test connection errors
mcpconnect-start-failed = impossible de démarrer { $path } : { $error }
mcpconnect-no-pipes = les canaux de la passerelle n’ont pas été ouverts
mcpconnect-stopped-reading = la passerelle a cessé de lire : { $error }
mcpconnect-timeout = la passerelle n’a pas répondu en 20 secondes
mcpconnect-exited = la passerelle s’est arrêtée avant de répondre
mcpconnect-unknown-error = erreur inconnue
mcpconnect-error-answer = la passerelle a répondu par une erreur : { $error }
mcpconnect-wrong-answer = autre chose que la passerelle de RbxNative a répondu
