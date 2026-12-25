# Settings › Beta features: one name and description per feature
beta-coedit-name = Live co-editing
beta-coedit-describe = Shares edits live with others in the place's Team Presence room (hosted relay only). Remote edits are undo steps of their own; concurrent script edits are merged, with conflicts kept side by side.
beta-update-planning-name = Update planning
beta-update-planning-describe = Countdown icons on autopilot: timers over the current icon, uploaded for review early, swapped in at their time by the editor or a background helper the OS runs while the PC is on. Not yet tried against Roblox: the icon swap needs the key's legacy-universe:manage permission.
beta-luau-exports-name = Luau Exports and Cyclic Requires
beta-luau-exports-describe = export local, export const and export function in a ModuleScript, like Studio's beta of the same name: the module returns a table of what it exports, and two modules that export can require each other. Mixing export with a top-level return is a compile error there too.
beta-orthographic-name = Orthographic Camera
beta-orthographic-describe = The 3D view follows the place camera's ProjectionType, OrthographicSize and OrthographicMode, like Studio's beta of the same name: set workspace.CurrentCamera.ProjectionType to Orthographic and the view goes flat at that size, and zooming writes the size back.
beta-camera-controls-name = New Studio Camera Controls
beta-camera-controls-describe = The edit camera flies like Studio's beta of the same name: Adaptive, FPS and Orbit modes under the View Selector, fly speed that follows the focus distance, wheel zoom towards the cursor, Alt + right drag to dolly, and Focus that glides in and frames the selection at 70% of the view.
beta-draggers-name = Next-Gen Draggers
beta-draggers-describe = Move and Rotate handles in the look of Studio's beta of the same name: its colours, smaller and thinner handles, positive arrows only with a square to drag along each plane, and rings drawn on their near half inside a white view ring, with a trackball inside them for a free turn.
beta-ui-blur-name = UIBlur
beta-ui-blur-describe = Lists UIBlur in the Explorer's insert picker and the UI Editor's +, and draws it like Studio's beta of the same name: whatever is behind the parent frame on screen, the 3D view included, blurred at Light, Medium or Heavy, tinted by Color and faded by Transparency, in the frame's own UICorner shape. At most 10 blurs covering 1.5 screens draw at once, the topmost first. Off, a UIBlur draws nothing, as in Studio.
beta-ugc-visual-name = Visualizing UGC Validation
beta-ugc-visual-describe = Click a finding in Check Avatar Item and the 3D view draws where it failed on the item, in Studio's colours: open edges of a mesh that isn't watertight, and the vertices of a cage whose UVs moved off the template. Other checks have no spot to point at and draw nothing, as in Studio.
beta-alpha-mode-name = MaterialVariant Alpha Mode
beta-alpha-mode-describe = Lists AlphaMode on a MaterialVariant and draws each mode the way Studio's beta of the same name does: Overlay shows the part colour where the colour map is clear, TintMask tints only where it is opaque, and Transparency cuts the surface out below half alpha. Off, the alpha is ignored, as in Studio, but the property still saves.
beta-particle-layers-name = ParticleEmitter Detail & Warp Effects
beta-particle-layers-describe = Lists the detail, warp and AlphaErosion properties on ParticleEmitter and ParticleEmitter2D, and draws them the way Studio's beta of the same name does: a second scrolling image over each particle, a warp field bending both images, and a dissolve over the particle's life. Off, they're ignored, as in Studio, but they still save.
beta-video-uploads-name = Video Uploads
beta-video-uploads-describe = Import takes .mp4 and .mov, like Studio's beta of the same name: Roblox's limits (5 minutes, 4096x2160, 3.75 GB) are checked first, the 2,000 Robux price is asked before anything goes up, and the video lands as a VideoFrame. Roblox takes videos only from 13+ ID-verified accounts.
beta-auto-reimport-name = Auto-Reimport
beta-auto-reimport-describe = Reimport for imported 3D models, like Studio's beta of the same name: the Explorer's menu can reimport a model from its file, pick the file, and turn on Auto-Reimport, which reimports whenever the file is saved, for this session. Each reimport uploads the file again, so the meshes get new asset ids.
beta-solid-meshes-name = Solid Modeling On Meshes
beta-solid-meshes-describe = Union, Intersect and Negate take MeshParts, like Studio's beta of the same name: a mesh carves as its own triangles, and one that isn't closed is refused in Studio's words. Studio makes a MeshPart that saves only as a box and can't be separated; this makes a union, so the shape saves and Separate gives the MeshPart back. Off, a MeshPart carves as its box.
beta-if-local-name = If Local/Const Bindings
beta-if-local-describe = if local, if const and while local/while const, like Studio's beta of the same name: a binding scoped to the block that runs only when its value is truthy. One name and one value for now, as in Studio. Script Analysis knows the syntax too.
beta-sample-name = Sample feature
beta-sample-describe = Gates nothing. Listed only when RBX_STUDIO_BETA_SAMPLE is set, to try the page.

# Errors
beta-error-no-config-dir = no config directory for beta.json
beta-modeling-name = 3D Modeling
beta-modeling-describe = A tab for making 3D models out of shapes and steps: click a face and drag to push it, round edges, carve, mirror and repeat, and change any step later. The model is an ordinary union in your place, with nothing uploaded.
beta-vfx-name = VFX Editor
beta-vfx-describe = A tab for making effects out of layers on a timeline: particles, parts, beams, trails, lights, sounds, camera shots and lighting, with a preview of the script your game will run. Save writes ordinary instances and one ModuleScript into ReplicatedStorage.
