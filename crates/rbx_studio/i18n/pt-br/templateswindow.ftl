# Script Templates window
templateswindow-title = Modelos de Script
templateswindow-filter = Filtrar
templateswindow-output-error = Modelos de Script: { $error }

# List
templateswindow-default-starter = Inicial padrão
templateswindow-skipped = Ignorados
templateswindow-new = Novo
templateswindow-open-folder = Abrir pasta de modelos
templateswindow-import-files = Importar arquivos .luau
templateswindow-import-files-dialog = Importar arquivos .luau…
templateswindow-tag-yours = Seu
templateswindow-tag-built-in = Nativo

# Actions and notices
templateswindow-delete-failed = Não foi possível excluir: { $error }
templateswindow-copy-suffix = cópia
templateswindow-duplicate-failed = Não foi possível duplicar: { $error }
templateswindow-name-taken = Já existe um modelo de { $class } chamado { $name }.
templateswindow-import-prompt = Importar
templateswindow-no-file-picker = Não foi possível abrir um seletor de arquivos neste sistema.
templateswindow-import-stopped = Importação interrompida: { $error }
templateswindow-import-added-one = { $n } modelo importado
templateswindow-import-added-other = { $n } modelos importados
templateswindow-import-added-many = { $n } de modelos importados
templateswindow-import-ignored-one = { $n } arquivo que não é .luau ignorado
templateswindow-import-ignored-other = { $n } arquivos que não são .luau ignorados
templateswindow-import-ignored-many = { $n } de arquivos que não são .luau ignorados
templateswindow-import-refused = { $file } ignorado ({ $why })
templateswindow-refused-not-utf8 = não é texto UTF-8
templateswindow-refused-too-large = acima de 256 KiB
templateswindow-refused-unreadable = não pôde ser lido

# Dialogs
templateswindow-no-templates = Nenhum modelo ainda
templateswindow-delete-heading = Excluir “{ $name }”?
templateswindow-delete-template-body = Ele sai na hora do menu Editar e do menu Script da faixa de opções. Os scripts que você já criou a partir dele, em qualquer lugar, não mudam.
templateswindow-delete-skipped-body = O RbxNative não usa este arquivo como modelo, então nenhum menu muda.
templateswindow-delete-permanent = Isso não pode ser desfeito.
templateswindow-cancel = Cancelar
templateswindow-delete = Excluir
templateswindow-new-template = Novo modelo
templateswindow-name = Nome
templateswindow-class = Classe
templateswindow-start-from = Começar de
templateswindow-start-empty = Vazio
templateswindow-start-empty-sub = Um arquivo em branco
templateswindow-start-starter = O inicial nativo de { $class }
templateswindow-start-copy = Uma cópia de outro modelo
templateswindow-start-copy-sub = Escolha um da lista
templateswindow-new-hint = Abre no editor, pronto para digitar.
templateswindow-create = Criar

# Empty state
templateswindow-empty-title = Você ainda não tem modelos próprios
templateswindow-empty-body = Todo script novo começa de um inicial nativo. Adicione os seus para ter um módulo de IA de inimigo, uma porta com tween ou um tremor de câmera em um clique, pelo menu Editar e pelo bloco Script da faixa de opções.

# Editor pane
templateswindow-rename = Renomear
templateswindow-duplicate-as-new = Duplicar como novo
templateswindow-reset = Restaurar o nativo
templateswindow-duplicate = Duplicar
templateswindow-built-in-path = Nativo · salva como { $class }/Default.luau
templateswindow-move-failed = Não é possível mover para { $class }.
templateswindow-too-large-lead = Acima do limite de 256 KiB.
templateswindow-too-large-body = Sua última versão salva continua em uso. Reduza esta para salvá-la ou guarde os dados em um ModuleScript.
templateswindow-yours-lead = Sua versão do inicial.
templateswindow-yours-body = Todo novo { $class } começa assim. “Restaurar o nativo” exclui { $file } e traz o nativo de volta.
templateswindow-starter-lead = Inicial nativo.
templateswindow-starter-body = Todo novo { $class } começa assim. Edite-o e o RbxNative salva sua versão como { $file }, que substitui a nativa.

# Skipped file pane
templateswindow-not-used = Não usado como modelo.
templateswindow-reason-too-large = Ele tem { $size }; um modelo pode ter no máximo 256 KiB, para que um arquivo gerado por engano nunca vá parar no Source de um script.
templateswindow-reason-not-utf8 = Não é texto UTF-8, então não pode ser lido como código Luau. Salve-o novamente como UTF-8 para usá-lo.
templateswindow-reason-unreadable = O RbxNative não conseguiu lê-lo. Verifique se o arquivo é seu e se pode ser lido.
templateswindow-where = Onde
templateswindow-show-in-folder = Mostrar na pasta
templateswindow-open-elsewhere = Abrir em outro editor
templateswindow-delete-file = Excluir arquivo

# Status line and menu preview
templateswindow-size-bytes = { $n } B
templateswindow-size-kib = { $n } KiB
templateswindow-size-of-limit = { $size } de { $max } KiB
templateswindow-status-built-in = Nativo, nada no disco ainda
templateswindow-status-saved = Salvo
templateswindow-status-saving = Salvando…
templateswindow-status-not-saved = Não salvo
templateswindow-status-failed = Não salvo: { $error }
templateswindow-shows-up-as = APARECE COMO
templateswindow-menu-model = Modelo › Inserir { $name } ({ $class })
templateswindow-menu-script = Script ▾ › { $name } ({ $class })
