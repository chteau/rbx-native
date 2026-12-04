# Script Templates window
templateswindow-title = Plantillas de scripts
templateswindow-filter = Filtrar
templateswindow-output-error = Plantillas de scripts: { $error }

# List
templateswindow-default-starter = Base predeterminada
templateswindow-skipped = Omitidos
templateswindow-new = Nueva
templateswindow-open-folder = Abrir carpeta de plantillas
templateswindow-import-files = Importar archivos .luau
templateswindow-import-files-dialog = Importar archivos .luau…
templateswindow-tag-yours = Tuya
templateswindow-tag-built-in = Integrada

# Actions and notices
templateswindow-delete-failed = No se pudo eliminar: { $error }
templateswindow-copy-suffix = copia
templateswindow-duplicate-failed = No se pudo duplicar: { $error }
templateswindow-name-taken = Ya existe una plantilla de { $class } llamada { $name }.
templateswindow-import-prompt = Importar
templateswindow-no-file-picker = No se pudo abrir un selector de archivos en este sistema.
templateswindow-import-stopped = Importación detenida: { $error }
templateswindow-import-added-one = { $n } plantilla importada
templateswindow-import-added-other = { $n } plantillas importadas
templateswindow-import-added-many = { $n } de plantillas importadas
templateswindow-import-ignored-one = se ignoró { $n } archivo que no es .luau
templateswindow-import-ignored-other = se ignoraron { $n } archivos que no son .luau
templateswindow-import-ignored-many = se ignoraron { $n } de archivos que no son .luau
templateswindow-import-refused = se omitió { $file } ({ $why })
templateswindow-refused-not-utf8 = no es texto UTF-8
templateswindow-refused-too-large = supera 256 KiB
templateswindow-refused-unreadable = no se pudo leer

# Dialogs
templateswindow-no-templates = Aún no hay plantillas
templateswindow-delete-heading = ¿Eliminar “{ $name }”?
templateswindow-delete-template-body = Sale de inmediato del menú Editar y del menú Script de la cinta. Los scripts que ya creaste con ella, en cualquier lugar, no cambian.
templateswindow-delete-skipped-body = RbxNative no usa este archivo como plantilla, así que ningún menú cambia.
templateswindow-delete-permanent = Esto no se puede deshacer.
templateswindow-cancel = Cancelar
templateswindow-delete = Eliminar
templateswindow-new-template = Nueva plantilla
templateswindow-name = Nombre
templateswindow-class = Clase
templateswindow-start-from = Empezar desde
templateswindow-start-empty = Vacía
templateswindow-start-empty-sub = Un archivo en blanco
templateswindow-start-starter = La base integrada de { $class }
templateswindow-start-copy = Una copia de otra plantilla
templateswindow-start-copy-sub = Elige una de la lista
templateswindow-new-hint = Se abre en el editor, lista para escribir.
templateswindow-create = Crear

# Empty state
templateswindow-empty-title = Aún no tienes plantillas propias
templateswindow-empty-body = Cada script nuevo parte de una base integrada. Agrega las tuyas para obtener un módulo de IA enemiga, una puerta animada o una sacudida de cámara con un clic, desde el menú Editar y el botón Script de la cinta.

# Editor pane
templateswindow-rename = Renombrar
templateswindow-duplicate-as-new = Duplicar como nueva
templateswindow-reset = Restablecer original
templateswindow-duplicate = Duplicar
templateswindow-built-in-path = Integrada · se guarda como { $class }/Default.luau
templateswindow-move-failed = No se puede mover a { $class }.
templateswindow-too-large-lead = Supera el límite de 256 KiB.
templateswindow-too-large-body = Tu última versión guardada sigue en uso. Recorta esta para guardarla, o conserva los datos en un ModuleScript.
templateswindow-yours-lead = Tu versión de la base.
templateswindow-yours-body = Cada { $class } nuevo empieza así. “Restablecer original” elimina { $file } y recupera la versión integrada.
templateswindow-starter-lead = Base integrada.
templateswindow-starter-body = Cada { $class } nuevo empieza así. Edítala y RbxNative guardará tu versión como { $file }, que reemplaza la integrada.

# Skipped file pane
templateswindow-not-used = No se usa como plantilla.
templateswindow-reason-too-large = Pesa { $size }; una plantilla puede pesar como máximo 256 KiB, para que un archivo generado perdido nunca termine en el Source de un script.
templateswindow-reason-not-utf8 = No es texto UTF-8, así que no se puede leer como código Luau. Vuelve a guardarlo como UTF-8 para usarlo.
templateswindow-reason-unreadable = RbxNative no pudo leerlo. Comprueba que el archivo sea tuyo y se pueda leer.
templateswindow-where = Ubicación
templateswindow-show-in-folder = Mostrar en carpeta
templateswindow-open-elsewhere = Abrir en otro editor
templateswindow-delete-file = Eliminar archivo

# Status line and menu preview
templateswindow-size-bytes = { $n } B
templateswindow-size-kib = { $n } KiB
templateswindow-size-of-limit = { $size } de { $max } KiB
templateswindow-status-built-in = Integrada, aún nada en disco
templateswindow-status-saved = Guardado
templateswindow-status-saving = Guardando…
templateswindow-status-not-saved = Sin guardar
templateswindow-status-failed = Sin guardar: { $error }
templateswindow-shows-up-as = APARECE COMO
templateswindow-menu-model = Modelo › Insertar { $name } ({ $class })
templateswindow-menu-script = Script ▾ › { $name } ({ $class })
