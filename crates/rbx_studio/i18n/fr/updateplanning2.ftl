# Background helper
updateplanning2-helper-flatpak = La version Flatpak ne peut pas installer de minuteur systemd : les étapes ne s’exécutent donc que lorsque l’éditeur est ouvert.
updateplanning2-helper-systemd = Un minuteur utilisateur systemd (rbx-native-update-planning.timer) les exécute chaque minute.
updateplanning2-helper-launchd = Un agent launchd (com.rbx-native-update-planning) les exécute chaque minute.
updateplanning2-helper-task-scheduler = Une tâche du Planificateur de tâches (rbx-native-update-planning) les exécute chaque minute.
updateplanning2-helper-no-home = HOME n’est pas défini

# Overlay styles
updateplanning2-style-hourglass = Bandeau sablier
updateplanning2-style-sash = Écharpe d’angle
updateplanning2-style-badge = Badge rond

# Countdown
updateplanning2-countdown-days = { $d } j { $h } h
updateplanning2-countdown-hours = { $h } h { $m } min
updateplanning2-countdown-minutes = { $m } min { $s } s
updateplanning2-countdown-seconds = { $s } s

# Runner and notifications
updateplanning2-image-missing = l’image de l’étape est introuvable : { $error }
updateplanning2-new-icon-live = { $experience } : la nouvelle icône est en ligne
updateplanning2-timer-icon-live = { $experience } : l’icône « { $label } » est en ligne
updateplanning2-notification-title = Planification des mises à jour

# Update time field
updateplanning2-when-format = Format attendu : AAAA-MM-JJ HH:MM
updateplanning2-when-skipped = Cette heure n’existe pas à cause d’un changement d’heure
updateplanning2-when-passed = Cette heure est déjà passée
