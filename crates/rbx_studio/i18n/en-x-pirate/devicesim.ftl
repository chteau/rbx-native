# Platforms, tiers, orientations
devicesim-platform-phone = Pocket Phone
devicesim-platform-tablet = Slate
devicesim-platform-desktop = Cap’n’s Desk
devicesim-platform-console = Console
devicesim-platform-headset = Headgear
devicesim-tier-flagship = Flagship
devicesim-tier-mid-range = Middlin’
devicesim-tier-entry = Deckhand level
devicesim-orientation-portrait = Portrait
devicesim-orientation-landscape = Landscape

# Device names
devicesim-custom = Custom
devicesim-name-desktop-1080p = Desktop 1080p
devicesim-name-desktop-1440p = Desktop 1440p
devicesim-name-laptop = Laptop 1366×768

# Display scaling and keyboard layouts
devicesim-scaling-fit = Fit to porthole
devicesim-scaling-actual = True resolution
devicesim-scaling-physical = True size
devicesim-layout-azerty = AZERTY (français)

# Client report
devicesim-input-touch = touch
devicesim-input-keyboard = keyboard
devicesim-input-gamepad = gamepad
devicesim-input-none = nary an input
devicesim-summary-ten-foot-on = client { $size } · { $inputs } · ten-foot aye
devicesim-summary-ten-foot-off = client { $size } · { $inputs } · ten-foot nay
devicesim-summary-keyboard = keyboard hoisted
devicesim-summary-last-input = last input { $input }, arr
devicesim-check = Device check, arr: { $values }.
devicesim-check-differs = Device check, arr: { $values }; pretend screen { $screen } (differs).
devicesim-check-matches = Device check, arr: { $values }; pretend screen { $screen } (matches).
devicesim-check-unavailable = lost at sea

# Device menu
devicesim-restart-note = Stop an’ Play again to switch th’ client to this device’s input (touch, console or desktop): Sober reads it at launch only.
devicesim-tile = Device
devicesim-current = Yer device
devicesim-current-hint = No pretendin’: the 3D view and the Play client at their own size and input.
devicesim-rotate-portrait = Turn to Portrait
devicesim-rotate-landscape = Turn to Landscape
devicesim-no-play-hint = Edit preview only, matey. Play: not available, there be no VR yet.
devicesim-take-screen = Use th’ Screen size as Custom
devicesim-take-screen-hint = Scrawl a width and height in the Viewport dock's Screen row first.
devicesim-custom-platform = Custom platform: { $from } → { $to }

# Device options
devicesim-keyboard = On-screen keyboard
devicesim-keyboard-hint = Previews the system keyboard over the bottom o’ the screen. In Play it rises on its own while a TextBox or the chat bar has focus, and game scripts read it as OnScreenKeyboardSize. Roblox’s own UI don’t see it.
devicesim-back = Android back button, arr
devicesim-back-hint = Android devices, durin’ Play: sends Escape to the client, which opens Roblox’s menu as Back does.
devicesim-back-hint-linux-only = Linux only: th’ client takes th’ key through Sober’s window.
devicesim-layout = Keyboard layout, arr
devicesim-scaling = Display scalin’
devicesim-scaling-fit-hint = As big as the 3D view allows.
devicesim-scaling-actual-hint = One device point to one editor pixel, th’ size Play shows th’ client at.
devicesim-scaling-physical-hint = The device’s true size, assumin’ 96 dpi × the window’s scale. Monitors, TVs and headsets have no size: fit instead. Play be always 1:1.

# Client errors
devicesim-cover-error = Keyboard cover: { $error }
devicesim-back-error = Android back button, blimey: { $error }
