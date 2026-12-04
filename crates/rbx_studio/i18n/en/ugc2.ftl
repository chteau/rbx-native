# Accessory checks Studio makes on a Handle
ugc2-scale-note-marked = Checked for { $scale } bodies, not { $picked }: its Handle’s AvatarPartScaleType says { $value }, and that is what Roblox sizes it by. Add a StringValue named AvatarPartScaleType under the Handle set to { $wanted } to size it for { $picked } bodies.
ugc2-scale-note-unmarked = Checked for { $scale } bodies, not { $picked }: its Handle has no AvatarPartScaleType value, and that is what Roblox sizes it by. Add a StringValue named AvatarPartScaleType under the Handle set to { $wanted } to size it for { $picked } bodies.
ugc2-missing-texture = The Handle has an empty TextureID and no SurfaceAppearance. Set a TextureID or add a SurfaceAppearance; Roblox refuses the item without one.

# Face Preview
ugc2-face-title = Face Preview
ugc2-face-select = Select a dynamic head, then press Use Selection.
ugc2-face-mesh-failed = The head’s mesh could not be loaded.
ugc2-face-detail-one = { $n } FACS pose · { $found } of 3 landmarks on the face
ugc2-face-detail-other = { $n } FACS poses · { $found } of 3 landmarks on the face
ugc2-face-reading = Reading the head…
ugc2-face-no-head = No head
ugc2-face-read-failed = Could not read the head
ugc2-face-landmarks = Landmarks
ugc2-face-use-selection = Use Selection
ugc2-face-left-blink = Left Blink
ugc2-face-right-blink = Right Blink
ugc2-face-mouth-open = Mouth Open
ugc2-face-happy = Happy
ugc2-face-sad = Sad
ugc2-face-neutral = Neutral
ugc2-face-expressions = EXPRESSIONS · THE 5 VALIDATION TESTS
ugc2-face-sliders-empty = The FACS sliders show up once a dynamic head is loaded.
ugc2-face-not-in-head = Not in this head
ugc2-face-region-brows = Brows
ugc2-face-region-eyes = Eyes
ugc2-face-region-jaw = Jaw
ugc2-face-region-mouth = Mouth
ugc2-face-region-tongue = Tongue
ugc2-face-passes = Passes the dynamic head checks
ugc2-face-checks = Dynamic head checks: { $summary }
ugc2-face-nothing = Nothing to check yet
ugc2-face-open-check = Open in Check Item

# Accessory Fitting Tool
ugc2-fit-title = Accessory Fitting Tool
ugc2-cage-inner = Inner
ugc2-cage-outer = Outer
ugc2-cage-no-mesh = { $name } has no uploaded or local mesh to make cages around
ugc2-cage-no-template = The Mannequin has no { $part } cage
ugc2-cage-no-part = The test body has no { $part }
ugc2-cage-cache-failed = caching { $file }: { $error }
ugc2-region-head = Head
ugc2-region-torso = Torso
ugc2-region-left-arm = Left Arm
ugc2-region-right-arm = Right Arm
ugc2-region-left-leg = Left Leg
ugc2-region-right-leg = Right Leg
ugc2-export-no-cache = No cache folder to write the upload into
ugc2-export-no-workspace = The place has no Workspace
ugc2-export-gone = { $name } is no longer in the place
ugc2-export-no-mesh = { $name }'s handle has no mesh to upload
ugc2-file-no-mesh = The file holds no mesh
ugc2-file-cache-failed = caching the mesh: { $error }
ugc2-file-prompt = Fit
