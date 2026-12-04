# Data stores › diálogo de confirmación: frases compartidas
datastores3-in-store = { $store } (ámbito { $scope })
datastores3-universe-unnamed = Universo { $id }
datastores3-of-named = { $name } (universo { $id })
datastores3-of-unnamed = universo { $id }
# Etiquetas de las filas de detalle
datastores3-label-experience = Experiencia
datastores3-label-scope = Ámbito
datastores3-label-key = Clave
datastores3-label-store = Data store
datastores3-label-ordered-store = Data store ordenado
datastores3-label-map = Mapa ordenado
datastores3-label-queue = Cola
datastores3-label-value = Valor
datastores3-label-expires = Expira después de
# Valores de las filas de detalle
datastores3-entry-value = { $size }, { $users }, { $attributes }
datastores3-user-ids-one = { $n } UserId
datastores3-user-ids-other = { $n } UserIds
datastores3-user-ids-many = { $n } de UserIds
datastores3-attributes-one = { $n } atributo
datastores3-attributes-other = { $n } atributos
datastores3-attributes-many = { $n } de atributos
datastores3-version-from = Versión de { $when }
datastores3-seconds-short = { $seconds } s
datastores3-add-value = { $size }, prioridad { $priority }, expira después de { $seconds } s
datastores3-read-value-one = { $n } elemento, oculto durante { $seconds } s
datastores3-read-value-other = { $n } elementos, ocultos durante { $seconds } s
datastores3-read-value-many = { $n } de elementos, ocultos durante { $seconds } s
# Botones
datastores3-create = Crear
datastores3-save = Guardar
datastores3-delete = Eliminar
datastores3-increment = Incrementar
datastores3-rollback = Revertir
datastores3-add = Agregar
datastores3-read = Leer
datastores3-discard = Descartar
# Títulos
datastores3-create-title = ¿Crear “{ $key }”?
datastores3-save-title = ¿Guardar “{ $key }”?
datastores3-delete-title = ¿Eliminar “{ $key }”?
datastores3-increment-title = ¿Incrementar “{ $key }” en { $amount }?
datastores3-rollback-title = ¿Revertir “{ $key }”?
datastores3-add-title = ¿Agregar un elemento a “{ $queue }”?
datastores3-read-title-one = ¿Leer { $n } elemento de “{ $queue }”?
datastores3-read-title-other = ¿Leer { $n } elementos de “{ $queue }”?
datastores3-read-title-many = ¿Leer { $n } de elementos de “{ $queue }”?
datastores3-discard-title-one = ¿Descartar { $n } elemento de la cola?
datastores3-discard-title-other = ¿Descartar { $n } elementos de la cola?
datastores3-discard-title-many = ¿Descartar { $n } de elementos de la cola?
# Textos
datastores3-create-entry-body = Agrega “{ $key }” a { $store } de { $of }.
datastores3-save-entry-body = Sobrescribe “{ $key }” en { $store } de { $of }.
datastores3-delete-entry-body = Quita “{ $key }” de { $store } de { $of }. Roblox conserva sus versiones durante 30 días.
datastores3-increment-body = Suma { $amount } a “{ $key }” en { $store } de { $of }.
datastores3-rollback-body = En { $store } de { $of }. Su valor, UserIds y atributos de { $when } se escriben como una nueva versión; no se pierde nada.
datastores3-save-ordered-body = Establece “{ $key }” en { $value } en { $store } de { $of }.
datastores3-delete-ordered-body = Quita “{ $key }” de { $store } de { $of }.
datastores3-save-map-body = Escribe “{ $key }” en el mapa ordenado “{ $map }” de { $of }.
datastores3-delete-map-body = Quita “{ $key }” del mapa ordenado “{ $map }” de { $of }.
datastores3-add-body = Agrega un elemento al final de la cola “{ $queue }” de { $of }.
datastores3-read-body = Al leer, los elementos se ocultan a los servidores del juego durante { $seconds } segundos en { $of }. Si no los descartas, vuelven cuando termine ese tiempo.
datastores3-discard-body = Elimina permanentemente de la cola “{ $queue }” de { $of } los elementos que acabas de leer.
