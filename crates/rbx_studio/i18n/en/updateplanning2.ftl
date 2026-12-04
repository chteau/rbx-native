# Background helper
updateplanning2-helper-flatpak = The Flatpak build can't install a systemd timer, so the steps run only while the editor is open.
updateplanning2-helper-systemd = A systemd user timer (rbx-native-update-planning.timer) runs them every minute.
updateplanning2-helper-launchd = A launchd agent (com.rbx-native-update-planning) runs them every minute.
updateplanning2-helper-task-scheduler = A Task Scheduler task (rbx-native-update-planning) runs them every minute.
updateplanning2-helper-no-home = no HOME

# Overlay styles
updateplanning2-style-hourglass = Hourglass band
updateplanning2-style-sash = Corner sash
updateplanning2-style-badge = Round badge

# Countdown
updateplanning2-countdown-days = { $d }d { $h }h
updateplanning2-countdown-hours = { $h }h { $m }m
updateplanning2-countdown-minutes = { $m }m { $s }s
updateplanning2-countdown-seconds = { $s }s

# Runner and notifications
updateplanning2-image-missing = the step's image is missing: { $error }
updateplanning2-new-icon-live = { $experience }: the new icon is live
updateplanning2-timer-icon-live = { $experience }: the { $label } icon is live
updateplanning2-notification-title = Update planning

# Update time field
updateplanning2-when-format = Write it as YYYY-MM-DD HH:MM
updateplanning2-when-skipped = That time is skipped by a clock change
updateplanning2-when-passed = That time has already passed
