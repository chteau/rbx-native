# Asset Manager

The Asset Manager shows every asset your place uses: images, meshes, sounds, animations, videos, fonts, models and materials. You can see what each one is, who made it and what uses it, without going through the Toolbox.

Open it with **Home › Assets**. It's a dock like the others, so you can move it, make it bigger or pull it out into its own window.

## Find something

The folders are on the left:

- **This place** has everything, then one folder for each kind.
- **Only in scripts** has ids that only appear in your code.
- **Not yours**, **Unused ids**, **Missing** and **Large files** are the ones worth a look before you publish.
- **Inventory** is what you own on Roblox, with each of your groups under it.
- **Places** are the other places of your experience. Double-click one to open it.

In a narrow dock the folders become a menu at the top. The slider makes the tiles bigger, and all the way to the left you get a list.

Type in the search field to look by name or id. You can also write filters, and mix them:

| Write | To see |
| --- | --- |
| `t:sound` | One kind: `image`, `mesh`, `sound`, `animation`, `video`, `font`, `model`, `material` |
| `by:me` | What you or your group made. `by:others`, `by:roblox` or a name work too |
| `used:0` | What nothing uses. `used:>5` is for more than five uses |
| `is:large` | Big files. Also `is:missing`, `is:unused` and `is:script` |

A name with a space goes in quotes: `by:"my group"`.

## Look at one

Click a tile to see its details: id, kind, maker, size, and everything that uses it. Click a name under **Used by** to select it in the Explorer. Sounds play right there, and once one has loaded you can click its waveform to skip ahead.

**In an exported app** tells you if the asset goes with your game when you export it as an app:

- **Goes in the app:** you or your group made it.
- **Left out: made by somebody else:** make or upload your own, then use Replace everywhere.
- **Left out: made by Roblox:** Roblox's files can't leave Roblox. Use one of your own.
- **Unknown:** sign in first, or press refresh.

You need to be signed in to see who made what. Without it the rest still works.

## Do something with it

- **Drag** it into the 3D view, onto something in the Explorer, or onto a property that takes that kind.
- **Insert** puts it in your place.
- **Replace everywhere** swaps one asset for another in the whole place. It tells you how many instances will change first, and one undo brings them all back. Your scripts are never changed: the ones with the id are listed, so you can open them.
- **Copy id**, **Open on the web**, and **Save a copy** for what you or your group made.

Right-click has the same things. Hold Ctrl or Shift to pick several.

## Keys

| Key | What it does |
| --- | --- |
| Arrows, Home, End, Page Up, Page Down | Move around, with Shift to select more |
| Any letter, or Ctrl+F | Search |
| Enter | Select what uses it, or insert it if nothing does |
| Space | Play a sound |
| Ctrl+A, Ctrl+C | Select all, copy the ids |
