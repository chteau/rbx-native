# Frame chart and timeline
profilerdock-average-one = avg { $total } ms of { $budget } ms, last { $n } frames, arr
profilerdock-average-other = avg { $total } ms of { $budget } ms, last { $n } frames, arr
profilerdock-frame-number = Frame { $number }
profilerdock-scopes-one = { $n } scope
profilerdock-scopes-other = { $n } scopes
# Frame parts and peers
profilerdock-part-script = Script
profilerdock-part-physics = Physics
profilerdock-part-replication = Replication
profilerdock-part-other = Other
profilerdock-part-render = Render
profilerdock-server = Server
profilerdock-client = Client { $number }
# Dock
profilerdock-options = MicroProfiler riggin’
profilerdock-empty = Start Run (local) or Play (local) to profile it: every frame's script, physics, replication an’ render time, the debug.profilebegin scopes scripts open, the ScriptProfiler an’ each peer's Lua memory.
profilerdock-heading-frame = FRAME
profilerdock-heading-scripts = SCRIPT PROFILER, ARR
profilerdock-heading-memory = MEMORY
# Toolbar
profilerdock-hold = Hold fast
profilerdock-resume = Carry on
profilerdock-start = Hoist
profilerdock-stop = Belay
# Memory
profilerdock-heap = { $peer }  LuaHeap { $heap } MB
profilerdock-heap-category = { $peer }  LuaHeap { $heap } MB  ·  category { $category }
profilerdock-process-memory = Editor process { $size } MB, arr
# ScriptProfiler
profilerdock-callgraph = Callgraph
profilerdock-functions = Functions
profilerdock-sampled = { $time } ms sampled, arr
profilerdock-sampling-help = Start samples { $peer }'s scripts { $frequency } times a second; Stop shows where the time went, by frame task (Callgraph) or by function.
