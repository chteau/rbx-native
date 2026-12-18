# Avatar import › download log
rig2-route-anonymous = Asset downloads: anonymous first, then nothing (not signed in)
rig2-served-anonymous = Asset { $id }: served anonymously
rig2-asset-failed = Asset { $id }: { $why }
# Download errors
rig2-download-auth = HTTP 401: Roblox serves this only to a signed-in account. Sign in from Settings › Account
rig2-download-no-access = HTTP { $status }: not publicly downloadable, and the signed-in account may not read it: Roblox releases clothing and items only to accounts that own or created them ({ $detail })
rig2-download-forbidden = HTTP { $status }: not publicly downloadable, and the signed-in account may not read it either
rig2-download-gone = HTTP 404: deleted or moderated
rig2-download-rate-limited = HTTP 429: Roblox is rate limiting downloads
# Avatar request errors
rig2-empty-this-avatar = this avatar wears no assets, so there is nothing to import (Roblox gives the same empty avatar to ids that don't exist, private avatars and never-dressed accounts)
rig2-empty-user-avatar = user { $user }’s avatar wears no assets, so there is nothing to import (Roblox gives the same empty avatar to ids that don't exist, private avatars and never-dressed accounts)
rig2-user-unknown = No Roblox user has the id { $user }
rig2-user-no-avatar = Roblox has no avatar for user { $user } (HTTP { $status }): the id may not exist, or the account may be banned
rig2-user-rate-limited = Roblox is rate limiting avatar requests (HTTP 429). Wait a moment and insert again
rig2-user-rate-limited-retry = Roblox is rate limiting avatar requests (HTTP 429), retry in { $seconds }s. Wait a moment and insert again
rig2-user-unreachable = Couldn’t reach Roblox ({ $message }). Check your connection
rig2-user-unreadable = Roblox sent an avatar for user { $user } that can’t be read ({ $error }); the account may be banned or private
# What became of worn assets
rig2-asset-note = { $name } (id { $id }, { $kind }): { $why }
rig2-keeps-stock-head = { $error }; the rig keeps its stock head and face
rig2-no-step = no step of the import took it
rig2-no-place = the rig has no place for a { $kind }
rig2-r6-package = an R6 package (CharacterMeshes); the R15 rig takes R15 parts
rig2-no-complete-part = no R15 part in the package carries every rig attachment the stock part has
rig2-no-head-mesh = no head mesh found in the model
rig2-no-animation = no animation in it matches a state of the Animate script
rig2-dynamic-head-r15 = a dynamic head is R15-only; the R6 rig keeps its block head
rig2-unreadable-model-error = not a readable model: { $error }
rig2-unreadable-model = unreadable model
rig2-no-clothing = no Shirt, Pants or ShirtGraphic in the model
rig2-clothing-no-texture = the clothing has no texture
rig2-clothing-empty-texture = the clothing has an empty texture
rig2-no-decal = no Decal in the model
rig2-face-no-texture = the face has no texture
rig2-no-head = the rig has no Head
rig2-r15-package = an R15 package (parts, not CharacterMeshes); the R6 rig has block parts
rig2-layered-note = the garment is fitted cage to cage, close to Roblox but not its exact deformer: Puffiness, ShrinkFactor and BindOffset are not applied, and a body that hides under the cloth in Roblox can still show through in a few spots
rig2-layered-r15 = layered clothing is fitted to the R15 body cage; the R6 rig has none
rig2-no-accessory = no Accessory or Hat in the model
rig2-copy-failed = could not copy it in
rig2-no-handle = it has no Handle
rig2-no-part = the rig has no { $part }
rig2-makeup-r15 = makeup is painted in the R15 head’s UVs; the R6 head is a block
rig2-no-makeup-decal = no Decal with a WrapTextureTransfer in the model
rig2-no-attachment = the rig has no { $attachment } to wear it on
rig2-attachment-no-part = the attachment has no part
