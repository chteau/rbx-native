# Properties › shared edit errors
properties4-instance-gone = that instance no longer exists
properties4-the-instance-gone = the instance no longer exists
properties4-not-instance = { $text } is not an instance

# Properties › Content rows
properties4-content-uri-only = { $name } holds an asset URI, not an object
properties4-content-wrong-object-an = { $name } takes an { $wanted }, not an { $got }
properties4-content-wrong-object-a = { $name } takes an { $wanted }, not a { $got }
properties4-content-not-asset-id = { $text } is not an asset id
properties4-content-id-uri-only = a ContentId holds an asset URI, not an object

# Properties › FontFace rows
properties4-font-parts-one = expected family, weight, style, got { $n } value
properties4-font-parts-other = expected family, weight, style, got { $n } values
properties4-font-bad-weight = { $text } is not a FontWeight
properties4-font-bad-style = { $text } is not Normal or Italic

# Properties › multi-selection edits
properties4-not-brick-color = { $text } is not a BrickColor
properties4-no-current-value = { $name } has no current value to type-check against

# Properties › Origin row
properties4-no-pivot = has no pivot
properties4-takes-cframe = { $name } takes a CFrame

# Properties › Ref rows
properties4-ref-wrong-class = { $name } takes a { $wanted }, not a { $got }
properties4-ref-part-inside = { $name } must be a part inside this { $class }

# Properties › sequences
properties4-sequence-number-format = each keypoint is "time, value" or "time, value, envelope", separated by ';'
properties4-sequence-color-format = each keypoint is "time, r, g, b", separated by ';'
properties4-sequence-count = a sequence needs { $min } to { $max } keypoints, got { $got }
properties4-sequence-backwards = keypoint times must not go backwards
properties4-sequence-ends = the first keypoint must be at time 0 and the last at time 1
