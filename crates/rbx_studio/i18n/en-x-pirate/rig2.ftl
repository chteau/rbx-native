# Avatar import › download log
rig2-route-anonymous = Asset downloads: nameless first, then nothin’ (not signed aboard)
rig2-served-anonymous = Asset { $id }: served nameless
rig2-asset-failed = Asset { $id }: { $why }
# Download errors
rig2-download-auth = HTTP 401: Roblox serves this only to a signed-in account. Sign in from Settings › Account
rig2-download-no-access = HTTP { $status }: not for public haulin’, an’ the signed-in account may not read it: Roblox hands out clothin’ an’ items only to accounts that own or made ’em ({ $detail })
rig2-download-forbidden = HTTP { $status }: not for public haulin’, an’ the signed-in account may not read it neither
rig2-download-gone = HTTP 404: scuttled or moderated
rig2-download-rate-limited = HTTP 429: Roblox be rate limitin’ downloads
# Avatar request errors
rig2-empty-this-avatar = this avatar wears no assets, so there be nothin’ to haul aboard (Roblox gives the same empty avatar to ids that don't exist, private avatars and never-dressed accounts)
rig2-empty-user-avatar = user { $user }’s avatar wears no assets, so there be nothin’ to haul aboard (Roblox gives the same empty avatar to ids that don't exist, private avatars and never-dressed accounts)
rig2-user-unknown = No Roblox sailor has the id { $user }
rig2-user-no-avatar = Roblox has no avatar fer user { $user } (HTTP { $status }): the id may not exist, or the account may be banished
rig2-user-rate-limited = Roblox be rate limitin’ avatar requests (HTTP 429). Wait a spell and insert again
rig2-user-rate-limited-retry = Roblox be rate limitin’ avatar requests (HTTP 429), try again in { $seconds }s. Wait a spell and insert again
rig2-user-unreachable = Couldn’t reach Roblox ({ $message }). Check yer connection
rig2-user-unreadable = Roblox sent an avatar fer user { $user } that can’t be read ({ $error }); the account may be banished or private
# What became of worn assets
rig2-asset-note = { $name } (id { $id }, { $kind }): { $why }
rig2-keeps-stock-head = { $error }; the rig keeps its stock noggin and face
rig2-no-step = no step o’ the import took it
rig2-no-place = the rig has no berth fer a { $kind }
rig2-r6-package = an R6 package (CharacterMeshes); the R15 rig takes R15 parts, arr
rig2-no-complete-part = no R15 part in the package carries every rig attachment the stock part has, matey
rig2-no-head-mesh = no head mesh found in the model, arr
rig2-no-animation = no animation in it matches a state o’ the Animate script
rig2-dynamic-head-r15 = a dynamic head be R15-only; the R6 rig keeps its block head
rig2-unreadable-model-error = not a readable model, arr: { $error }
rig2-unreadable-model = unreadable model, arr
rig2-no-clothing = no Shirt, Pants or ShirtGraphic in the model, matey
rig2-clothing-no-texture = the clothin’ has no texture
rig2-clothing-empty-texture = the clothin’ has an empty texture
rig2-no-decal = no Decal in the model, arr
rig2-face-no-texture = the face has no texture, arr
rig2-no-head = the rig has no Head, ye scallywag
rig2-r15-package = an R15 package (parts, not CharacterMeshes); the R6 rig has block parts, arr
rig2-layered-note = the garment be fitted cage to cage, close to Roblox but not its exact deformer: Puffiness, ShrinkFactor and BindOffset ain’t applied, and a body that hides under the cloth in Roblox can still peek through in a few spots
rig2-layered-r15 = layered clothin’ be fitted to the R15 body cage; the R6 rig has none
rig2-no-accessory = no Accessory or Hat in the model, matey
rig2-copy-failed = couldn’t copy it in
rig2-no-handle = it has no Handle, arr
rig2-no-part = the rig has no { $part }, arr
rig2-makeup-r15 = war paint be painted in the R15 head’s UVs; the R6 head be a block
rig2-no-makeup-decal = no Decal with a WrapTextureTransfer in the model, arr
rig2-no-attachment = the rig has no { $attachment } to wear it on, matey
rig2-attachment-no-part = the attachment has no part, arr
