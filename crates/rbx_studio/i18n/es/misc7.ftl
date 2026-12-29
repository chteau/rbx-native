# Entorno aislado de Jugar
misc7-sandbox-setting = Configuración › Cuenta › Jugar
misc7-sandbox-origin = Jugar publica copias de prueba en tu experiencia de pruebas (lugar { $place }): { $url }. Puedes cambiarlo en { $setting }.
misc7-sandbox-list-failed = No se pudo comprobar si ya existe una experiencia de pruebas ({ $err }). Mejor pega un enlace de lugar en { $setting }.
misc7-sandbox-no-sign-in = Crear la experiencia de pruebas requiere tu sesión de Roblox. Inicia sesión en Configuración › Cuenta o pega un enlace de lugar en { $setting }.
misc7-sandbox-sign-in-expired = Tu sesión de Roblox expiró: vuelve a iniciar sesión en Configuración › Cuenta.
misc7-sandbox-refused = Roblox se negó a crear la experiencia de pruebas ({ $err }). Mejor pega un enlace de lugar en { $setting }.
misc7-sandbox-name-refused = Roblox creó la experiencia { $id } pero rechazó su nombre ({ $err }). Cámbiale el nombre a “{ $name }” en Configuración del juego.
misc7-sandbox-not-private = La experiencia de pruebas { $id } no es privada. Ponla como privada en Configuración del juego.

# Panel previo a la publicación
misc7-prepublish-rule-broken-asset = Ids de contenido que no son referencias `rbxassetid://`, que Roblox dice que no existen o rechaza, e ids vacíos que un MeshPart, FileMesh, Animation, Sound o Decal necesita.
misc7-prepublish-rule-not-checked = Ids que no se pudieron consultar al servicio de activos (sin conexión). Solicitudes de solo lectura, una por id en cada sesión.
misc7-prepublish-rule-local = Archivos guardados junto al lugar, de la carpeta Solo en local del Administrador de activos. Roblox no los tiene, así que no se cargarán allí hasta que los subas.
misc7-prepublish-rule-deprecated = `wait`, `spawn`, `delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace` y los métodos que el volcado de la API etiqueta como Deprecated.
misc7-prepublish-rule-unanchored = Piezas sin anclar en el Workspace sin soldadura ni restricción hacia una pieza anclada, fuera de personajes y herramientas, contadas por modelo.
misc7-prepublish-rule-pcall = Llamadas a DataStore y MemoryStore que no están dentro de `pcall`, `xpcall` o una Promise.
misc7-prepublish-rule-geometry = MeshParts que superan el límite de { $mesh } triángulos de Roblox (error), uniones de más de { $union } triángulos.
misc7-prepublish-rule-budget = Más de { $parts } piezas o { $instances } instancias en el lugar.
misc7-prepublish-rule-streaming = Con StreamingEnabled, código del cliente que accede a una pieza con `.` en lugar de `WaitForChild`.
misc7-prepublish-rule-audit = También se muestra todo lo que encuentra la Auditoría de seguridad, con sus propias reglas.
misc7-prepublish-options = Opciones del panel de prepublicación
misc7-prepublish-checking = Revisando…
misc7-prepublish-ask = Preguntar antes de publicar
misc7-prepublish-hide-rules = Ocultar reglas
misc7-prepublish-rules = Reglas
misc7-prepublish-check-now = Revisar ahora
misc7-prepublish-errors-one = { $n } error
misc7-prepublish-errors-other = { $n } errores
misc7-prepublish-errors-many = { $n } de errores
misc7-prepublish-warnings-one = { $n } advertencia
misc7-prepublish-warnings-other = { $n } advertencias
misc7-prepublish-warnings-many = { $n } de advertencias
misc7-prepublish-infos-one = { $n } aviso
misc7-prepublish-infos-other = { $n } avisos
misc7-prepublish-infos-many = { $n } de avisos
misc7-prepublish-clean = No se encontraron problemas
misc7-prepublish-security-audit = Auditoría de seguridad

# Copiar / Pegar propiedades
misc7-clipboard-copy = Copiar propiedades
misc7-clipboard-paste = Pegar propiedades
misc7-clipboard-copied-one = Se copió { $n } propiedad de { $class } "{ $name }"
misc7-clipboard-copied-other = Se copiaron { $n } propiedades de { $class } "{ $name }"
misc7-clipboard-copied-many = Se copiaron { $n } de propiedades de { $class } "{ $name }"
misc7-clipboard-nothing = Ninguna de las propiedades copiadas de { $class } se aplica aquí, o ya coinciden
misc7-clipboard-pasted = Se pegaron { $properties } en { $instances }
misc7-clipboard-properties-one = { $n } propiedad
misc7-clipboard-properties-other = { $n } propiedades
misc7-clipboard-properties-many = { $n } de propiedades
misc7-clipboard-instances-one = { $n } instancia
misc7-clipboard-instances-other = { $n } instancias
misc7-clipboard-instances-many = { $n } de instancias

# Filas de propiedades
misc7-property-pick-object = Elige un objeto en el Explorador
misc7-ref-clear-none = Borrar (ninguno)
misc7-ref-clear-nil = Borrar (nil)
misc7-ref-selecting = Seleccionando…
misc7-ref-select-class = Seleccionar { $class }…

# Modo de consulta y arrastre del Explorador
misc7-query-selected = Seleccionado: { $matches }
misc7-query-mode = Modo de consulta
misc7-query-select = Seleccionar
misc7-query-search = Buscar
misc7-query-matches-one = { $n } coincidencia
misc7-query-matches-other = { $n } coincidencias
misc7-query-matches-many = { $n } de coincidencias
misc7-drag-instances-one = { $n } instancia
misc7-drag-instances-other = { $n } instancias
misc7-drag-instances-many = { $n } de instancias

# Grafo de require
misc7-require-title = Grafo de require
misc7-require-graphing = Generando grafo…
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
misc7-require-unknowns-one = { $n } desconocido
misc7-require-unknowns-other = { $n } desconocidos
misc7-require-unknowns-many = { $n } de desconocidos
misc7-require-rerun = Repetir
misc7-require-modules-one = { $n } módulo
misc7-require-modules-other = { $n } módulos
misc7-require-modules-many = { $n } de módulos
misc7-require-never-received = Ln { $line }, el cliente nunca recibe { $name }
misc7-require-name-line = { $name } · Ln { $line }
misc7-require-line = Ln { $line }
misc7-require-section-cycles = CICLOS
misc7-require-section-crossing = CLIENTE REQUIERE SERVIDOR
misc7-require-section-unknown = REQUIRES DESCONOCIDOS
misc7-require-section-unused = MÓDULOS SIN USO
misc7-require-no-issues = No hay ciclos, cruces, requires desconocidos ni módulos sin uso.
misc7-require-legend-unknown = desconocido
misc7-require-legend-crossing = cliente → servidor
misc7-require-legend-cycle = ciclo
misc7-require-empty = No hay ModuleScripts y ningún script usa require.
misc7-require-tag-unused = sin uso
misc7-require-tag-client = cliente
