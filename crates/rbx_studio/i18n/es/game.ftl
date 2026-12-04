# Places bar
game-bar-places = LUGARES
game-find = Buscar en el juego
game-sync = Sincronizar
game-save-all = Guardar todo
game-publish-all = Publicar todo
game-bar-switch-tooltip = Cambiar a este lugar
game-bar-unopened-tooltip = Aún sin abrir: al cambiar se lee el archivo del lugar

# Counted nouns
game-scripts-one = { $n } script
game-scripts-other = { $n } scripts
game-scripts-many = { $n } de scripts
game-places-one = { $n } lugar
game-places-other = { $n } lugares
game-places-many = { $n } de lugares
game-lines-one = { $n } línea
game-lines-other = { $n } líneas
game-lines-many = { $n } de líneas
game-instances-one = { $n } instancia
game-instances-other = { $n } instancias
game-instances-many = { $n } de instancias

# Find in Game
game-find-window-title = Buscar en el juego — { $name }
game-find-placeholder = Buscar en todos los scripts
game-replace-placeholder = Reemplazar con
game-find-search-failed = No se pudo buscar en { $failures }
game-find-replaced = Reemplazado en { $scripts } en { $places }. Ctrl+Z en un lugar deshace su parte.
game-find-replaced-failed = { $done } No se pudo abrir { $failures }
game-window-gone = La ventana del juego ya no existe.
game-find-hint = Busca en el Source de cada script en todos los lugares del juego. No distingue mayúsculas.
game-find-no-matches = Sin coincidencias.
game-find-matching-lines-one = { $n } línea coincidente
game-find-matching-lines-other = { $n } líneas coincidentes
game-find-matching-lines-many = { $n } de líneas coincidentes
game-find-summary = { $lines } en { $scripts } en { $places }
game-find-summary-cut = { $lines } en { $scripts } en { $places } (lista recortada)
game-replace-all = Reemplazar todo
game-read-from-file = · sin abrir, leído del archivo

# Game files
game-manifest-read-failed = No se pudo leer { $path }: { $err }
game-manifest-invalid = { $path } no es un archivo de juego válido: { $err }
game-manifest-no-places = { $path } no incluye ningún lugar
game-manifest-encode-failed = No se pudo codificar { $path }: { $err }

# Open Game
game-open-prompt = Abrir juego
game-open-no-dialog = Abrir juego: no hay diálogo de archivos: { $err }
game-open-error = Abrir juego: { $err }
game-open-not-place = { $path } no es un archivo de lugar ni un manifiesto .{ $extension }
game-open-pick-more = elige un manifiesto .rbxgame o dos o más archivos de lugar

# Save All / Publish All
game-save-not-opened = Sin abrir, nada que guardar
game-save-no-changes = Sin cambios por guardar
game-save-failed = No se guardó; el motivo está en la Salida de este lugar
game-save-done = Guardado en { $file }
game-publish-to-place = Publicar en el lugar { $id }
game-publish-not-linked = Sin vínculo con un lugar de Roblox
game-publish-read-failed = No se pudo leer { $path }: { $err }
game-cancel = Cancelar
game-publish = Publicar
game-publish-places-one = Publicar { $n } lugar
game-publish-places-other = Publicar { $n } lugares
game-publish-places-many = Publicar { $n } de lugares
game-close = Cerrar
game-publish-confirm = Cada lugar de { $name } vinculado a Roblox se sube como su nueva versión publicada, como hace Publicar en Roblox con un lugar.
game-uploading = Subiendo…

# Sync Shared
game-shared-instance-gone = la instancia ya no existe
game-sync-window-title = Sincronizar compartidos — { $name }
game-sync-read-failed = No se pudo leer { $failures }
game-sync-updated-one = { $label }: { $n } actualizado
game-sync-updated-other = { $label }: { $n } actualizados
game-sync-updated-many = { $label }: { $n } de actualizados
game-sync-open-failed = { $label }: no se pudo abrir ({ $err })
game-sync-nothing = Nada que aplicar.
game-sync-applied = Aplicado. { $report }. Ctrl+Z en un lugar deshace su parte.
game-mark-nothing = Marcar como compartido: selecciona un Model, Folder o ModuleScript que aún no esté compartido.
game-mark-done = Se marcaron { $instances } como compartidos (atributo { $attribute }). Sincronizar compartidos lo copia a cada lugar que tenga el mismo id.
game-sync-no-assets = { $place } no tiene activos compartidos. Selecciona un Model, Folder o ModuleScript y usa Modelo › Marcar como compartido; cópialo en los otros lugares y Sincronizar compartidos mantendrá cada copia igual a esta.
game-sync-from = Desde { $place }: { $assets }. Cada lugar de abajo que tenga el mismo activo recibe esta versión.
game-refresh = Actualizar
game-apply = Aplicar
game-apply-places-one = Aplicar a { $n } lugar
game-apply-places-other = Aplicar a { $n } lugares
game-apply-places-many = Aplicar a { $n } de lugares
game-sync-holds-none = No tiene ninguno de estos activos
game-sync-differ-one = { $changed } de { $n } activo difiere
game-sync-differ-other = { $changed } de { $n } activos difieren
game-sync-differ-many = { $changed } de { $n } de activos difieren
game-sync-up-to-date = Al día
game-sync-identical = idéntico
game-sync-view-diff = Ver diferencias

# Game window
game-no-such-place = no existe ese lugar
game-activate-failed = No se pudo abrir { $err }
game-leave-open-failed = Abrir: { $err }
game-leave-new-failed = Nuevo: { $err }
game-single-place = Este es un solo lugar. Buscar en el juego, Sincronizar compartidos, Guardar todo y Publicar todo funcionan en una ventana de juego: Archivo › Abrir juego…
