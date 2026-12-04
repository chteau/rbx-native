# Recording file errors
playtests-file-truncated = archivo truncado
playtests-file-bad-utf8 = texto UTF-8 no válido
playtests-file-bad-magic = no es una grabación (firma incorrecta)
playtests-file-newer-version = la versión de grabación { $version } es más reciente que la admitida
playtests-file-unknown-tag = etiqueta de evento desconocida { $tag }

# Bug report
playtests-report-more-one = …y { $n } más
playtests-report-more-other = …y { $n } más
playtests-report-more-many = …y { $n } más
playtests-report-player = jugador { $user }
playtests-report-title = Prueba de juego: { $name }
playtests-players-one = { $n } jugador
playtests-players-other = { $n } jugadores
playtests-players-many = { $n } de jugadores
playtests-deaths-one = { $n } muerte
playtests-deaths-other = { $n } muertes
playtests-deaths-many = { $n } de muertes
playtests-report-errors = Errores y advertencias
playtests-report-error = Error: { $message }
playtests-report-warning = Advertencia: { $message }
playtests-deaths = Muertes
playtests-report-markers = Marcadores

# Repro files
playtests-size-bytes = { $size } B
playtests-size-kilobytes = { $size } KB
playtests-size-megabytes = { $size } MB
playtests-repro-no-entry = no contiene { $name }
playtests-repro-entry-too-big = su { $name } es demasiado grande para leerlo
playtests-repro-entry-damaged = su { $name } está dañado ({ $error })
playtests-repro-not-zip = no es un archivo de reproducción (no es un archivo zip)
playtests-repro-no-manifest = no es un archivo de reproducción (no contiene repro.json)
playtests-repro-manifest-unreadable = no se puede leer su repro.json ({ $error })
playtests-repro-other-format = no es un archivo de reproducción (repro.json indica otro formato)
playtests-repro-newer = se creó con un RbxNative más reciente ({ $editor }, formato de reproducción { $format }); este, { $running }, lee hasta el formato { $supported }. Actualiza RbxNative para abrirlo
playtests-repro-unknown-version = versión desconocida
playtests-repro-manifest-incomplete = su repro.json está incompleto ({ $error })
playtests-repro-unknown-kind = contiene una grabación { $kind }, que este RbxNative ({ $running }) no puede reproducir
playtests-repro-recording-unreadable = no se puede leer su grabación: { $error }
playtests-repro-place-damaged = su lugar está dañado (no coincide con el hash con el que se guardó)
playtests-repro-made-newer = Creado con RbxNative { $made }, más reciente que este ({ $running }): todo lo grabado que esta versión no conozca queda fuera de la reproducción.
playtests-repro-made-other = Creado con RbxNative { $made }; este es { $running }.
playtests-repro-local-differs = Esta reproducción no incluye su lugar, así que se reproduce sobre tu copia del lugar { $id } ({ $path }), que no es el mismo archivo que se grabó: se guardó después, o en otro formato, así que puede que las cosas no coincidan.
playtests-repro-missing-place = Esta reproducción no incluye su lugar, y el lugar { $id } no está en esta computadora, así que se reproduce sobre un Baseplate vacío. Abre primero { $name } desde Inicio para reproducirla sobre el lugar real.
playtests-repro-missing-own-place = Esta reproducción no incluye su lugar, y ese lugar no está en esta computadora, así que se reproduce sobre un Baseplate vacío. Abre primero { $name } desde Inicio para reproducirla sobre el lugar real.

# Session
playtests-no-config-folder = no hay carpeta de configuración donde guardarla
playtests-recorded = Se grabaron { $duration } con { $players } y { $deaths }; reprodúcelo en el panel Pruebas de juego.
playtests-save-failed = No se pudo guardar la grabación de la prueba: { $error }
playtests-rename-failed = No se pudo cambiar el nombre de la grabación: { $error }
playtests-delete-failed = No se pudo eliminar la grabación: { $error }

# Dock
playtests-empty = Aún no hay nada grabado para este lugar. Cada sesión de juego graba aquí la posición, la cámara, las muertes, el chat y los errores de cada jugador, para reproducirlos sobre la vista 3D. Los scripts del juego también pueden marcar momentos, con una protección para que un juego publicado lo omita: { $code }
playtests-off = No
playtests-heat-presence = Presencia
playtests-heat-stuck = Atascos
playtests-options = Opciones del panel Pruebas de juego
playtests-pause = Pausar
playtests-play = Reproducir
playtests-speed = Velocidad
playtests-heat = Calor
playtests-record = Grabar
playtests-delete = Eliminar
playtests-unreadable = No se puede leer { $file }: { $error }
playtests-rename = Renombrar
playtests-export = Exportar repro…
playtests-export-hint = Guardar { $name } como un solo archivo .rbxrepro para adjuntarlo a un informe de errores
playtests-copy-report = Copiar informe
playtests-copy-report-hint = Copiar un resumen en Markdown: tiempo, jugadores, muertes, errores, marcadores
playtests-more = Más
