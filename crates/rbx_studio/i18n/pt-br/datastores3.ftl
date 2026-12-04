# Data stores › confirm dialog: shared phrases
datastores3-in-store = { $store } (escopo { $scope })
datastores3-universe-unnamed = Universo { $id }
datastores3-of-named = { $name } (universo { $id })
datastores3-of-unnamed = universo { $id }
# Detail row labels
datastores3-label-experience = Experiência
datastores3-label-scope = Escopo
datastores3-label-key = Chave
datastores3-label-store = Data store
datastores3-label-ordered-store = Data store ordenado
datastores3-label-map = Mapa ordenado
datastores3-label-queue = Fila
datastores3-label-value = Valor
datastores3-label-expires = Expira após
# Detail row values
datastores3-entry-value = { $size }, { $users }, { $attributes }
datastores3-user-ids-one = { $n } UserId
datastores3-user-ids-other = { $n } UserIds
datastores3-user-ids-many = { $n } de UserIds
datastores3-attributes-one = { $n } atributo
datastores3-attributes-other = { $n } atributos
datastores3-attributes-many = { $n } de atributos
datastores3-version-from = Versão de { $when }
datastores3-seconds-short = { $seconds } s
datastores3-add-value = { $size }, prioridade { $priority }, expira após { $seconds } s
datastores3-read-value-one = { $n } item, oculto por { $seconds } s
datastores3-read-value-other = { $n } itens, ocultos por { $seconds } s
datastores3-read-value-many = { $n } de itens, ocultos por { $seconds } s
# Buttons
datastores3-create = Criar
datastores3-save = Salvar
datastores3-delete = Excluir
datastores3-increment = Incrementar
datastores3-rollback = Reverter
datastores3-add = Adicionar
datastores3-read = Ler
datastores3-discard = Descartar
# Titles
datastores3-create-title = Criar “{ $key }”?
datastores3-save-title = Salvar “{ $key }”?
datastores3-delete-title = Excluir “{ $key }”?
datastores3-increment-title = Incrementar “{ $key }” em { $amount }?
datastores3-rollback-title = Reverter “{ $key }”?
datastores3-add-title = Adicionar um item a “{ $queue }”?
datastores3-read-title-one = Ler { $n } item de “{ $queue }”?
datastores3-read-title-other = Ler { $n } itens de “{ $queue }”?
datastores3-read-title-many = Ler { $n } de itens de “{ $queue }”?
datastores3-discard-title-one = Descartar { $n } item da fila?
datastores3-discard-title-other = Descartar { $n } itens da fila?
datastores3-discard-title-many = Descartar { $n } de itens da fila?
# Bodies
datastores3-create-entry-body = Adiciona “{ $key }” a { $store } de { $of }.
datastores3-save-entry-body = Substitui “{ $key }” em { $store } de { $of }.
datastores3-delete-entry-body = Remove “{ $key }” de { $store } de { $of }. O Roblox mantém as versões por 30 dias.
datastores3-increment-body = Soma { $amount } a “{ $key }” em { $store } de { $of }.
datastores3-rollback-body = Em { $store } de { $of }. O valor, os UserIds e os atributos de { $when } são gravados como uma nova versão; nada se perde.
datastores3-save-ordered-body = Define “{ $key }” como { $value } em { $store } de { $of }.
datastores3-delete-ordered-body = Remove “{ $key }” de { $store } de { $of }.
datastores3-save-map-body = Grava “{ $key }” no mapa ordenado “{ $map }” de { $of }.
datastores3-delete-map-body = Remove “{ $key }” do mapa ordenado “{ $map }” de { $of }.
datastores3-add-body = Acrescenta um item à fila “{ $queue }” de { $of }.
datastores3-read-body = A leitura oculta os itens dos servidores do jogo por { $seconds } segundos em { $of }. A menos que você os descarte, eles voltam quando esse tempo acabar.
datastores3-discard-body = Remove permanentemente os itens que você acabou de ler da fila “{ $queue }” de { $of }.
