# Keyframes and curves

A keyframe holds a value at one moment of a clip. Between two keys the value moves from the first to the second; before the first key it holds the first's, after the last the last's. Keys are set in the **Clip** tab, with the playhead on the clip.

## What can move

| What | How to add a key | Curves |
| --- | --- | --- |
| Position, size and angle | **Add a keyframe here** under **Position and crop** | All |
| Crop | **Key the crop here**, once the clip has a position key | All, shared with the position key at that moment |
| Mask | **Add a mask key here** under **Mask** | All, shared with a position key at the same moment |
| [360° view](media.md#360-video) | **Add a view key here** under **360° view** | All |
| Opacity | [Opacity over time](timeline-and-transcript.md#opacity-over-time) | All |
| Some effect settings | [Effect settings over time](timeline-and-transcript.md#effect-settings-over-time) | All |
| Speed and sound level | Speed ramps and level keys in their own sections | No choice on the page |

Once a 360° view has a key, a change of any of its four settings is a key at the playhead. From one key to the next it turns the shorter way round, also across the back of the sphere. Removing the last key leaves the view still, as that key had it.

Once a clip has position keys, a change of place, size or angle is a key at the playhead. The crop does the same once it is keyed. A mask with keys takes its changes as keys too. Changing the mask's shape, or choosing **None**, removes its keys. **Reset** under **Position and crop** removes the position and crop keys and leaves the mask's.

## Curves

Each key in a list has a menu for the curve that leads to the next key: **Linear**, **Ease in**, **Ease out**, **Ease in out**, **Hold**, the cubic and exponential forms, and **Custom (bezier)**. The last key's curve leads nowhere.

The curve button beside the menu shows the curve, with time across and value up, drawn as the engine plays it. Drag one of its two handles, or focus a handle and press the arrow keys, to make your own cubic bezier. You can also type the four numbers. A handle's time stays between 0 and 1; its value can go from -2 to 3, so a move can overshoot and settle back.

## After a trim

Keys stay on the moments of the footage they were set on. A key that a trim leaves before the clip's start is listed with a minus time and still shapes the move.

The Final Cut, Premiere and OTIO files do not carry every key or curve: see [exports](exports.md).
