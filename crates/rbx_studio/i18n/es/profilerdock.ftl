# Frame chart and timeline
profilerdock-average-one = prom. { $total } ms de { $budget } ms, último { $n } fotograma
profilerdock-average-other = prom. { $total } ms de { $budget } ms, últimos { $n } fotogramas
profilerdock-average-many = prom. { $total } ms de { $budget } ms, últimos { $n } de fotogramas
profilerdock-frame-number = Fotograma { $number }
profilerdock-scopes-one = { $n } ámbito
profilerdock-scopes-other = { $n } ámbitos
profilerdock-scopes-many = { $n } de ámbitos
# Frame parts and peers
profilerdock-part-script = Script
profilerdock-part-physics = Física
profilerdock-part-replication = Replicación
profilerdock-part-other = Otros
profilerdock-part-render = Renderizado
profilerdock-server = Servidor
profilerdock-client = Cliente { $number }
# Dock
profilerdock-options = Opciones de MicroProfiler
profilerdock-empty = Inicia Ejecutar (local) o Jugar (local) para perfilarlo: el tiempo de script, física, replicación y renderizado de cada fotograma, los ámbitos debug.profilebegin que abren los scripts, el ScriptProfiler y la memoria Lua de cada par.
profilerdock-heading-frame = FOTOGRAMA
profilerdock-heading-scripts = SCRIPT PROFILER
profilerdock-heading-memory = MEMORIA
# Toolbar
profilerdock-hold = Retener
profilerdock-resume = Reanudar
profilerdock-start = Iniciar
profilerdock-stop = Detener
# Memory
profilerdock-heap = { $peer }  LuaHeap { $heap } MB
profilerdock-heap-category = { $peer }  LuaHeap { $heap } MB  ·  categoría { $category }
profilerdock-process-memory = Proceso del editor { $size } MB
# ScriptProfiler
profilerdock-callgraph = Llamadas
profilerdock-functions = Funciones
profilerdock-sampled = { $time } ms muestreados
profilerdock-sampling-help = Iniciar toma muestras de los scripts de { $peer } { $frequency } veces por segundo; Detener muestra en qué se fue el tiempo, por tarea de fotograma (Llamadas) o por función.
