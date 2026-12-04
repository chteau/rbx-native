# Background helper
updateplanning2-helper-flatpak = The Flatpak build can't install a systemd timer, so the steps run only while the editor be open.
updateplanning2-helper-systemd = A systemd user timer (rbx-native-update-planning.timer) runs ’em every minute.
updateplanning2-helper-launchd = A launchd agent (com.rbx-native-update-planning) runs ’em every minute.
updateplanning2-helper-task-scheduler = A Task Scheduler task (rbx-native-update-planning) runs ’em every minute.
updateplanning2-helper-no-home = nary a HOME

# Overlay styles
updateplanning2-style-hourglass = Hourglass band, arr
updateplanning2-style-sash = Corner sash, arr
updateplanning2-style-badge = Round badge, arr

# Countdown
updateplanning2-countdown-days = { $d }d { $h }h
updateplanning2-countdown-hours = { $h }h { $m }m
updateplanning2-countdown-minutes = { $m }m { $s }s
updateplanning2-countdown-seconds = { $s }s

# Runner and notifications
updateplanning2-image-missing = the step's image be missin’: { $error }
updateplanning2-new-icon-live = { $experience }: the new icon be live
updateplanning2-timer-icon-live = { $experience }: the { $label } icon be live
updateplanning2-notification-title = Update plottin’

# Update time field
updateplanning2-when-format = Scrawl it as YYYY-MM-DD HH:MM
updateplanning2-when-skipped = That time be skipped by a clock change
updateplanning2-when-passed = That time has already sailed by
