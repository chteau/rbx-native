# Ventana
settingswindow-title = Configuración
settingswindow-search-placeholder = Buscar ajustes
settingswindow-layout-name-placeholder = Nombra este diseño

# Acerca de
settingswindow-about-dev-build = v{ $version } (compilación de desarrollo)
settingswindow-about-version = Versión
settingswindow-about-releases = Lanzamientos
settingswindow-about-source = Código fuente
settingswindow-about-repository = Repositorio
settingswindow-about-source-describe = Código abierto bajo la licencia MIT, en github.com/chteau/rbx-native.
settingswindow-about-licences = Textos de licencia
settingswindow-about-licences-describe = CREDITS.md y la carpeta licenses se incluyen junto al programa, con THIRD-PARTY-LICENSES.html para los crates de Rust integrados.
settingswindow-about-open-page = Abrir página

# Asistentes de IA
settingswindow-ai-server = Servidor
settingswindow-ai-connect = Conectar un cliente
settingswindow-ai-capabilities = Qué puede hacer
settingswindow-ai-status-running = ACTIVO
settingswindow-ai-listening = Escuchando en 127.0.0.1:{ $port } para el puente stdio · studio { $studio }
settingswindow-ai-status-failed = FALLÓ
settingswindow-ai-failed-describe = No pudo iniciarse; la Salida explica por qué.
settingswindow-ai-status-off = APAGADO
settingswindow-ai-off-describe = Actívalo para que un cliente de IA pueda leer y editar el lugar abierto.
settingswindow-ai-mcp-server = Servidor MCP
settingswindow-ai-clients-server-off = Ninguno mientras el servidor está apagado.
settingswindow-ai-clients-none-yet = Ninguno todavía. Un cliente se conecta en su primera llamada a una herramienta.
settingswindow-ai-clients-none-last = Ninguno conectado · última llamada { $ago }
settingswindow-ai-attached-last-one = { $n } conectado · última llamada { $ago }
settingswindow-ai-attached-last-other = { $n } conectados · última llamada { $ago }
settingswindow-ai-attached-last-many = { $n } de conectados · última llamada { $ago }
settingswindow-ai-attached-one = { $n } conectado
settingswindow-ai-attached-other = { $n } conectados
settingswindow-ai-attached-many = { $n } de conectados
settingswindow-ai-testing = Probando…
settingswindow-ai-test = Probar conexión
settingswindow-ai-clients = Clientes
settingswindow-ai-copied = Copiado
settingswindow-ai-copy = Copiar
settingswindow-ai-client = Cliente
settingswindow-ai-config-file = Archivo de config.
settingswindow-ai-add-desktop = Agregar a Claude Desktop
settingswindow-ai-age-seconds = hace { $n } s
settingswindow-ai-age-minutes = hace { $n } min
settingswindow-ai-age-hours = hace { $n } h

# Prueba de conexión
settingswindow-ai-probe-error = El puente no funcionó: { $error }.
settingswindow-ai-editors-one = { $n } editor
settingswindow-ai-editors-other = { $n } editores
settingswindow-ai-editors-many = { $n } de editores
settingswindow-ai-probe-ok-one = El puente respondió con { $n } herramienta y llegó a { $editors }, incluido este. Un cliente configurado como se indica abajo funcionará.
settingswindow-ai-probe-ok-other = El puente respondió con { $n } herramientas y llegó a { $editors }, incluido este. Un cliente configurado como se indica abajo funcionará.
settingswindow-ai-probe-ok-many = El puente respondió con { $n } de herramientas y llegó a { $editors }, incluido este. Un cliente configurado como se indica abajo funcionará.
settingswindow-ai-probe-missed-one = El puente respondió con { $n } herramienta, pero no llegó a este editor (encontrados: { $editors }). ¿El servidor MCP está activo aquí?
settingswindow-ai-probe-missed-other = El puente respondió con { $n } herramientas, pero no llegó a este editor (encontrados: { $editors }). ¿El servidor MCP está activo aquí?
settingswindow-ai-probe-missed-many = El puente respondió con { $n } de herramientas, pero no llegó a este editor (encontrados: { $editors }). ¿El servidor MCP está activo aquí?

# Instalación en Claude Desktop
settingswindow-ai-kept-one = Se conservó tu otro servidor.
settingswindow-ai-kept-other = Se conservaron tus otros { $n } servidores.
settingswindow-ai-kept-many = Se conservaron tus otros { $n } de servidores.
settingswindow-ai-backup = El archivo anterior se guardó como { $file }.
settingswindow-ai-reload = Cierra y vuelve a abrir Claude Desktop para cargarlo.
settingswindow-ai-unchanged = { $name } ya está configurado ahí; no se cambió nada.
settingswindow-ai-added = Se agregó { $name }.
settingswindow-ai-updated = Se actualizó { $name } (ejecutaba { $command }).
settingswindow-ai-something-else = otra cosa

# Grupos de herramientas
settingswindow-ai-group-explore = Explorar el lugar
settingswindow-ai-group-explore-describe = Buscar en el árbol, inspeccionar las propiedades de cualquier instancia, distinguir los editores abiertos. Revisar la UI en móvil, tableta, ordenador y TV.
settingswindow-ai-group-scripts = Leer y editar scripts
settingswindow-ai-group-scripts-describe = Leer, buscar y hacer grep en todos los scripts. Cada edición es un paso de deshacer propio.
settingswindow-ai-group-luau = Ejecutar Luau
settingswindow-ai-group-luau-describe = Ejecutar código en el lugar editado, o en el cliente o servidor de una prueba de juego.
settingswindow-ai-group-playtest = Prueba de juego
settingswindow-ai-group-playtest-describe = Iniciar y detener Play, leer la Salida, capturar la vista 3D, mover el personaje, escribir y hacer clic.
settingswindow-ai-group-assets = Activos
settingswindow-ai-group-assets-describe = Buscar en la Creator Store, insertar modelos, importar archivos de modelos y kits CC0 gratuitos, subir y almacenar imágenes, subir sonidos. Insertar un rig como PNJ.
settingswindow-ai-group-docs = Documentación y guías de Roblox
settingswindow-ai-group-docs-describe = Leer páginas de creator-docs y guías sobre scripting, creación de mundos, estilo de interfaz, monetización, rendimiento y más.
settingswindow-ai-group-snapshots = Capturas
settingswindow-ai-group-snapshots-describe = Guardar el lugar o un Local Run en marcha, probar algo y volver a ese punto.
settingswindow-ai-group-helpers = Agentes auxiliares y guardado
settingswindow-ai-group-helpers-describe = Delegar una tarea a un auxiliar con el modelo de tu cliente (si admite muestreo) y guardar el lugar.
settingswindow-ai-group-generation = Generación con IA de Studio
settingswindow-ai-group-generation-describe = Se incluyen para que los prompts escritos para Studio sigan funcionando. Roblox no tiene una API pública para ellas, así que cada una explica por qué no puede ejecutarse aquí.
settingswindow-ai-tools-one = { $n } herramienta
settingswindow-ai-tools-other = { $n } herramientas
settingswindow-ai-tools-many = { $n } de herramientas
