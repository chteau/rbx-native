# Platforms, tiers, orientations
devicesim-platform-phone = Phone
devicesim-platform-tablet = Tablet
devicesim-platform-desktop = Desktop
devicesim-platform-console = Console
devicesim-platform-headset = Headset
devicesim-tier-flagship = Flagship
devicesim-tier-mid-range = Mid-range
devicesim-tier-entry = Entry level
devicesim-orientation-portrait = Portrait
devicesim-orientation-landscape = Landscape

# Device names
devicesim-custom = Custom
devicesim-name-desktop-1080p = Desktop 1080p
devicesim-name-desktop-1440p = Desktop 1440p
devicesim-name-laptop = Laptop 1366×768

# Display scaling and keyboard layouts
devicesim-scaling-fit = Fit to window
devicesim-scaling-actual = Actual resolution
devicesim-scaling-physical = Physical size
devicesim-layout-azerty = AZERTY (français)

# Client report
devicesim-input-touch = touch
devicesim-input-keyboard = keyboard
devicesim-input-gamepad = gamepad
devicesim-input-none = no input
devicesim-summary-ten-foot-on = client { $size } · { $inputs } · ten-foot on
devicesim-summary-ten-foot-off = client { $size } · { $inputs } · ten-foot off
devicesim-summary-keyboard = keyboard shown
devicesim-summary-last-input = last input { $input }
devicesim-check = Device check: { $values }.
devicesim-check-differs = Device check: { $values }; simulated screen { $screen } (differs).
devicesim-check-matches = Device check: { $values }; simulated screen { $screen } (matches).
devicesim-check-unavailable = unavailable

# Device menu
devicesim-restart-note = Stop and Play again to switch the client to this device’s input (touch, console or desktop): Sober reads it at launch only.
devicesim-tile = Device
devicesim-current = Current device
devicesim-current-hint = No simulation: the 3D view and the Play client at their own size and input.
devicesim-rotate-portrait = Rotate to Portrait
devicesim-rotate-landscape = Rotate to Landscape
devicesim-no-play-hint = Edit preview only. Play: not available, there’s no VR yet.
devicesim-take-screen = Use the Screen size as Custom
devicesim-take-screen-hint = Type a width and height in the Viewport dock's Screen row first.
devicesim-custom-platform = Custom platform: { $from } → { $to }

# Device options
devicesim-keyboard = On-screen keyboard
devicesim-keyboard-hint = Previews the system keyboard over the bottom of the screen. In Play it rises on its own while a TextBox or the chat bar has focus, and game scripts read it as OnScreenKeyboardSize. Roblox’s own UI does not see it.
devicesim-back = Android back button
devicesim-back-hint = Android devices, during Play: sends Escape to the client, which opens Roblox’s menu as Back does.
devicesim-back-hint-linux-only = Linux only: the client takes the key through Sober’s window.
devicesim-layout = Keyboard layout
devicesim-scaling = Display scaling
devicesim-scaling-fit-hint = As large as the 3D view allows.
devicesim-scaling-actual-hint = One device point to one editor pixel, the size Play shows the client at.
devicesim-scaling-physical-hint = The device’s real size, assuming 96 dpi × the window’s scale. Monitors, TVs and headsets have no size: fit instead. Play is always 1:1.

# Client errors
devicesim-cover-error = Keyboard cover: { $error }
devicesim-back-error = Android back button: { $error }
