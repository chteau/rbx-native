# Input Actions dock › device families
inputactions-family-keyboard-mouse = Keyboard & Mouse
inputactions-family-gamepad = Gamepad
inputactions-family-touch = Touch

# Binding summary
inputactions-button = Button: { $name }
inputactions-unbound = Unbound

# Check mode warnings
inputactions-outside-context = { $name } is not inside an InputContext.
inputactions-missing-family = { $name } has no binding for { $family }.
inputactions-duplicate = { $input } is also bound by { $action }/{ $binding }.
inputactions-no-input = { $name } has no key and no UIButton.
inputactions-scriptable-ignored = { $name } is scriptable, so its keys and UIButton are ignored.
inputactions-ignored = { $property } is ignored by a { $kind } action.
inputactions-not-position = { $name } is not a position input for a ViewportPosition action.
inputactions-vector-input = { $name } gives a vector, not a button or axis.
inputactions-button-bool-only = UIButton only drives a Bool action.
inputactions-thresholds = PressedThreshold is below ReleasedThreshold.
inputactions-curve-range = ResponseCurve is outside 1 to 10.
inputactions-curve-thumbstick = ResponseCurve only applies to a thumbstick on a Direction2D action.
inputactions-vector2-scale = Vector2Scale only applies to a Direction2D action.
inputactions-vector3-scale = Vector3Scale only applies to a Direction3D action.
inputactions-set-twice = { $name } is set more than once.
