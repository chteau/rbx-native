# Plantillas de script › nombres y archivos
misc4-name-empty = Los nombres no pueden estar vacíos.
misc4-name-forbidden = Los nombres no pueden contener / \ : * ? " < > |
misc4-name-dot = Los nombres no pueden empezar ni terminar con un punto.
misc4-name-too-long = Los nombres no pueden superar los { $max } caracteres.
misc4-name-reserved = “Default” está reservado para la plantilla inicial.
misc4-name-taken = Ya existe una plantilla de { $class } llamada { $name }. Los nombres no pueden repetirse dentro de una clase.
misc4-template-too-large = Las plantillas no pueden superar los 256 KiB.
misc4-template-no-folder = No hay carpeta de configuración donde guardar plantillas.

# Ventana de gráfico de secuencia
misc4-sequence-time = Tiempo
misc4-sequence-value = Valor
misc4-sequence-envelope = Envolvente
misc4-sequence-color = Color
misc4-sequence-delete-stop = Eliminar punto
misc4-reset = Restablecer

# Ventana del editor
misc4-assets-offline = { $count } activo(s) no están en caché y no se pueden obtener sin conexión. { $reason }.
misc4-search = Buscar
misc4-search-wally = Buscar en Wally
misc4-layout-name-placeholder = Nombre del nuevo diseño
misc4-rig-user-placeholder = UserId, p. ej. 156
misc4-icon-pack-load-failed = no se pudo cargar el paquete de iconos { $name }
misc4-icon-pack-save-failed = no se pudo recordar el paquete de iconos: { $error }
misc4-settings-save-failed = no se pudo guardar la configuración: { $error }

# Propiedades › Atributos y etiquetas
misc4-attributes = Atributos
misc4-attribute-rename = Renombrar atributo
misc4-attribute-remove = Quitar atributo
misc4-attribute-new = Nuevo atributo
misc4-attribute-add = Agregar atributo
misc4-tags = Etiquetas
misc4-tag-remove = Quitar etiqueta
misc4-tag-new = Nueva etiqueta
misc4-tag-add = Agregar etiqueta

# Panel de bytecode
misc4-bytecode-options = Opciones del panel de bytecode
misc4-bytecode-lines-one = { $n } línea
misc4-bytecode-lines-other = { $n } líneas
misc4-bytecode-lines-many = { $n } de líneas
misc4-bytecode-error = Error
misc4-bytecode-compiling = Compilando…
misc4-bytecode-view-remarks = Notas
misc4-bytecode-view-assembly = Ensamblador
misc4-bytecode-view-ir-assembly = IR + Ensamblador
misc4-bytecode-copy-hint = Copiar todo el listado
misc4-copy = Copiar
misc4-bytecode-optimize = Optimizar
misc4-bytecode-optimize-none = Sin optimización
misc4-bytecode-optimize-default = Predeterminado: plegado de constantes y llamadas rápidas, aún fácil de depurar
misc4-bytecode-optimize-full = Además, expansión en línea y desenrollado de bucles, lo que ejecutan los juegos en vivo
misc4-bytecode-debug = Depuración
misc4-bytecode-debug-none = Sin información de depuración
misc4-bytecode-debug-lines = Información de líneas y nombres de funciones, suficiente para un traceback
misc4-bytecode-debug-full = También nombres de variables locales y upvalues, lo que necesita un depurador
misc4-bytecode-roblox-hint = Compilar como Roblox: Vector3.new se pliega a una constante y el generador de código nativo conoce los tipos de datos de Roblox
misc4-bytecode-cold = Todas las funciones
misc4-bytecode-cold-hint = Código nativo para todas las funciones, incluso las que el generador de código omitiría por no valer la pena
misc4-bytecode-target = Destino
misc4-bytecode-target-host = Este equipo
misc4-bytecode-target-a64-plain = ARM64 (sin extensiones)
misc4-bytecode-empty = Abre un script para ver a qué lo compila Luau

# Barra de título y pestañas de documentos
misc4-document-viewport = Vista 3D
misc4-document-scripts = Editor de scripts
misc4-document-ui-editor = Editor de interfaz
misc4-document-animation = Editor de animación
misc4-window-minimize = Minimizar
misc4-window-maximize = Maximizar
misc4-close = Cerrar
misc4-offline = Sin conexión
misc4-documents = Documentos
misc4-document-add = Nuevo lugar, abrir un archivo o reabrir un editor
misc4-document-close = Cerrar { $name }

# Cerrar lugar
misc4-new-failed = Nuevo: { $error }
misc4-open-failed = Abrir: { $error }
misc4-close-title-restart = ¿Guardar los cambios de { $title } antes de reiniciar?
misc4-close-title-open = ¿Guardar los cambios de { $title } antes de abrir otro lugar?
misc4-close-title = ¿Guardar los cambios de { $title }?
misc4-close-body-restart = RbxNative se reinicia para aplicar las funciones beta. Los cambios sin guardar se perderán si no los guardas.
misc4-close-body-open = Tus cambios se perderán si abres otro lugar sin guardarlos.
misc4-close-body = Tus cambios se perderán si cierras el lugar sin guardarlos.
misc4-close-discard = No guardar
misc4-cancel = Cancelar
misc4-save = Guardar

# Coedición en vivo
misc4-coedit-needs-relay = La coedición en vivo necesita el relay alojado (el predeterminado) o un Worker; este lugar indica un servidor ntfy, así que las ediciones no se comparten.
misc4-coedit-gap = Coedición: el relay ya no conserva algunas ediciones hechas antes de que te unieras. Vuelve a abrir el lugar desde su último guardado para asegurarte de tenerlas.
misc4-coedit-note = Coedición: { $note }
