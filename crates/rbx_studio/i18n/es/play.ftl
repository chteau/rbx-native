# Jugar: actualizaciones del cliente y pasos de inicio
play-client-updated = { $name } se actualizó a su versión más reciente.
play-client-update-failed = No se pudo actualizar { $name } ({ $why }), así que esta prueba usa la versión instalada.
play-real-client = Jugar antiguo (Sober / Roséline)
play-local-offline = No tienes conexión, así que Jugar usa Local Run, aquí mismo en el editor.
play-local-signed-out = No has iniciado sesión en Roblox, así que Jugar usa Local Run, aquí mismo en el editor.
play-local-no-client = El cliente de Roblox no está instalado, así que Jugar usa Local Run, aquí mismo en el editor.
play-local-network-lost = Ya no se puede contactar con Roblox, así que esta prueba se juega en Local Run.
play-step-sandbox = Preparando la experiencia de pruebas…
play-sandbox-made = Se creó una experiencia de pruebas privada para Jugar: una experiencia llamada “{ $name }” en tu cuenta. Puedes cambiarla en { $setting }.
play-step-checking = Buscando Roblox…
play-fail-no-sandbox = no se eligió ningún lugar de pruebas.
play-fail-channel = no se pudo iniciar el canal local: { $err }.
play-step-closing = Cerrando Roblox…
play-fail-close = No se pudo cerrar Roblox: { $err }.
play-step-tunnel-open = Abriendo el túnel…
play-fail-cloudflared = no se pudo descomprimir el cloudflared incluido: { $err }
play-step-tunnel-wait = Esperando el túnel…
play-fail-tunnel-timeout = el túnel no respondió en 60 segundos.
play-step-preparing = Preparando el lugar…
play-step-publishing = Publicando en la experiencia de pruebas…
play-fail-publish = falló la publicación en la experiencia de pruebas: { $err }
play-restart-failed = No se pudieron reiniciar los servidores de prueba antiguos ({ $err }), así que Jugar puede caer en un servidor desactualizado.
play-rename-scope = Tu cuenta no puede editar este lugar.
play-rename-failed = No se pudo cambiar el nombre de la experiencia de pruebas a “{ $name }” ({ $err }). { $why }
play-step-starting = Iniciando Roblox…
play-fail-start = No se pudo iniciar Roblox: { $err }.
play-step-embedding = Integrando la ventana de Roblox…
play-embed-no-keyboard = { $err } Haz clic en el juego; puede que no reciba el teclado.
play-embed-own-window = { $err } Roblox se queda en su propia ventana.
play-sober-update-pending = está esperando una actualización para la versión más reciente de Roblox
play-client-switch = { $from } no puede entrar a juegos ahora ({ $why }). Esta prueba se abre en { $next }.

# Sesión en curso
play-teleporting = Teletransportando: siguiéndote al próximo servidor.
play-followed = Te seguimos al nuevo servidor.
play-join-copied = Se copió el enlace para unirse a este servidor: { $uri }
play-join-none = Aún no hay un servidor de Jugar activo al que invitar.
play-script-only-in-game = { $path } solo existe en el juego en ejecución, así que no se puede mostrar su código.

# Diálogos
play-sandbox-dialog-title = Se creó una experiencia privada para Jugar
play-sandbox-dialog-body = Es una experiencia llamada “{ $name }” en tu cuenta. Puedes cambiarla en Configuración.
play-sandbox-dialog-open = Abrir el ajuste
play-ok = Aceptar
play-running-title = Roblox ya está abierto
play-running-body = Jugar lo cierra e inicia tu prueba.
play-cancel = Cancelar
play-close-and-play = Cerrar y jugar

# Opciones del cliente
play-desktop-menus-touch = { $client } ejecuta el cliente de escritorio de Roblox, así que los menús propios de Roblox siguen siendo los de escritorio. Tus scripts igual ven un dispositivo táctil.
play-desktop-menus-console = { $client } ejecuta el cliente de escritorio de Roblox, así que los menús propios de Roblox siguen siendo los de escritorio. Tus scripts igual ven una consola.
play-flatpak-options = La versión Flatpak abre Sober a través del portal de escritorio, así que el dispositivo simulado y el emulador de control no llegan a esta prueba. La versión de GitHub de rbx-native sí los tiene.

# Simulador de red
play-network-off = Apagado
play-network-custom = Personalizado
play-network-name-empty = Ponle un nombre al ajuste predefinido.
play-network-name-reserved = Los nombres de ajustes integrados y “Personalizado” están reservados.
play-network-next-play = Se aplica la próxima vez que uses Jugar: esta prueba inició sin simulación.
play-network-menu-off = Desactivado (sin simulación)
play-network-flatpak = No está en la versión Flatpak: simular la red requiere flatpak, unshare y slirp4netns del sistema anfitrión. La versión de GitHub de rbx-native sí lo incluye.

# Ajustes de simulación de red (nombres de Studio)
play-network-preset-fiber = Fibra ideal
play-network-preset-broadband = Banda ancha por cable
play-network-preset-wifi = Wi-Fi doméstico
play-network-preset-4g = Móvil estándar (4G/LTE)
play-network-preset-3g = Mala conexión (3G)
