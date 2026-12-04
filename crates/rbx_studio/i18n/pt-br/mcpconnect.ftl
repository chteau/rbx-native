# AI page: client setup steps
mcpconnect-client-other = Outro
mcpconnect-how-claude-code = Execute isto uma vez em um terminal. O servidor é adicionado a todos os projetos, e claude mcp list deve então mostrá-lo como conectado.
mcpconnect-how-claude-desktop = Mescle isto no arquivo de configuração abaixo, ou deixe que Adicionar ao Claude Desktop faça isso, depois feche e reabra o Claude Desktop.
mcpconnect-how-cursor = Mescle isto no arquivo MCP global do Cursor (Settings › MCP › Add new global MCP server o abre).
mcpconnect-how-vscode = Salve isto como .vscode/mcp.json no seu projeto, ou execute MCP: Open User Configuration e mescle lá. O Copilot Chat lista as ferramentas no modo Agent.
mcpconnect-how-other = Qualquer cliente MCP que inicie um servidor stdio: forneça a ele este comando e estes argumentos.
# Add to Claude Desktop errors
mcpconnect-invalid-json = não é um JSON válido ({ $error }), então foi mantido como está
mcpconnect-not-object = não contém um objeto JSON, então foi mantido como está
mcpconnect-servers-not-object = o mcpServers dele não é um objeto, então foi mantido como está
mcpconnect-folder-missing = { $folder } não existe. Instale o Claude Desktop e abra-o uma vez, ou copie o trecho manualmente.
mcpconnect-read-failed = não foi possível ler { $path }: { $error }
mcpconnect-unchanged = { $path } não foi alterado: { $why }
mcpconnect-backup-failed = não foi possível fazer backup de { $path }: { $error }
mcpconnect-write-failed = não foi possível gravar { $path }: { $error }
# Test connection errors
mcpconnect-start-failed = não foi possível iniciar { $path }: { $error }
mcpconnect-no-pipes = os pipes da ponte não foram abertos
mcpconnect-stopped-reading = a ponte parou de ler: { $error }
mcpconnect-timeout = a ponte não respondeu em 20 segundos
mcpconnect-exited = a ponte foi encerrada antes de responder
mcpconnect-unknown-error = erro desconhecido
mcpconnect-error-answer = a ponte respondeu com um erro: { $error }
mcpconnect-wrong-answer = algo diferente da ponte do RbxNative respondeu
