# Janela
settingswindow-title = Configurações
settingswindow-search-placeholder = Buscar
settingswindow-layout-name-placeholder = Dê um nome ao layout

# Sobre
settingswindow-about-dev-build = v{ $version } (versão de desenvolvimento)
settingswindow-about-version = Versão
settingswindow-about-releases = Lançamentos
settingswindow-about-source = Código-fonte
settingswindow-about-repository = Repositório
settingswindow-about-source-describe = Código aberto sob a licença MIT, em github.com/chteau/rbx-native.
settingswindow-about-licences = Textos das licenças
settingswindow-about-licences-describe = O CREDITS.md e a pasta licenses acompanham o programa, com o THIRD-PARTY-LICENSES.html para os crates Rust incluídos.
settingswindow-about-open-page = Abrir página

# Assistentes de IA
settingswindow-ai-server = Servidor
settingswindow-ai-connect = Conectar um cliente
settingswindow-ai-capabilities = O que ele faz
settingswindow-ai-status-running = ATIVO
settingswindow-ai-listening = Escutando em 127.0.0.1:{ $port } para a ponte stdio · studio { $studio }
settingswindow-ai-status-failed = FALHOU
settingswindow-ai-failed-describe = Não foi possível iniciar; a Saída explica o motivo.
settingswindow-ai-status-off = DESLIGADO
settingswindow-ai-off-describe = Ligue para permitir que um cliente de IA leia e edite o lugar aberto.
settingswindow-ai-mcp-server = Servidor MCP
settingswindow-ai-clients-server-off = Nenhum enquanto o servidor estiver desligado.
settingswindow-ai-clients-none-yet = Nenhum ainda. Um cliente se conecta na primeira chamada de ferramenta.
settingswindow-ai-clients-none-last = Nenhum conectado · última chamada { $ago }
settingswindow-ai-attached-last-one = { $n } conectado · última chamada { $ago }
settingswindow-ai-attached-last-other = { $n } conectados · última chamada { $ago }
settingswindow-ai-attached-last-many = { $n } de conectados · última chamada { $ago }
settingswindow-ai-attached-one = { $n } conectado
settingswindow-ai-attached-other = { $n } conectados
settingswindow-ai-attached-many = { $n } de conectados
settingswindow-ai-testing = Testando…
settingswindow-ai-test = Testar conexão
settingswindow-ai-clients = Clientes
settingswindow-ai-copied = Copiado
settingswindow-ai-copy = Copiar
settingswindow-ai-client = Cliente
settingswindow-ai-config-file = Arquivo de config.
settingswindow-ai-add-desktop = Adicionar ao Claude Desktop
settingswindow-ai-age-seconds = há { $n } s
settingswindow-ai-age-minutes = há { $n } min
settingswindow-ai-age-hours = há { $n } h

# Teste de conexão
settingswindow-ai-probe-error = A ponte não funcionou: { $error }.
settingswindow-ai-editors-one = { $n } editor
settingswindow-ai-editors-other = { $n } editores
settingswindow-ai-editors-many = { $n } de editores
settingswindow-ai-probe-ok-one = A ponte respondeu com { $n } ferramenta e alcançou { $editors }, incluindo este. Um cliente configurado como abaixo vai funcionar.
settingswindow-ai-probe-ok-other = A ponte respondeu com { $n } ferramentas e alcançou { $editors }, incluindo este. Um cliente configurado como abaixo vai funcionar.
settingswindow-ai-probe-ok-many = A ponte respondeu com { $n } de ferramentas e alcançou { $editors }, incluindo este. Um cliente configurado como abaixo vai funcionar.
settingswindow-ai-probe-missed-one = A ponte respondeu com { $n } ferramenta, mas não alcançou este editor ({ $editors } no total). O servidor MCP está ativo aqui?
settingswindow-ai-probe-missed-other = A ponte respondeu com { $n } ferramentas, mas não alcançou este editor ({ $editors } no total). O servidor MCP está ativo aqui?
settingswindow-ai-probe-missed-many = A ponte respondeu com { $n } de ferramentas, mas não alcançou este editor ({ $editors } no total). O servidor MCP está ativo aqui?

# Instalação no Claude Desktop
settingswindow-ai-kept-one = Seu outro servidor foi mantido.
settingswindow-ai-kept-other = Seus outros { $n } servidores foram mantidos.
settingswindow-ai-kept-many = Seus outros { $n } de servidores foram mantidos.
settingswindow-ai-backup = O arquivo antigo foi salvo como { $file }.
settingswindow-ai-reload = Feche e reabra o Claude Desktop para carregar.
settingswindow-ai-unchanged = { $name } já está configurado lá; nada mudou.
settingswindow-ai-added = { $name } adicionado.
settingswindow-ai-updated = { $name } atualizado (executava { $command }).
settingswindow-ai-something-else = outra coisa

# Grupos de ferramentas
settingswindow-ai-group-explore = Explorar o lugar
settingswindow-ai-group-explore-describe = Buscar na árvore, inspecionar as propriedades de qualquer instância, distinguir os editores abertos. Conferir a UI no celular, tablet, computador e TV.
settingswindow-ai-group-scripts = Ler e editar scripts
settingswindow-ai-group-scripts-describe = Ler, buscar e usar grep em todos os scripts. Cada edição é um passo próprio de desfazer.
settingswindow-ai-group-luau = Executar Luau
settingswindow-ai-group-luau-describe = Executar código no lugar editado, ou no cliente ou servidor de um teste.
settingswindow-ai-group-playtest = Teste de jogo
settingswindow-ai-group-playtest-describe = Iniciar e parar o Jogar, ler a Saída, capturar a viewport, andar com o personagem, digitar e clicar.
settingswindow-ai-group-assets = Ativos
settingswindow-ai-group-assets-describe = Buscar na Creator Store, inserir modelos, importar arquivos de modelo e kits CC0 gratuitos, enviar e armazenar imagens, enviar sons. Inserir um rig como NPC.
settingswindow-ai-group-docs = Docs e guias do Roblox
settingswindow-ai-group-docs-describe = Ler páginas do creator-docs e guias sobre scripts, construção de mundos, estilo de UI, monetização, desempenho e mais.
settingswindow-ai-group-snapshots = Capturas
settingswindow-ai-group-snapshots-describe = Salvar o lugar ou um Local Run em andamento, testar algo e voltar a ele.
settingswindow-ai-group-helpers = Agentes auxiliares e salvamento
settingswindow-ai-group-helpers-describe = Passar uma tarefa a um auxiliar no modelo do seu próprio cliente (se ele suportar sampling) e salvar o lugar.
settingswindow-ai-group-generation = Geração por IA do Studio
settingswindow-ai-group-generation-describe = Listadas para que prompts escritos para o Studio continuem funcionando. O Roblox não tem API pública para elas, então cada uma explica por que não roda aqui.
settingswindow-ai-tools-one = { $n } ferramenta
settingswindow-ai-tools-other = { $n } ferramentas
settingswindow-ai-tools-many = { $n } de ferramentas

