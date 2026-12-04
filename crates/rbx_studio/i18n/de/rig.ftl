# Auto-Rigger
rig-source = Auto-Rig
rig-no-cages = Dieses Rig hat keine Körper-Cages, daher passt Layered Clothing nicht darauf: { $reason }
rig-cache-part-failed = Zwischenspeichern von { $part }: { $error }
rig-cache-upload-failed = Zwischenspeichern des Uploads: { $error }
rig-pick-prompt = Mesh automatisch riggen
rig-rigging = { $name } wird geriggt…
rig-cut-restored = { $error }. Die Gelenke wurden auf das letzte Rig zurückgesetzt, das sich schneiden ließ.
rig-no-workspace = Der Ort hat keinen Workspace
rig-rigged-one = { $name } geriggt: 15 Teile, { $n } Dreieck. Passen Sie die Gelenke an und veröffentlichen Sie dann.
rig-rigged-other = { $name } geriggt: 15 Teile, { $n } Dreiecke. Passen Sie die Gelenke an und veröffentlichen Sie dann.

# Veröffentlichen
rig-nothing-to-publish = Kein Rig zu veröffentlichen: seine Teile verwenden bereits hochgeladene Meshes
rig-publishing = { $name } wird veröffentlicht…
rig-cut-gone = Der Schnitt von { $name } ist nicht mehr im lokalen Cache: Riggen Sie das Mesh erneut automatisch
rig-cages-refused = Roblox hat den Upload mit Körper-Cages abgelehnt ({ $error }), daher erfolgte er ohne sie: Layered Clothing passt nicht auf dieses Rig
rig-cages-ignored = Der Upload enthielt Körper-Cages, aber der Import von Roblox hat daraus kein WrapTarget erstellt: Layered Clothing passt nicht auf dieses Rig
rig-published = Als Modell { $id } veröffentlicht: jedes Teil verwendet nun sein hochgeladenes Mesh
rig-published-partial-one = Als Modell { $id } veröffentlicht, aber nur { $n } von 15 Teilen wurde im Upload gefunden
rig-published-partial-other = Als Modell { $id } veröffentlicht, aber nur { $n } von 15 Teilen wurden im Upload gefunden
rig-joint-guarded = { $joint } stoppt am Ende seines Glieds: ein Gelenk bleibt zwischen seinen Nachbarn und innerhalb des Meshes.

# Modellquellen
rig-model-read-failed = { $path } konnte nicht gelesen werden: { $error }
rig-model-already-rigged-one = Das Modell ist bereits geriggt ({ $n } Bone- oder Motor6D-Instanz): Der Auto-Rigger benötigt ein ungeriggtes Modell
rig-model-already-rigged-other = Das Modell ist bereits geriggt ({ $n } Bone- oder Motor6D-Instanzen): Der Auto-Rigger benötigt ein ungeriggtes Modell
rig-model-unions-one = Das Modell enthält { $n } Union-Operation, die der Auto-Rigger nicht lesen kann: Wandeln Sie sie zuerst in einen MeshPart um
rig-model-unions-other = Das Modell enthält { $n } Union-Operationen, die der Auto-Rigger nicht lesen kann: Wandeln Sie sie zuerst in MeshParts um
rig-model-empty = Das Modell ist leer: Es enthält keine Teile zum Riggen
rig-model-fetch-failed = Die Meshes des Modells konnten nicht abgerufen werden (sind Sie offline?): { $errors }
rig-model-no-geometry = Das Modell hat keine sichtbare Geometrie zum Riggen
rig-model-mixed-texture = Die Teile des Modells teilen nicht alle eine Textur, daher entsteht das Rig ohne sie
rig-model-mixed-surface = Die Teile des Modells teilen nicht alle ein SurfaceAppearance, daher entsteht das Rig ohne es
rig-model-mixed-colour = Die Teile des Modells teilen nicht alle eine Farbe, daher entsteht das Rig ohne sie
