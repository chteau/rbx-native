# Settings › Beta features: one name and description per feature
beta-coedit-name = Live co-editin’
beta-coedit-describe = Shares edits live with yer mates in the place's Team Presence room (hosted relay only). Edits from afar be undo steps of their own; script edits made at once be merged, with conflicts kept side by side.
beta-update-planning-name = Update plottin’
beta-update-planning-describe = Countdown icons on autopilot: timers over the current icon, uploaded fer review early, swapped in at their time by the editor or a background helper the OS runs while the PC be on. Not yet tried against Roblox: the icon swap needs the key's legacy-universe:manage permission.
beta-luau-exports-name = Luau Exports an’ Cyclic Requires
beta-luau-exports-describe = export local, export const and export function in a ModuleScript, like Studio's beta of the same name: the module returns a table of what it exports, and two modules that export can require each other. Mixin’ export with a top-level return be a compile error there too.
beta-orthographic-name = Orthographic Spyglass
beta-orthographic-describe = The 3D view follows the place camera's ProjectionType, OrthographicSize and OrthographicMode, like Studio's beta of the same name: set workspace.CurrentCamera.ProjectionType to Orthographic and the view goes flat at that size, and zoomin’ writes the size back.
beta-camera-controls-name = New Studio Camera Helm
beta-camera-controls-describe = The edit camera flies like Studio's beta of the same name: Adaptive, FPS and Orbit modes under the View Selector, fly speed that follows the focus distance, wheel zoom towards the cursor, Alt + right drag to dolly, and Focus that glides in and frames yer selection at 70% of the view.
beta-draggers-name = Next-Gen Draggers
beta-draggers-describe = Move and Rotate handles in the look of Studio's beta of the same name: its colours, smaller and thinner handles, positive arrows only with a square to drag along each plane, and rings drawn on their near half inside a white view ring, with a trackball inside 'em fer a free turn.
beta-ui-blur-name = UIBlur, Arr
beta-ui-blur-describe = Lists UIBlur in the Explorer's insert picker an' the UI Editor's +, an' paints it like Studio's beta o' the same name: whatever be behind the parent frame on yer screen, the 3D view too, smeared Light, Medium or Heavy, tinted by Color an' faded by Transparency, in the frame's own UICorner shape. No more'n 10 blurs coverin' 1.5 screens be drawn at once, topmost first. Off, a UIBlur paints naught, same as Studio.
beta-ugc-visual-name = Spyin’ UGC Validation
beta-ugc-visual-describe = Click a findin’ in Check Avatar Item and the 3D view draws where it foundered on the item, in Studio's colours: open edges of a mesh that ain't watertight, and the vertices of a cage whose UVs strayed off the template. Other checks have no spot to point at and draw nothin’, as in Studio.
beta-alpha-mode-name = MaterialVariant Alpha Mode, Arr
beta-alpha-mode-describe = Lists AlphaMode on a MaterialVariant and draws each mode the way Studio's beta of the same name does: Overlay shows the part colour where the colour map be clear, TintMask tints only where it be opaque, and Transparency cuts the surface out below half alpha. Off, the alpha be ignored, as in Studio, but the property still saves.
beta-particle-layers-name = ParticleEmitter Detail & Warp Effects, Arr
beta-particle-layers-describe = Shows th' detail, warp an' AlphaErosion riggin' on ParticleEmitter an' ParticleEmitter2D, an' paints 'em like Studio's beta o' the same name: a second scrollin' picture over each speck, a warp field bendin' both pictures, an' a dissolve o'er th' speck's life. Off, they be ignored, same as Studio, but they still be saved.
beta-video-uploads-name = Video Uploads, Arr
beta-video-uploads-describe = Import takes .mp4 and .mov, like Studio's beta of the same name: Roblox's limits (5 minutes, 4096x2160, 3.75 GB) be checked first, the 2,000 Robux price be asked before anythin’ goes up, and the video lands as a VideoFrame. Roblox takes videos only from 13+ ID-verified accounts.
beta-auto-reimport-name = Auto-Reimport
beta-auto-reimport-describe = Reimport fer imported 3D models, like Studio's beta of the same name: the Explorer's menu can reimport a model from its file, pick the file, and turn on Auto-Reimport, which reimports whenever the file be saved, fer this session. Each reimport uploads the file again, so the meshes get new asset ids.
beta-solid-meshes-name = Solid Modelin’ On Meshes
beta-solid-meshes-describe = Union, Intersect and Negate take MeshParts, like Studio's beta of the same name: a mesh carves as its own triangles, and one that ain't closed be refused in Studio's words. Studio makes a MeshPart that saves only as a box and can't be separated; this makes a union, so the shape saves and Separate gives ye the MeshPart back. Off, a MeshPart carves as its box.
beta-if-local-name = If Local/Const Bindings, Arr
beta-if-local-describe = if local, if const and while local/while const, like Studio's beta of the same name: a binding scoped to the block that runs only when its value be truthy. One name and one value fer now, as in Studio. Script Analysis knows the syntax too.
beta-sample-name = Sample trinket
beta-sample-describe = Gates nothin’. Listed only when RBX_STUDIO_BETA_SAMPLE be set, to try the page.

# Errors
beta-error-no-config-dir = no config directory fer beta.json, arr
