# Auto-rigger
rig-source = Auto-rig
rig-no-cages = Este rig no tiene jaulas de cuerpo, así que la ropa en capas no le quedará: { $reason }
rig-cache-part-failed = al guardar en caché { $part }: { $error }
rig-cache-upload-failed = al guardar en caché la subida: { $error }
rig-pick-prompt = Auto-rig de una malla
rig-rigging = Creando el rig de { $name }…
rig-cut-restored = { $error }. Las articulaciones volvieron al último rig que se pudo cortar.
rig-no-workspace = El lugar no tiene Workspace
rig-rigged-one = Rig de { $name } creado: 15 piezas, { $n } triángulo. Ajusta las articulaciones y luego usa Publicar.
rig-rigged-other = Rig de { $name } creado: 15 piezas, { $n } triángulos. Ajusta las articulaciones y luego usa Publicar.
rig-rigged-many = Rig de { $name } creado: 15 piezas, { $n } de triángulos. Ajusta las articulaciones y luego usa Publicar.

# Publish
rig-nothing-to-publish = No hay rig que publicar: sus piezas ya usan mallas subidas
rig-publishing = Publicando { $name }…
rig-cut-gone = El corte de { $name } ya no está en la caché local: vuelve a hacer el auto-rig de la malla
rig-cages-refused = Roblox rechazó la subida con jaulas de cuerpo ({ $error }), así que se subió sin ellas: la ropa en capas no le quedará a este rig
rig-cages-ignored = La subida llevaba jaulas de cuerpo, pero la importación de Roblox no creó ningún WrapTarget con ellas: la ropa en capas no le quedará a este rig
rig-published = Publicado como modelo { $id }: cada pieza usa ahora su malla subida
rig-published-partial-one = Publicado como modelo { $id }, pero solo se encontró { $n } de 15 piezas en la subida
rig-published-partial-other = Publicado como modelo { $id }, pero solo se encontraron { $n } de 15 piezas en la subida
rig-published-partial-many = Publicado como modelo { $id }, pero solo se encontraron { $n } de 15 piezas en la subida
rig-joint-guarded = { $joint } se detiene donde termina su extremidad: una articulación se queda entre sus vecinas y dentro de la malla.

# Model sources
rig-model-read-failed = no se pudo leer { $path }: { $error }
rig-model-already-rigged-one = El modelo ya tiene rig ({ $n } instancia Bone o Motor6D): el auto-rig requiere un modelo sin rig
rig-model-already-rigged-other = El modelo ya tiene rig ({ $n } instancias Bone o Motor6D): el auto-rig requiere un modelo sin rig
rig-model-already-rigged-many = El modelo ya tiene rig ({ $n } de instancias Bone o Motor6D): el auto-rig requiere un modelo sin rig
rig-model-unions-one = El modelo contiene { $n } operación de unión, que el auto-rig no puede leer: primero conviértela en MeshPart
rig-model-unions-other = El modelo contiene { $n } operaciones de unión, que el auto-rig no puede leer: primero conviértelas en MeshParts
rig-model-unions-many = El modelo contiene { $n } de operaciones de unión, que el auto-rig no puede leer: primero conviértelas en MeshParts
rig-model-empty = El modelo está vacío: no contiene piezas para el rig
rig-model-fetch-failed = No se pudieron obtener las mallas del modelo (¿no tienes conexión?): { $errors }
rig-model-no-geometry = El modelo no tiene geometría visible para el rig
rig-model-mixed-texture = No todas las piezas del modelo comparten una textura, así que el rig se genera sin ella
rig-model-mixed-surface = No todas las piezas del modelo comparten un SurfaceAppearance, así que el rig se genera sin él
rig-model-mixed-colour = No todas las piezas del modelo comparten un color, así que el rig se genera sin él

