# Background helper
updateplanning2-helper-flatpak = La versión Flatpak no puede instalar un temporizador de systemd, así que los pasos solo se ejecutan con el editor abierto.
updateplanning2-helper-systemd = Un temporizador de usuario de systemd (rbx-native-update-planning.timer) los ejecuta cada minuto.
updateplanning2-helper-launchd = Un agente de launchd (com.rbx-native-update-planning) los ejecuta cada minuto.
updateplanning2-helper-task-scheduler = Una tarea del Programador de tareas (rbx-native-update-planning) los ejecuta cada minuto.
updateplanning2-helper-no-home = no hay HOME

# Overlay styles
updateplanning2-style-hourglass = Franja con reloj de arena
updateplanning2-style-sash = Cinta de esquina
updateplanning2-style-badge = Insignia redonda

# Countdown
updateplanning2-countdown-days = { $d }d { $h }h
updateplanning2-countdown-hours = { $h }h { $m }m
updateplanning2-countdown-minutes = { $m }m { $s }s
updateplanning2-countdown-seconds = { $s }s

# Runner and notifications
updateplanning2-image-missing = falta la imagen del paso: { $error }
updateplanning2-new-icon-live = { $experience }: el icono nuevo está publicado
updateplanning2-timer-icon-live = { $experience }: el icono de { $label } está publicado
updateplanning2-notification-title = Planificación de actualizaciones

# Update time field
updateplanning2-when-format = Escríbelo como YYYY-MM-DD HH:MM
updateplanning2-when-skipped = Esa hora se salta por un cambio de horario
updateplanning2-when-passed = Esa hora ya pasó
