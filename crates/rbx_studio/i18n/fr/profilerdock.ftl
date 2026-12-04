# Frame chart and timeline
profilerdock-average-one = moy. { $total } ms sur { $budget } ms, dernière { $n } image
profilerdock-average-other = moy. { $total } ms sur { $budget } ms, { $n } dernières images
profilerdock-frame-number = Image { $number }
profilerdock-scopes-one = { $n } portée
profilerdock-scopes-other = { $n } portées
# Frame parts and peers
profilerdock-part-script = Script
profilerdock-part-physics = Physique
profilerdock-part-replication = Réplication
profilerdock-part-other = Autre
profilerdock-part-render = Rendu
profilerdock-server = Serveur
profilerdock-client = Client { $number }
# Dock
profilerdock-options = Options du MicroProfiler
profilerdock-empty = Lancez Exécuter (local) ou Jouer (local) pour profiler : le temps de script, de physique, de réplication et de rendu de chaque image, les portées debug.profilebegin ouvertes par les scripts, le ScriptProfiler et la mémoire Lua de chaque pair.
profilerdock-heading-frame = IMAGE
profilerdock-heading-scripts = PROFILEUR DE SCRIPTS
profilerdock-heading-memory = MÉMOIRE
# Toolbar
profilerdock-hold = Figer
profilerdock-resume = Reprendre
profilerdock-start = Démarrer
profilerdock-stop = Arrêter
# Memory
profilerdock-heap = { $peer }  LuaHeap { $heap } Mo
profilerdock-heap-category = { $peer }  LuaHeap { $heap } Mo  ·  catégorie { $category }
profilerdock-process-memory = Processus de l’éditeur : { $size } Mo
# ScriptProfiler
profilerdock-callgraph = Graphe d’appels
profilerdock-functions = Fonctions
profilerdock-sampled = { $time } ms échantillonnées
profilerdock-sampling-help = Démarrer échantillonne les scripts ({ $peer }) { $frequency } fois par seconde ; Arrêter montre où est passé le temps, par tâche d’image (Graphe d’appels) ou par fonction.
