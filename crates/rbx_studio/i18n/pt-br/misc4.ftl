# Script templates › names and files
misc4-name-empty = Nomes não podem ficar vazios.
misc4-name-forbidden = Nomes não podem conter / \ : * ? " < > |
misc4-name-dot = Nomes não podem começar nem terminar com ponto.
misc4-name-too-long = Nomes não podem ter mais de { $max } caracteres.
misc4-name-reserved = “Default” é reservado para o modelo inicial.
misc4-name-taken = Já existe um modelo de { $class } chamado { $name }. Nomes não podem se repetir dentro de uma classe.
misc4-template-too-large = Modelos não podem ter mais de 256 KiB.
misc4-template-no-folder = Não há pasta de configuração para guardar modelos.

# Sequence graph window
misc4-sequence-time = Tempo
misc4-sequence-value = Valor
misc4-sequence-envelope = Envelope
misc4-sequence-color = Cor
misc4-sequence-delete-stop = Excluir ponto
misc4-reset = Redefinir

# Editor window
misc4-assets-offline = { $count } ativo(s) não estão em cache e não podem ser baixados offline. { $reason }.
misc4-search = Pesquisar
misc4-search-wally = Pesquisar no Wally
misc4-layout-name-placeholder = Nome do novo layout
misc4-rig-user-placeholder = UserId, ex.: 156
misc4-icon-pack-load-failed = não foi possível carregar o pacote de ícones { $name }
misc4-icon-pack-save-failed = não foi possível lembrar o pacote de ícones: { $error }
misc4-settings-save-failed = não foi possível salvar as configurações: { $error }

# Properties › Attributes and Tags
misc4-attributes = Atributos
misc4-attribute-rename = Renomear atributo
misc4-attribute-remove = Remover atributo
misc4-attribute-new = Novo atributo
misc4-attribute-add = Adicionar atributo
misc4-tags = Tags
misc4-tag-remove = Remover tag
misc4-tag-new = Nova tag
misc4-tag-add = Adicionar tag

# Bytecode dock
misc4-bytecode-options = Opções do painel Bytecode
misc4-bytecode-lines-one = { $n } linha
misc4-bytecode-lines-other = { $n } linhas
misc4-bytecode-lines-many = { $n } de linhas
misc4-bytecode-error = Erro
misc4-bytecode-compiling = Compilando…
misc4-bytecode-view-remarks = Observações
misc4-bytecode-view-assembly = Assembly
misc4-bytecode-view-ir-assembly = IR + Assembly
misc4-bytecode-copy-hint = Copiar a listagem inteira
misc4-copy = Copiar
misc4-bytecode-optimize = Otimizar
misc4-bytecode-optimize-none = Sem otimização
misc4-bytecode-optimize-default = O padrão: dobra de constantes e chamadas rápidas, ainda fácil de depurar
misc4-bytecode-optimize-full = Além disso, inlining e desenrolamento de loops, o que os jogos no ar executam
misc4-bytecode-debug = Depuração
misc4-bytecode-debug-none = Sem informações de depuração
misc4-bytecode-debug-lines = Informações de linha e nomes de funções, o suficiente para um traceback
misc4-bytecode-debug-full = Também nomes de locais e upvalues, o que um depurador precisa
misc4-bytecode-roblox-hint = Compilar como o Roblox: Vector3.new vira uma constante e os tipos de dados do Roblox são conhecidos pelo gerador de código nativo
misc4-bytecode-cold = Todas as funções
misc4-bytecode-cold-hint = Código nativo para todas as funções, mesmo as que o gerador pularia por não compensar
misc4-bytecode-target = Alvo
misc4-bytecode-target-host = Esta máquina
misc4-bytecode-target-a64-plain = ARM64 (sem extensões)
misc4-bytecode-empty = Abra um script para ver para o que o Luau o compila

# Title bar and document tabs
misc4-document-viewport = Vista 3D
misc4-document-scripts = Editor de Scripts
misc4-document-ui-editor = Editor de UI
misc4-document-animation = Editor de Animação
misc4-window-minimize = Minimizar
misc4-window-maximize = Maximizar
misc4-close = Fechar
misc4-offline = Offline
misc4-documents = Documentos
misc4-document-add = Novo lugar, abrir um arquivo ou reabrir um editor
misc4-document-close = Fechar { $name }

# Close Place
misc4-new-failed = Novo: { $error }
misc4-open-failed = Abrir: { $error }
misc4-close-title-restart = Salvar as alterações em { $title } antes de reiniciar?
misc4-close-title-open = Salvar as alterações em { $title } antes de abrir outro lugar?
misc4-close-title = Salvar as alterações em { $title }?
misc4-close-body-restart = O RbxNative reinicia para aplicar os recursos beta. Alterações não salvas serão perdidas.
misc4-close-body-open = Suas alterações serão perdidas se você abrir outro lugar sem salvá-las.
misc4-close-body = Suas alterações serão perdidas se você fechar o lugar sem salvá-las.
misc4-close-discard = Não salvar
misc4-cancel = Cancelar
misc4-save = Salvar

# Live co-editing
misc4-coedit-needs-relay = A coedição ao vivo precisa do relay hospedado (o padrão) ou de um Worker; este lugar indica um servidor ntfy, então as edições não são compartilhadas.
misc4-coedit-gap = Coedição: o relay não guarda mais algumas edições feitas antes de você entrar. Reabra o lugar a partir do último salvamento para garantir que você as tenha.
misc4-coedit-note = Coedição: { $note }
