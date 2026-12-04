# Auto-rigger
rig-source = Auto-rig
rig-no-cages = This rig has no body cages, so layered clothing will not fit it: { $reason }
rig-cache-part-failed = caching { $part }: { $error }
rig-cache-upload-failed = caching the upload: { $error }
rig-pick-prompt = Auto-rig a mesh
rig-rigging = Rigging { $name }…
rig-cut-restored = { $error }. The joints went back to the last rig that cut.
rig-no-workspace = The place has no Workspace
rig-rigged-one = Rigged { $name }: 15 parts, { $n } triangle. Adjust the joints, then Publish.
rig-rigged-other = Rigged { $name }: 15 parts, { $n } triangles. Adjust the joints, then Publish.

# Publish
rig-nothing-to-publish = No rig to publish: its parts already use uploaded meshes
rig-publishing = Publishing { $name }…
rig-cut-gone = { $name }'s cut is no longer in the local cache: auto-rig the mesh again
rig-cages-refused = Roblox refused the upload with body cages ({ $error }), so it went without them: layered clothing will not fit this rig
rig-cages-ignored = The upload carried body cages, but Roblox's import made no WrapTarget of them: layered clothing will not fit this rig
rig-published = Published as model { $id }: every part now uses its uploaded mesh
rig-published-partial-one = Published as model { $id }, but only { $n } of 15 parts was found in the upload
rig-published-partial-other = Published as model { $id }, but only { $n } of 15 parts were found in the upload
rig-joint-guarded = { $joint } stops where its limb ends: a joint stays between its neighbours and inside the mesh.

# Model sources
rig-model-read-failed = couldn’t read { $path }: { $error }
rig-model-already-rigged-one = The model is already rigged ({ $n } Bone or Motor6D instance): the auto-rigger takes an unrigged model
rig-model-already-rigged-other = The model is already rigged ({ $n } Bone or Motor6D instances): the auto-rigger takes an unrigged model
rig-model-unions-one = The model holds { $n } union operation, which the auto-rigger can’t read: convert it to a MeshPart first
rig-model-unions-other = The model holds { $n } union operations, which the auto-rigger can’t read: convert them to MeshParts first
rig-model-empty = The model is empty: it holds no parts to rig
rig-model-fetch-failed = Couldn’t fetch the model’s meshes (are you offline?): { $errors }
rig-model-no-geometry = The model has no visible geometry to rig
rig-model-mixed-texture = The model’s parts don’t all share one texture, so the rig comes out without it
rig-model-mixed-surface = The model’s parts don’t all share one SurfaceAppearance, so the rig comes out without it
rig-model-mixed-colour = The model’s parts don’t all share one colour, so the rig comes out without it
