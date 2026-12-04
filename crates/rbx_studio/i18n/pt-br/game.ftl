# Places bar
game-bar-places = LUGARES
game-find = Buscar no jogo
game-sync = Sincronizar
game-save-all = Salvar tudo
game-publish-all = Publicar tudo
game-bar-switch-tooltip = Mudar para este lugar
game-bar-unopened-tooltip = Ainda não aberto: ao mudar, o arquivo do lugar é lido

# Counted nouns
game-scripts-one = { $n } script
game-scripts-other = { $n } scripts
game-scripts-many = { $n } de scripts
game-places-one = { $n } lugar
game-places-other = { $n } lugares
game-places-many = { $n } de lugares
game-lines-one = { $n } linha
game-lines-other = { $n } linhas
game-lines-many = { $n } de linhas
game-instances-one = { $n } instância
game-instances-other = { $n } instâncias
game-instances-many = { $n } de instâncias

# Find in Game
game-find-window-title = Buscar no jogo — { $name }
game-find-placeholder = Buscar em todos os scripts
game-replace-placeholder = Substituir por
game-find-search-failed = Não foi possível buscar em { $failures }
game-find-replaced = Substituído em { $scripts } em { $places }. Ctrl+Z em um lugar desfaz a parte dele.
game-find-replaced-failed = { $done } Não foi possível abrir { $failures }
game-window-gone = A janela do jogo não existe mais.
game-find-hint = Busca no Source de todos os scripts em todos os lugares do jogo. Não diferencia maiúsculas de minúsculas.
game-find-no-matches = Nenhum resultado.
game-find-matching-lines-one = { $n } linha encontrada
game-find-matching-lines-other = { $n } linhas encontradas
game-find-matching-lines-many = { $n } de linhas encontradas
game-find-summary = { $lines } em { $scripts } em { $places }
game-find-summary-cut = { $lines } em { $scripts } em { $places } (lista abreviada)
game-replace-all = Substituir tudo
game-read-from-file = · não aberto, lido do arquivo

# Game files
game-manifest-read-failed = Não foi possível ler { $path }: { $err }
game-manifest-invalid = { $path } não é um arquivo de jogo válido: { $err }
game-manifest-no-places = { $path } não lista nenhum lugar
game-manifest-encode-failed = Não foi possível codificar { $path }: { $err }

# Open Game
game-open-prompt = Abrir jogo
game-open-no-dialog = Abrir jogo: nenhuma caixa de diálogo de arquivo: { $err }
game-open-error = Abrir jogo: { $err }
game-open-not-place = { $path } não é um arquivo de lugar nem um manifesto .{ $extension }
game-open-pick-more = escolha um manifesto .rbxgame ou dois ou mais arquivos de lugar

# Save All / Publish All
game-save-not-opened = Não aberto, nada a salvar
game-save-no-changes = Sem alterações não salvas
game-save-failed = Não salvo; o motivo está na Saída deste lugar
game-save-done = Salvo em { $file }
game-publish-to-place = Publicar no lugar { $id }
game-publish-not-linked = Não vinculado a um lugar do Roblox
game-publish-read-failed = Não foi possível ler { $path }: { $err }
game-cancel = Cancelar
game-publish = Publicar
game-publish-places-one = Publicar { $n } lugar
game-publish-places-other = Publicar { $n } lugares
game-publish-places-many = Publicar { $n } de lugares
game-close = Fechar
game-publish-confirm = Cada lugar de { $name } vinculado ao Roblox é enviado como sua nova versão publicada, como Publicar no Roblox faz com um lugar.
game-uploading = Enviando…

# Sync Shared
game-shared-instance-gone = a instância não existe mais
game-sync-window-title = Sincronizar compartilhados — { $name }
game-sync-read-failed = Não foi possível ler { $failures }
game-sync-updated-one = { $label }: { $n } atualizado
game-sync-updated-other = { $label }: { $n } atualizados
game-sync-updated-many = { $label }: { $n } de atualizados
game-sync-open-failed = { $label }: não foi possível abrir ({ $err })
game-sync-nothing = Nada a aplicar.
game-sync-applied = Aplicado. { $report }. Ctrl+Z em um lugar desfaz a parte dele.
game-mark-nothing = Marcar como compartilhado: selecione um Model, Folder ou ModuleScript que ainda não seja compartilhado.
game-mark-done = { $instances } marcadas como compartilhadas (atributo { $attribute }). Sincronizar copia para todos os lugares que têm o mesmo id.
game-sync-no-assets = { $place } não tem ativos compartilhados. Selecione um Model, Folder ou ModuleScript e use Modelo › Marcar como compartilhado; copie-o para os outros lugares, e Sincronizar mantém todas as cópias iguais a esta.
game-sync-from = De { $place }: { $assets }. Cada lugar abaixo que tem o mesmo ativo recebe esta versão.
game-refresh = Atualizar
game-apply = Aplicar
game-apply-places-one = Aplicar a { $n } lugar
game-apply-places-other = Aplicar a { $n } lugares
game-apply-places-many = Aplicar a { $n } de lugares
game-sync-holds-none = Não tem nenhum destes ativos
game-sync-differ-one = { $changed } de { $n } ativo difere
game-sync-differ-other = { $changed } de { $n } ativos diferem
game-sync-differ-many = { $changed } de { $n } de ativos diferem
game-sync-up-to-date = Atualizado
game-sync-identical = idêntico
game-sync-view-diff = Ver diferenças

# Game window
game-no-such-place = esse lugar não existe
game-activate-failed = Não foi possível abrir { $err }
game-leave-open-failed = Abrir: { $err }
game-leave-new-failed = Novo: { $err }
game-single-place = Este é um lugar único. Buscar no jogo, Sincronizar compartilhados, Salvar tudo e Publicar tudo funcionam em uma janela de jogo: Arquivo › Abrir jogo…
