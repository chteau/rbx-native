# Load test dock
loadtestdock-options = Opções do teste de carga
loadtestdock-start = Iniciar
loadtestdock-stop = Parar
loadtestdock-bots = Bots { $count }
loadtestdock-ramp-all = Todos juntos
loadtestdock-ramp-step = +{ $step } / { $seconds } s
loadtestdock-remotes = Disparar remotes
loadtestdock-seed = Semente { $seed }
loadtestdock-export = Exportar relatório

# Status line
loadtestdock-status-running-one = Executando · { $live } de { $n } bot · { $time } s · { $behaviours }
loadtestdock-status-running-other = Executando · { $live } de { $n } bots · { $time } s · { $behaviours }
loadtestdock-status-running-many = Executando · { $live } de { $n } de bots · { $time } s · { $behaviours }
loadtestdock-status-starting = Iniciando…
loadtestdock-status-stopped = Parado após { $time } s
loadtestdock-status-idle = Os bots entram em um servidor de Local Run sem interface deste lugar, apenas na memória: nenhum dado real é lido ou gravado.
loadtestdock-verdict-broke-one = 60 Hz caiu com { $n } bot
loadtestdock-verdict-broke-other = 60 Hz caiu com { $n } bots
loadtestdock-verdict-broke-many = 60 Hz caiu com { $n } de bots
loadtestdock-verdict-kept-one = Manteve 60 Hz (até { $n } bot)
loadtestdock-verdict-kept-other = Manteve 60 Hz (até { $n } bots)
loadtestdock-verdict-kept-many = Manteve 60 Hz (até { $n } de bots)
loadtestdock-verdict-kept-so-far-one = 60 Hz mantido até agora (até { $n } bot)
loadtestdock-verdict-kept-so-far-other = 60 Hz mantido até agora (até { $n } bots)
loadtestdock-verdict-kept-so-far-many = 60 Hz mantido até agora (até { $n } de bots)
loadtestdock-warning-cap-one = Mais de { $n } bot: cada um é um cliente completo nesta máquina, que pode ficar lenta.
loadtestdock-warning-cap-other = Mais de { $n } bots: cada um é um cliente completo nesta máquina, que pode ficar lenta.
loadtestdock-warning-cap-many = Mais de { $n } de bots: cada um é um cliente completo nesta máquina, que pode ficar lenta.
loadtestdock-stopped-error = O teste de carga parou: { $error }
loadtestdock-per-bot = Por bot nesta máquina: { $step } ms de passo do cliente, { $heap } MB de heap Luau, { $memory } MB de memória

# Charts
loadtestdock-chart-server = Passo do servidor  { $ms } ms / quadro, pior { $worst } (limite 16.67)
loadtestdock-chart-heartbeat = Heartbeat  { $hz } Hz
loadtestdock-chart-bots = Bots  { $count }
loadtestdock-chart-heap = Heap Luau  { $mb } MB
loadtestdock-chart-instances = Instâncias  { $count }
loadtestdock-chart-physics-one = Partes com física  { $parts } ({ $n } conjunto)
loadtestdock-chart-physics-other = Partes com física  { $parts } ({ $n } conjuntos)
loadtestdock-chart-physics-many = Partes com física  { $parts } ({ $n } de conjuntos)
loadtestdock-chart-datastore = DataStore  { $rate } / min (limite de GetAsync { $budget })
loadtestdock-chart-memorystore = MemoryStore  { $rate } / min (limite { $budget })
loadtestdock-chart-remotes = Remotes  { $incoming } entrada / { $outgoing } saída por s
loadtestdock-chart-remote-data = Dados de remotes  { $incoming } KB entrada / { $outgoing } KB saída por s

# Export
loadtestdock-export-saved = Relatório do teste de carga salvo em { $path } (e .json)
loadtestdock-export-failed = Não foi possível salvar o relatório do teste de carga: { $error }
loadtestdock-export-no-data-dir = nenhum diretório de dados
