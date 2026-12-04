# Panel de prueba de carga
loadtestdock-options = Opciones de la prueba de carga
loadtestdock-start = Iniciar
loadtestdock-stop = Detener
loadtestdock-bots = Bots { $count }
loadtestdock-ramp-all = Todos a la vez
loadtestdock-ramp-step = +{ $step } / { $seconds } s
loadtestdock-remotes = Disparar remotos
loadtestdock-seed = Semilla { $seed }
loadtestdock-export = Exportar informe

# Línea de estado
loadtestdock-status-running-one = En ejecución · { $live } de { $n } bot · { $time } s · { $behaviours }
loadtestdock-status-running-other = En ejecución · { $live } de { $n } bots · { $time } s · { $behaviours }
loadtestdock-status-running-many = En ejecución · { $live } de { $n } de bots · { $time } s · { $behaviours }
loadtestdock-status-starting = Iniciando…
loadtestdock-status-stopped = Detenida tras { $time } s
loadtestdock-status-idle = Los bots se unen a un servidor de Local Run sin interfaz de este lugar, solo en memoria: no se leen ni escriben datos reales.
loadtestdock-verdict-broke-one = Rompió 60 Hz con { $n } bot
loadtestdock-verdict-broke-other = Rompió 60 Hz con { $n } bots
loadtestdock-verdict-broke-many = Rompió 60 Hz con { $n } de bots
loadtestdock-verdict-kept-one = Mantuvo 60 Hz (hasta { $n } bot)
loadtestdock-verdict-kept-other = Mantuvo 60 Hz (hasta { $n } bots)
loadtestdock-verdict-kept-many = Mantuvo 60 Hz (hasta { $n } de bots)
loadtestdock-verdict-kept-so-far-one = Mantiene 60 Hz por ahora (hasta { $n } bot)
loadtestdock-verdict-kept-so-far-other = Mantiene 60 Hz por ahora (hasta { $n } bots)
loadtestdock-verdict-kept-so-far-many = Mantiene 60 Hz por ahora (hasta { $n } de bots)
loadtestdock-warning-cap-one = Más de { $n } bot: cada uno es un cliente completo en este equipo, que puede volverse lento.
loadtestdock-warning-cap-other = Más de { $n } bots: cada uno es un cliente completo en este equipo, que puede volverse lento.
loadtestdock-warning-cap-many = Más de { $n } de bots: cada uno es un cliente completo en este equipo, que puede volverse lento.
loadtestdock-stopped-error = La prueba de carga se detuvo: { $error }
loadtestdock-per-bot = Por bot en este equipo: { $step } ms por paso de cliente, { $heap } MB de heap de Luau, { $memory } MB de memoria

# Gráficos
loadtestdock-chart-server = Paso del servidor  { $ms } ms / fotograma, peor { $worst } (límite 16.67)
loadtestdock-chart-heartbeat = Heartbeat  { $hz } Hz
loadtestdock-chart-bots = Bots  { $count }
loadtestdock-chart-heap = Heap de Luau  { $mb } MB
loadtestdock-chart-instances = Instancias  { $count }
loadtestdock-chart-physics-one = Piezas físicas  { $parts } ({ $n } ensamblaje)
loadtestdock-chart-physics-other = Piezas físicas  { $parts } ({ $n } ensamblajes)
loadtestdock-chart-physics-many = Piezas físicas  { $parts } ({ $n } de ensamblajes)
loadtestdock-chart-datastore = DataStore  { $rate } / min (límite de GetAsync { $budget })
loadtestdock-chart-memorystore = MemoryStore  { $rate } / min (límite { $budget })
loadtestdock-chart-remotes = Remotos  { $incoming } entrantes / { $outgoing } salientes por s
loadtestdock-chart-remote-data = Datos remotos  { $incoming } KB entrantes / { $outgoing } KB salientes por s

# Exportación
loadtestdock-export-saved = Informe de la prueba de carga guardado en { $path } (y .json)
loadtestdock-export-failed = No se pudo guardar el informe de la prueba de carga: { $error }
loadtestdock-export-no-data-dir = no hay directorio de datos
