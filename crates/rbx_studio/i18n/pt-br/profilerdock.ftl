# Frame chart and timeline
profilerdock-average-one = méd. { $total } ms de { $budget } ms, último { $n } quadro
profilerdock-average-other = méd. { $total } ms de { $budget } ms, últimos { $n } quadros
profilerdock-average-many = méd. { $total } ms de { $budget } ms, últimos { $n } de quadros
profilerdock-frame-number = Quadro { $number }
profilerdock-scopes-one = { $n } escopo
profilerdock-scopes-other = { $n } escopos
profilerdock-scopes-many = { $n } de escopos
# Frame parts and peers
profilerdock-part-script = Script
profilerdock-part-physics = Física
profilerdock-part-replication = Replicação
profilerdock-part-other = Outros
profilerdock-part-render = Renderização
profilerdock-server = Servidor
profilerdock-client = Cliente { $number }
# Dock
profilerdock-options = Opções do MicroProfiler
profilerdock-empty = Inicie Executar (local) ou Jogar (local) para analisar: o tempo de script, física, replicação e renderização de cada quadro, os escopos debug.profilebegin abertos pelos scripts, o ScriptProfiler e a memória Lua de cada par.
profilerdock-heading-frame = QUADRO
profilerdock-heading-scripts = SCRIPT PROFILER
profilerdock-heading-memory = MEMÓRIA
# Toolbar
profilerdock-hold = Congelar
profilerdock-resume = Retomar
profilerdock-start = Iniciar
profilerdock-stop = Parar
# Memory
profilerdock-heap = { $peer }  LuaHeap { $heap } MB
profilerdock-heap-category = { $peer }  LuaHeap { $heap } MB  ·  categoria { $category }
profilerdock-process-memory = Processo do editor { $size } MB
# ScriptProfiler
profilerdock-callgraph = Callgraph
profilerdock-functions = Funções
profilerdock-sampled = { $time } ms amostrados
profilerdock-sampling-help = Iniciar coleta amostras dos scripts de { $peer } { $frequency } vezes por segundo; Parar mostra onde o tempo foi gasto, por tarefa do quadro (Callgraph) ou por função.
