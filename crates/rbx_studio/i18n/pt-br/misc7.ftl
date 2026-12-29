# Sandbox do Jogar
misc7-sandbox-setting = Configurações › Account › Play
misc7-sandbox-origin = O Jogar publica cópias de teste na sua experiência sandbox (lugar { $place }): { $url }. Você pode mudar isso em { $setting }.
misc7-sandbox-list-failed = Não foi possível verificar se já existe uma sandbox ({ $err }). Em vez disso, cole o link de um lugar em { $setting }.
misc7-sandbox-no-sign-in = Criar a sandbox exige o seu login do Roblox. Entre em Configurações › Account ou cole o link de um lugar em { $setting }.
misc7-sandbox-sign-in-expired = Seu login do Roblox expirou: entre novamente em Configurações › Account.
misc7-sandbox-refused = O Roblox se recusou a criar a sandbox ({ $err }). Em vez disso, cole o link de um lugar em { $setting }.
misc7-sandbox-name-refused = O Roblox criou a experiência { $id }, mas recusou o nome dela ({ $err }). Renomeie-a para “{ $name }” em Configurações do jogo.
misc7-sandbox-not-private = A experiência sandbox { $id } não é privada. Defina-a como privada em Configurações do jogo.

# Dock de pré-publicação
misc7-prepublish-rule-broken-asset = IDs de conteúdo que não são referências `rbxassetid://`, que o Roblox diz não existirem ou recusa, e IDs vazios de que um MeshPart, FileMesh, Animation, Sound ou Decal precisa.
misc7-prepublish-rule-not-checked = IDs sobre os quais não foi possível consultar o serviço de ativos (offline). Solicitações somente de leitura, uma vez por ID em cada sessão.
misc7-prepublish-rule-local = Arquivos guardados ao lado do lugar, da pasta Só local do Gerenciador de Ativos. O Roblox não os tem, então eles não carregam lá até você enviá-los.
misc7-prepublish-rule-deprecated = `wait`, `spawn`, `delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace` e métodos que o API dump marca como Deprecated.
misc7-prepublish-rule-unanchored = Partes não ancoradas no Workspace sem solda ou restrição ligada a uma parte ancorada, fora de personagens e ferramentas, contadas por modelo.
misc7-prepublish-rule-pcall = Chamadas de DataStore e MemoryStore fora de `pcall`, `xpcall` ou uma Promise.
misc7-prepublish-rule-geometry = MeshParts acima do limite de { $mesh } triângulos do Roblox (erro), uniões acima de { $union } triângulos.
misc7-prepublish-rule-budget = Mais de { $parts } partes ou { $instances } instâncias no lugar.
misc7-prepublish-rule-streaming = Com StreamingEnabled, código do cliente que acessa uma parte com `.` em vez de `WaitForChild`.
misc7-prepublish-rule-audit = Tudo o que a Auditoria de segurança encontra também é listado, com suas próprias regras.
misc7-prepublish-options = Opções do dock de pré-publicação
misc7-prepublish-checking = Verificando…
misc7-prepublish-ask = Perguntar antes de publicar
misc7-prepublish-hide-rules = Ocultar regras
misc7-prepublish-rules = Regras
misc7-prepublish-check-now = Verificar agora
misc7-prepublish-errors-one = { $n } erro
misc7-prepublish-errors-other = { $n } erros
misc7-prepublish-errors-many = { $n } de erros
misc7-prepublish-warnings-one = { $n } aviso
misc7-prepublish-warnings-other = { $n } avisos
misc7-prepublish-warnings-many = { $n } de avisos
misc7-prepublish-infos-one = { $n } informação
misc7-prepublish-infos-other = { $n } informações
misc7-prepublish-infos-many = { $n } de informações
misc7-prepublish-clean = Nenhum problema encontrado
misc7-prepublish-security-audit = Auditoria de segurança

# Copiar / Colar propriedades
misc7-clipboard-copy = Copiar propriedades
misc7-clipboard-paste = Colar propriedades
misc7-clipboard-copied-one = { $n } propriedade copiada de { $class } "{ $name }"
misc7-clipboard-copied-other = { $n } propriedades copiadas de { $class } "{ $name }"
misc7-clipboard-copied-many = { $n } de propriedades copiadas de { $class } "{ $name }"
misc7-clipboard-nothing = Nenhuma das propriedades copiadas de { $class } se aplica aqui, ou elas já coincidem
misc7-clipboard-pasted = Colado: { $properties } em { $instances }
misc7-clipboard-properties-one = { $n } propriedade
misc7-clipboard-properties-other = { $n } propriedades
misc7-clipboard-properties-many = { $n } de propriedades
misc7-clipboard-instances-one = { $n } instância
misc7-clipboard-instances-other = { $n } instâncias
misc7-clipboard-instances-many = { $n } de instâncias

# Linhas de Propriedades
misc7-property-pick-object = Escolha um objeto no Explorer
misc7-ref-clear-none = Limpar (nenhum)
misc7-ref-clear-nil = Limpar (nil)
misc7-ref-selecting = Selecionando…
misc7-ref-select-class = Selecionar { $class }…

# Modo de consulta e arrasto no Explorer
misc7-query-selected = Selecionado: { $matches }
misc7-query-mode = Modo de consulta
misc7-query-select = Selecionar
misc7-query-search = Buscar
misc7-query-matches-one = { $n } resultado
misc7-query-matches-other = { $n } resultados
misc7-query-matches-many = { $n } de resultados
misc7-drag-instances-one = { $n } instância
misc7-drag-instances-other = { $n } instâncias
misc7-drag-instances-many = { $n } de instâncias

# Gráfico de requires
misc7-require-title = Gráfico de requires
misc7-require-graphing = Gerando…
misc7-require-summary = { $scripts } · { $requires } · { $cycles } · { $unknown }
misc7-require-scripts-one = { $n } script
misc7-require-scripts-other = { $n } scripts
misc7-require-scripts-many = { $n } de scripts
misc7-require-requires-one = { $n } require
misc7-require-requires-other = { $n } requires
misc7-require-requires-many = { $n } de requires
misc7-require-cycles-one = { $n } ciclo
misc7-require-cycles-other = { $n } ciclos
misc7-require-cycles-many = { $n } de ciclos
misc7-require-unknowns-one = { $n } desconhecido
misc7-require-unknowns-other = { $n } desconhecidos
misc7-require-unknowns-many = { $n } de desconhecidos
misc7-require-rerun = Reexecutar
misc7-require-modules-one = { $n } módulo
misc7-require-modules-other = { $n } módulos
misc7-require-modules-many = { $n } de módulos
misc7-require-never-received = Ln { $line }, o cliente nunca recebe { $name }
misc7-require-name-line = { $name } · Ln { $line }
misc7-require-line = Ln { $line }
misc7-require-section-cycles = CICLOS
misc7-require-section-crossing = CLIENTE FAZ REQUIRE DO SERVIDOR
misc7-require-section-unknown = REQUIRES DESCONHECIDOS
misc7-require-section-unused = MÓDULOS SEM USO
misc7-require-no-issues = Nenhum ciclo, cruzamento, require desconhecido ou módulo sem uso.
misc7-require-legend-unknown = desconhecido
misc7-require-legend-crossing = cliente → servidor
misc7-require-legend-cycle = ciclo
misc7-require-empty = Não há ModuleScripts, e nenhum script faz require de nada.
misc7-require-tag-unused = sem uso
misc7-require-tag-client = cliente
