# Configuración › Funciones beta
settingswindow3-beta-restart-to-apply = Reinicia para aplicar
settingswindow3-beta-save-failed = no se pudo guardar beta.json: { $error }
settingswindow3-beta-pending-one = { $n } cambio se aplica tras reiniciar.
settingswindow3-beta-pending-other = { $n } cambios se aplican tras reiniciar.
settingswindow3-beta-pending-many = { $n } de cambios se aplican tras reiniciar.
settingswindow3-beta-restart-now = Reiniciar ahora
settingswindow3-beta-empty-title = No hay funciones beta por ahora
settingswindow3-beta-empty-describe = Las funciones en desarrollo aparecen aquí cuando las hay, cada una con su propio interruptor; el cambio se aplica tras reiniciar.

# Configuración › Arrastre y ajuste
settingswindow3-dragger-section-dragging = Al arrastrar
settingswindow3-dragger-hover-ruler-describe = Distancia a la pieza bajo el cursor.
settingswindow3-dragger-target-snap-describe = Resaltar la cara o arista a la que se ajustará el arrastre.
settingswindow3-dragger-measurement-describe = Tamaño y desplazamiento en vivo junto al cursor.
settingswindow3-dragger-dragged-point-describe = Marcar el punto de la pieza que agarraste.
settingswindow3-dragger-section-snapping = Ajuste
settingswindow3-dragger-snap-to-parts-describe = Pegarse a las caras y aristas de otras piezas.
settingswindow3-dragger-align-dragged-describe = Rotar la pieza arrastrada para que coincida con la superficie de abajo.
settingswindow3-dragger-unit-studs = studs
settingswindow3-dragger-move-increment-describe = También en el menú emergente Snap de la cinta.
settingswindow3-dragger-rotate-increment-describe = Ángulo de ajuste de la herramienta Rotar.

# Configuración › Archivos y recuperación: entorno de pruebas de Play
settingswindow3-sandbox-placeholder = Enlace o id del lugar
settingswindow3-sandbox-bad-link = No es un enlace ni un id de lugar.
settingswindow3-sandbox-no-universe = Roblox no tiene ningún universo para ese lugar.
settingswindow3-sandbox-place = Lugar de pruebas
settingswindow3-sandbox-use = Usar
settingswindow3-sandbox-creating = Creando…
settingswindow3-sandbox-create = Crear uno por mí
settingswindow3-sandbox-clear = Borrar
settingswindow3-sandbox-describe = Una experiencia privada tuya. Play publica tu lugar sobre ella; mantenla privada y no la uses para nada más.
settingswindow3-sandbox-ids = Lugar { $place } · Universo { $universe }
settingswindow3-sandbox-dashboard = Abrir en Creator Dashboard
settingswindow3-play-section = Jugar
settingswindow3-network-helper = Asistente de red
settingswindow3-network-helper-remove = Quitar
settingswindow3-network-helper-failed = no se pudo quitar el asistente de red: { $error }
settingswindow3-network-helper-describe = Se instaló la primera vez que Play simuló condiciones de red, para no pedirte la contraseña en cada Play. Si lo quitas, Play te la pedirá de nuevo la próxima vez.

# Actualizaciones
settingswindow3-updates-section = Actualizaciones
settingswindow3-updates-save-failed = no se pudo guardar updates.json: { $error }
settingswindow3-updates-automatic-describe = Busca una nueva versión en GitHub al iniciar RbxNative y la instala para el siguiente arranque. Nunca interrumpe lo que estás haciendo.
settingswindow3-off = No
settingswindow3-updates-idle = Tienes la { $version }.
settingswindow3-updates-checking-describe = Buscando una versión más nueva en GitHub…
settingswindow3-updates-latest = v{ $version } es la última versión.
settingswindow3-updates-installed = v{ $version } está instalada y se usará desde el próximo arranque.
settingswindow3-updates-failed = No se pudo comprobar: { $error }
settingswindow3-updates-checking = Comprobando…
settingswindow3-updates-check-now = Buscar ahora
settingswindow3-updates-check-row = Buscar actualizaciones
settingswindow3-api-newer = API de Roblox más nueva
settingswindow3-api-off = No: los scripts, Propiedades e Insert Object solo conocen la API incluida en esta compilación. Se aplica desde el próximo arranque.
settingswindow3-api-bundled = Descarga una vez al día el volcado de API más reciente de Roblox, para que las clases y miembros nuevos funcionen sin una nueva compilación. Usas el incluido hasta el próximo arranque.
settingswindow3-api-fetched = Usando la { $version }, descargada de Roblox y combinada con la incluida, que agrega { $added }.

# Publicación y recuperación automática
settingswindow3-publishing-section = Publicación
settingswindow3-publishing-strip-describe = Guardar y Publicar en Roblox suben una copia sin capas ni notas 3D. El archivo local las conserva.
settingswindow3-recovery-title = Autorrecuperación
settingswindow3-recovery-describe = Guardar en segundo plano una copia de recuperación del lugar abierto mientras tenga cambios sin guardar. Al desactivarlo se conserva la copia ya escrita.
settingswindow3-recovery-interval = Intervalo
settingswindow3-recovery-minutes = { $minutes } min
settingswindow3-recovery-interval-describe = Cada cuánto se escribe una copia de recuperación. Ctrl+S la elimina.
settingswindow3-recovery-folder = Carpeta de recuperación
settingswindow3-recovery-open = Abrir autoguardados
settingswindow3-copy-name = Nombre de copias de prueba
settingswindow3-copy-name-describe = El nombre que Play da a un lugar de pruebas elegido por ti mientras ejecuta una prueba. El RbxNative Sandbox que Play creó para ti siempre conserva su nombre. { $token } es el nombre del lugar; déjalo vacío para conservar el nombre del lugar de pruebas.

# Configuración › Cuenta
settingswindow3-account-switch = Cambiar
settingswindow3-account-add = Agregar otra cuenta
settingswindow3-signin-done = Sesión iniciada
settingswindow3-signin-out = Cerrar sesión
settingswindow3-signin-in = Iniciar sesión…
settingswindow3-accounts = Cuentas
settingswindow3-accounts-describe = Cada cuenta inicia sesión una vez; cambia sin volver a iniciar sesión.
settingswindow3-studio-presence = Mostrar “In Studio” en Roblox
settingswindow3-studio-presence-describe = Tus amigos te ven en Studio, con el lugar cuando está vinculado.
settingswindow3-offline-env = Sí (RBX_NATIVE_OFFLINE)
settingswindow3-offline = Modo sin conexión
settingswindow3-offline-detected = No se puede acceder a Roblox ahora, así que RbxNative ya está sin conexión. La publicación, los lugares en la nube, los DataStores y el Jugar antiguo con Sober / Roséline esperan la red; Local Run y los activos en caché siguen funcionando.
settingswindow3-offline-describe = Trabajar sin red: nada llega a Roblox ni a la web. La publicación, los lugares en la nube, los DataStores y el Jugar antiguo con Sober / Roséline están desactivados; Local Run y los activos en caché siguen funcionando.

# Discord
settingswindow3-discord-describe = Mostrar “Editing in RbxNative” en tu perfil de Discord.
settingswindow3-discord-hide = Ocultar nombres de lugar y script
settingswindow3-discord-hide-describe = Mostrar solo que estás en RbxNative.
settingswindow3-play-client = Cliente de juego
settingswindow3-play-client-auto = Automático (predeterminado)
settingswindow3-play-client-local = Local Run
settingswindow3-play-client-sober = Roblox real (Sober / Roséline)
settingswindow3-play-client-roblox = Roblox real
settingswindow3-play-client-describe = Lo que inicia Jugar. Automático juega en el cliente de Roblox que usan tus jugadores (Sober o Roséline en Linux) cuando iniciaste sesión, tienes conexión y está instalado, y en Local Run si no. Local Run juega el lugar aquí mismo en el editor, también sin conexión. Roblox real publica una copia en tu sandbox y entra en ella; el nombre del sandbox de abajo solo le importa a él. Las herramientas de prueba MCP usan Local Run, salvo que elijas Roblox real.
settingswindow3-play-own-window = Mantener Roblox en su propia ventana
settingswindow3-play-own-window-describe = Para Roblox real: el juego se abre junto al editor en vez de dentro de la vista 3D. Las herramientas de ratón y teclado del MCP no llegan a él ahí.
settingswindow3-play-own-window-describe-mac = Para Roblox real: el juego se queda en una ventana en vez de pasar a pantalla completa.
settingswindow3-interface = Interfaz de Local Run
settingswindow3-interface-roblox = Como la de Roblox (predeterminada)
settingswindow3-interface-classic = Clásica
settingswindow3-interface-describe = El menú, la barra de objetos, la vida y la lista de jugadores en Local Run. RbxNative y Clásica son las dos de una aplicación exportada y dan a tus scripts la API rbxnative. Se aplica en la próxima ejecución.
