# Test ribbon › Network tile and popover
play2-net-footnote = Moldea el tráfico UDP del juego del cliente de Roblox, así que el propio juego tiene lag. Las descargas (TCP) y la vista en vivo de este editor no se ralentizan.
play2-net-footnote-windivert = Usa el WinDivert incluido.
play2-net-footnote-sober = Requiere Sober o Roséline.
play2-net-footnote-first-windows = El primer Jugar con red simulada en esta ventana pide aprobación de administrador.
play2-net-footnote-first-macos = El primer Jugar con red simulada instala un pequeño auxiliar con permisos root (pf y dummynet necesitan root) y pide tu contraseña una vez.
play2-net-latency = Latencia
play2-net-jitter = Fluctuación
play2-net-loss = Pérdida de paquetes (máx. 0.5)
play2-net-tile = Red
play2-net-tooltip = Simulación de red: { $name }
play2-net-tooltip-needs = Simulación de red: { $name } ({ $needs })
play2-net-delete = Eliminar
play2-net-reset = Restablecer
play2-net-save = Guardar
play2-net-apply = Aplicar
play2-net-replace-apply = Reemplazar y aplicar
play2-net-save-apply = Guardar y aplicar
play2-net-title = Simulación de red
play2-net-preset = Ajuste
play2-net-inbound = Entrante
play2-net-inbound-hint = servidor → cliente
play2-net-outbound = Saliente
play2-net-outbound-hint = cliente → servidor

# Network shaper
play2-shaper-change-failed = No se pudo cambiar la simulación de red: { $error }.
play2-shaper-off = La simulación de red está desactivada en esta prueba: { $reason }.
play2-shaper-flatpak = la versión Flatpak no puede iniciar Sober dentro de un espacio de nombres de red simulada (eso requiere flatpak, unshare y slirp4netns del sistema anfitrión); la versión de GitHub de rbx-native sí lo permite
play2-shaper-no-client = requiere el cliente Sober o Roséline (flatpak), y no se encontró ninguno
play2-shaper-unpack-failed = no se pudo desempaquetar slirp4netns ({ $err })
play2-shaper-notice = Simulación de red: { $notice }.
play2-shaper-not-supported = no es compatible aquí
play2-shaper-unsupported = no disponible en esta plataforma: no hay un simulador de paquetes para ella
play2-net-needs-first-windows = el primer Jugar con red simulada en esta ventana pide aprobación de administrador
play2-net-needs-first-macos = el primer Jugar con red simulada instala un pequeño auxiliar con permisos root (pf y dummynet necesitan root) y pide tu contraseña una vez
play2-net-needs-shipped = usa WinDivert.dll y WinDivert64.sys, incluidos junto al editor
play2-net-needs-both = { $shipped }; { $first }

# Play session: preparing the place
play2-warn-breakpoints = { $name } se ejecuta sin puntos de interrupción en esta prueba: no se pudo preparar para la depuración ({ $err }).
play2-warn-purchases = { $name } llama a MarketplaceService, pero no se pudo preparar para compras de prueba ({ $err }); sus compras no se simulan en esta prueba.
play2-warn-prints = No se pudo preparar { $name } para imprimir tablas como árboles ({ $err }); sus tablas impresas se muestran como texto sin formato en esta prueba.
play2-warn-marks = No se pudo preparar { $name } para las marcas de prueba ({ $err }); sus llamadas a rbxnative.mark se omiten en esta prueba.
play2-warn-touches = { $name } usa UserInputService, pero no se pudo preparar para toques simulados ({ $err }); en un dispositivo táctil simulado detecta el mouse en esta prueba.
play2-no-instances = El lugar no tiene instancias, así que no hay nada que jugar.
play2-preflight-too-large = El lugar pesa { $size } MB; Roblox acepta como máximo { $max } MB mediante Open Cloud.
play2-preflight-incomplete-one = { $n } instancia de { $class } podría publicarse incompleta mediante Open Cloud.
play2-preflight-incomplete-other = { $n } instancias de { $class } podrían publicarse incompletas mediante Open Cloud.
play2-preflight-incomplete-many = { $n } de instancias de { $class } podrían publicarse incompletas mediante Open Cloud.

# Play session: Output rows
play2-connected = Conectado al servidor (versión del lugar: { $version }).
play2-disabled-http = Las solicitudes HTTP están desactivadas en el juego, y la sonda no puede funcionar sin ellas.
play2-disabled-loadstring = loadstring está desactivado en el juego, y la sonda no puede funcionar sin él.
play2-disabled-both = Las solicitudes HTTP y loadstring están desactivados en el juego, y la sonda no puede funcionar sin ellos.
play2-stopped = Juego detenido.
play2-ended-client = El juego terminó: se cerró Roblox.
play2-ended-window = El juego terminó: se cerró la ventana de Roblox.
play2-ended-left = El juego terminó: saliste del juego.
play2-ended-server = El juego terminó: el servidor se apagó.
play2-failed-update-pending = Error al jugar: Sober no puede unirse a juegos en este momento. Está esperando una actualización para la última versión de Roblox. Instala Roséline (net.buwryy.Roseline) y Jugar lo usará mientras Sober no funcione.
play2-failed-unavailable = Error al jugar: Sober no puede unirse a juegos en este momento ({ $why }). Instala Roséline (net.buwryy.Roseline) y Jugar lo usará mientras Sober no funcione.
play2-failed-closed-early = Error al jugar: Roblox se cerró antes de que se abriera el juego.
play2-failed = Error al jugar: { $text }

# Test ribbon › stats readout
play2-stats-fps = { $value } fps
play2-stats-ping-short = { $value } ms de ping
play2-stats-player-count-one = { $n } jugador
play2-stats-player-count-other = { $n } jugadores
play2-stats-player-count-many = { $n } de jugadores
play2-stats-memory-short = { $value } MB
play2-stats-entry = { $label }: { $value }
play2-unit-megabytes = MB
play2-unit-kilobytes-per-second = KB/s
play2-stats-frame-rate = Fotogramas/s
play2-stats-physics-rate = Tasa de física
play2-stats-frame-time = Tiempo de fotograma
play2-stats-ping = Ping
play2-stats-memory = Memoria
play2-stats-sent = Enviado
play2-stats-received = Recibido
play2-stats-instances = Instancias: { $count }
play2-stats-players = Jugadores: { $count }

# 3D view veil (macOS)
play2-veil-title = Hay una sesión de juego de Roblox activa
play2-veil-text = macOS no puede mostrar el juego dentro de esta vista, así que se ejecuta en la app de Roblox. Presiona F8 en el juego para abrir el panel de RbxNative: Salida, estadísticas y el depurador.
play2-veil-stop = Detener
play2-veil-show = Mostrar Roblox
play2-veil-not-running = Roblox ya no se está ejecutando.
play2-net-footnote-local = Moldea el tráfico entre el servidor de Local Run y sus jugadores, así que el propio juego tiene lag. Las descargas de este editor no se ralentizan.
