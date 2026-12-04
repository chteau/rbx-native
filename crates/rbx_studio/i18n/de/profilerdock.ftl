# Frame chart and timeline
profilerdock-average-one = Ø { $total } ms von { $budget } ms, letzter { $n } Frame
profilerdock-average-other = Ø { $total } ms von { $budget } ms, letzte { $n } Frames
profilerdock-frame-number = Frame { $number }
profilerdock-scopes-one = { $n } Scope
profilerdock-scopes-other = { $n } Scopes
# Frame parts and peers
profilerdock-part-script = Skript
profilerdock-part-physics = Physik
profilerdock-part-replication = Replikation
profilerdock-part-other = Sonstiges
profilerdock-part-render = Rendern
profilerdock-server = Server
profilerdock-client = Client { $number }
# Dock
profilerdock-options = MicroProfiler-Optionen
profilerdock-empty = Starten Sie Ausführen (lokal) oder Spielen (lokal), um zu profilen: Skript-, Physik-, Replikations- und Renderzeit jedes Frames, die von Skripten geöffneten debug.profilebegin-Scopes, den ScriptProfiler und den Lua-Speicher jedes Peers.
profilerdock-heading-frame = FRAME
profilerdock-heading-scripts = SCRIPT PROFILER
profilerdock-heading-memory = SPEICHER
# Toolbar
profilerdock-hold = Halten
profilerdock-resume = Weiter
profilerdock-start = Start
profilerdock-stop = Stopp
# Memory
profilerdock-heap = { $peer }  LuaHeap { $heap } MB
profilerdock-heap-category = { $peer }  LuaHeap { $heap } MB  ·  Kategorie { $category }
profilerdock-process-memory = Editorprozess { $size } MB
# ScriptProfiler
profilerdock-callgraph = Aufrufgraph
profilerdock-functions = Funktionen
profilerdock-sampled = { $time } ms erfasst
profilerdock-sampling-help = „Start“ erfasst die Skripte von { $peer } { $frequency }-mal pro Sekunde; „Stopp“ zeigt, wohin die Zeit floss, nach Frame-Aufgabe (Aufrufgraph) oder nach Funktion.
