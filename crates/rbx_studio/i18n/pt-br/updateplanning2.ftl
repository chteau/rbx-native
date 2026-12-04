# Background helper
updateplanning2-helper-flatpak = A versão Flatpak não consegue instalar um timer do systemd, então as etapas só são executadas com o editor aberto.
updateplanning2-helper-systemd = Um timer de usuário do systemd (rbx-native-update-planning.timer) as executa a cada minuto.
updateplanning2-helper-launchd = Um agente do launchd (com.rbx-native-update-planning) as executa a cada minuto.
updateplanning2-helper-task-scheduler = Uma tarefa do Agendador de Tarefas (rbx-native-update-planning) as executa a cada minuto.
updateplanning2-helper-no-home = sem HOME

# Overlay styles
updateplanning2-style-hourglass = Faixa com ampulheta
updateplanning2-style-sash = Faixa de canto
updateplanning2-style-badge = Selo redondo

# Countdown
updateplanning2-countdown-days = { $d }d { $h }h
updateplanning2-countdown-hours = { $h }h { $m }m
updateplanning2-countdown-minutes = { $m }m { $s }s
updateplanning2-countdown-seconds = { $s }s

# Runner and notifications
updateplanning2-image-missing = a imagem da etapa está faltando: { $error }
updateplanning2-new-icon-live = { $experience }: o novo ícone está no ar
updateplanning2-timer-icon-live = { $experience }: o ícone { $label } está no ar
updateplanning2-notification-title = Planejamento de atualização

# Update time field
updateplanning2-when-format = Escreva no formato YYYY-MM-DD HH:MM
updateplanning2-when-skipped = Esse horário é pulado por uma mudança no relógio
updateplanning2-when-passed = Esse horário já passou
