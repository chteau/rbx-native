---
name: ui-art-direction
description: Use before designing any game UI that has to look like it belongs to one particular game. Gives the art-direction process a UI artist follows before drawing a screen: research real game UI, write the game's Design DNA (personality, pillars, signature language, colour jobs, type, material, motion), find the one device that makes the UI recognisable, mock it in HTML, measure it, critique it honestly and iterate. Three worked identities (bold, industrial, sober) show the result.
---

# Art direction: identity before interface

A UI can follow every layout rule and still be a failure, because nothing in it could only belong to this game. Players call that look "AI made". The fix is not more decoration. It is deciding who the game is before drawing a single frame, then letting every screen repeat that decision.

Order of work: **research, Design DNA, signature device, HTML mock, measure, critique, iterate, approval, then Roblox.** `ui-style` holds the shared layout rules and measured proportions, the `ui-style-*` files hold style recipes, `ui-style-icons` the icon work, `ui-style-motion` the tweens, `ux-patterns` the flows. This file comes first.

## 1. The salt

Take the menu, remove the game's name, and ask: could this screen be dropped into ten unrelated games without looking out of place? If yes, the identity is too weak, however clean it is.

Every game UI people remember has one **signature device**: a shape, material or behaviour taken from the game's own world and repeated at every scale. A party game's store prints every price on the same wavy band. An ink-shooter's shop is a real shopkeeper's stall, with hand-lettered signs and tape. A rhythm brawler's result screen is a comic panel with halftone and rank letters. A stylish RPG's menu is cut-out type on angular black and red. The device is different each time; what they share is that it comes from the fiction, and that it is everywhere.

How to find it:

1. Write what the world is made of and who lives in it: materials, tools, signage, uniforms, weather, food.
2. Ask what a person inside that world would make if they had to make this screen. A pit crew stencils and tapes. A villager pins a note. A cloud nursery sits things on clouds.
3. Pick the one thing that is a **shape or a material**, not a colour. Colours get copied; an edge profile does not.
4. Use it in at least three places at three sizes (a card edge, a title, a progress bar), and nowhere as mere ornament.

One device, done fully. Three devices is clutter.

## 2. Research before designing

Do not design from memory. Look at shipped UI first, and say what you actually looked at.

- **Game UI Database** (https://www.gameuidatabase.com/) is the main source. The filtered listings may sit behind a bot check; individual game pages (`gameData.php?id=N`) load normally and label each screenshot with its screen type (Premium Store, Rewards Ladder, Equipping, Results Screen, HUD...). Find game pages with a web search restricted to the domain, then open the screens of the type you are building.
- Pick 3 or 4 games: one or two close to your genre and audience, and one far from it with a famous identity.
- Look at several screens of the same game, not one. The identity is what stays the same between its shop, its results screen and its HUD.
- Roblox's own guidance: https://create.roblox.com/docs/production/game-design/ui-ux-design and the UI design curriculum under `tutorials/curriculums/user-interface-design`.

For each reference write down layout, hierarchy, type, colour jobs, proportions, spacing, icon style, feedback, navigation and density. Then write the **principle** behind what works. Take principles, never appearances: a reskin of a famous UI is recognised as fast as a generic one.

Never claim to have studied a reference you could not open. If a site is unreachable, say so and work from what you did see.

## 3. Design DNA

Write this down before any mock. It is short, and every later decision is checked against it.

| Part | What to write |
| --- | --- |
| Audience | Who plays, how old, on what device, for how long at a time. This decides bold or sober, not your taste |
| Personality | 5 to 8 adjectives that do not contradict each other, and what each means visually |
| Pillars | 3 principles every screen must reinforce, each with a one-line rule you can check a screen against |
| Signature language | The device from section 1 plus the 3 or 4 shapes that go with it: corner treatment, framing, tilt, dividers |
| Colour | Every colour with its hex **and its one job**. A colour with two jobs has none. One colour means "act" and appears on nothing else |
| Type | Display, heading, body, numbers: font, size, case. Two families, three at most, all available in Roblox |
| Material | What surfaces are made of: flat paint, paper, cloud, glass. And what is banned |
| Motion | How things move in this world, with durations: 4 or 5 behaviours, and the one thing allowed to loop |
| Do / don't | 3 each, specific enough to settle an argument |

For a new game, sketch **three directions that really differ** (different device, different palette logic, different type) and pick one against the audience and the gameplay. The most elaborate one is rarely the right one. A restrained identity beats a pile of effects.

### Three worked identities

The same job, a shop, for three audiences. None of them could be swapped into another's game.

**Cloud Hatchery** (pet collecting, ages 8 to 13, phones). Buoyant, sweet, squishy, sunny, generous, cheeky.
- Device: everything sits on a cloud. A white scalloped edge is the base of every card, the underside of the title, the floor of the screen, the end of the progress bar.
- Pillars: everything sits on a cloud; the pet is the star (art fills 80 % of its stage, chrome is white and quiet); someone runs this shop (a pet shopkeeper speaks, a timer counts).
- Colour: sky `#3FA9FF` is the world, cloud `#FFFFFF` is every surface text sits on, ink `#2B2350` is text, pink `#FF5F93` is the brand and the selected tab, green `#3FC94C` is buy and only buy, rarity colours live in the art stage only.
- Type: Luckiest Guy for display, numbers and buttons; Fredoka One for names and speech.
- No panel box at all: the shop takes the screen. White 3 px keylines, never dark outlines on containers. Tags tilt -4°, badges +9°. The hero card is wider than the rest.
- Motion: things bob 3 px like they float; a press squashes onto the cloud (90 ms) and puffs back with 8 % overshoot; only the hero's rays loop.

**Pit Supply** (drone arena fighter, 13+, PC and console). Industrial, blunt, loud, functional, scuffed, competitive.
- Device: the UI is pit equipment. Cargo-tag chamfers (two opposite corners cut at 26 px), hazard tape on the one thing that matters, stencilled bay numbers 01 02 03.
- Pillars: nothing decorative a crew would not paint; two colours talk; numbers first (every part shows what it changes on your drone before you pay, as stat cells with +3 / -1 deltas).
- Colour: steel `#14171C`, plate `#1F242B`, rivet `#3A424D`, safety orange `#FF6A1A` means act or danger, cyan `#35D6F2` means information and is never pressable, chalk `#E9EEF4` is text.
- Type: Oswald bold caps for names and prices, Michroma 11 for machine labels, Montserrat for sentences.
- Flat paint, no glow, no gradients, no rounded corners. One ghost stencil word per screen at 3.5 % opacity.
- Motion: hard cuts and slides, never fades; panels slam in 140 ms; stat cells fill one by one 30 ms apart; the only loop is the tape crawling when the hull is critical.

**Thornbrook** (cosy village life sim, teens and adults, long sessions). Quiet, weathered, honest, warm, unhurried, handmade.
- Device: the village is the interface. Tiles are live views of the place each choice leads to; anything villagers wrote is a pinned, slightly rotated parchment.
- Pillars: the village is the interface; things a villager would make; never shout (one accent, once per screen, full sentences).
- Colour: dusk scrim `#161D1B` over the world, limewash `#F3ECD8` headings, straw `#CFC8B0` body, wheat `#E8C36A` for the single current choice, parchment `#E9DFC4`, brick `#8A3B2A` for pins.
- Type: Oswald caps for headings, Montserrat sentence case for body.
- 1 px cream frames with open corner brackets, a timber-brace rule as the only ornament, spacing on 8 / 16 / 24 only.
- Motion: 280 ms ease-out, nothing bounces, nothing loops; a focused tile pushes in 3 % and its scrim lifts.

Notice what the sober one does **not** do: no stickers, no strokes on text, no juice. It is as characterful as the bold one because the world is in it. Bold versus sober is the audience's call. Characterful versus generic is yours.

## 4. Make it a place, not a list

A shop that is a grid of identical rectangles is a spreadsheet. Before laying anything out, decide:

- **Who or what is here?** A shopkeeper with a line of speech, a crew note, a notice board. One voice from the world per screen.
- **What is the one focal point?** One hero item, larger or wider than the rest. If every card is the same size, nothing is featured.
- **What does the player learn before paying?** Show the change (stat deltas, a preview), not an adjective.
- **What is ticking?** A restock timer or a day counter makes the screen feel current.
- **Is the box needed?** A full-screen takeover with the world's own background is often stronger than a panel floating in a dimmed game.
- **Break the grid once.** One tilted tag, one card of a different shape, one object overlapping an edge. Once.

The same identity must hold on a second, different job. Always design the shop **and** the HUD (or inventory) before calling the identity done: same device, same colour jobs, different composition. Consistency is not repetition.

## 5. Mock in HTML, restricted to what Roblox can build

Mock each screen at 1280x720 in one HTML file and screenshot it with a headless browser (`google-chrome --headless=new --screenshot=out.png --window-size=1280,720 file.html`). Load the real Roblox font files with `@font-face` so metrics match.

Use only what maps to instances:

| In the mock | In Roblox |
| --- | --- |
| Rounded box, 2-stop gradient, border | Frame + UICorner + UIGradient + UIStroke |
| Text with an outline | TextLabel + UIStroke |
| Rotation | `Rotation` |
| Scalloped or wavy edge, tape, dots, halftone | ImageLabel with `ScaleType = Tile` |
| Chamfered or skewed plate, torn paper, glow, soft shadow | ImageLabel with 9-slice (`ScaleType = Slice`) |
| Photo tile of the world | ViewportFrame, or a screenshot uploaded as an image |

Not available, so never mock with them: blur behind a panel, letter-spacing, skewing a Frame, CSS filters, gradients with a per-stop blend mode, text on a path. If a shape needs an image, list it as an asset to draw.

## 6. Measure, then critique, then iterate

Put a small script in the mock that measures every button and writes the numbers out (`--dump-dom`), and compare with the table below. Change one number, re-measure, keep it only if the score improves.

### Measured proportions (from professional Roblox UIs)

Measured on 26 elements across 19 screenshots of top games (simulators, tycoons, RPGs, horror, shooters). The sample is small, so treat these as ranges, not laws; heights are the element's outer height on a 720p screen.

| What | Pros | Rule |
|---|---|---|
| Button, badge, tab outline | 4.7 % of height (4.1–5.4) | 2 px on 40–50 px buttons, 3 px on 60–70 px, never more than 6 % |
| Panel outline | 0.5–1.7 % of height | 3–5 px |
| Card outline | under 2.5 % of height | 2–3 px |
| Outline colour | the fill's own hue at 30–50 % of its luminance | a darker shade of each fill, never one near-black ink everywhere |
| Text stroke | 5–8 % of cap height | 1 px on 14–20 px caps, 2 px on 24–30 px; never above 15 %; sleek styles use none |
| Text cap height | 40 % of button height (34–51) | 18–22 px caps on a 46 px button |
| Text vertical centre | within ±3 % of height of the face centre | measure the ink box; with a bottom lip, centre on the face above the lip |
| Icon in an icon button | 52 % of its height (40–69) | 45–60 %, a close X at least 45 % |
| Corner radius | one family: square, soft 10–25 %, or pill 50 %; large cards 3–7 % | pick one family per UI |
| Lip or drop shadow | 5 % of height (3–13) | 3–7 %, a darker shade of the fill |
| Gap between cards | 5.5 % of card width (1.8–7.8) | 4–8 %; inner padding about 8 % of card height |
| Hues in one menu | about 6 hue bins, 3 families | at most 6 bins, 3 families; rarity colours only on small badges |
| Main panel | about a third of the screen (2 samples) | 30–40 % of the screen |

Our first demos broke three of these at once: 4 px ink outlines on 46 px buttons (8.5 %), 4 px text strokes on 12 px caps (33 %), and labels sitting 8.5 % high. They read as heavy and amateurish even with good art.

That loop fixes proportions and nothing else. In practice about one change in fifteen survives, and every large improvement comes from looking at the render and changing the structure. So after each pass **look at the screenshot** and score it 1 to 10, honestly:

hierarchy, composition, typography, colour, component consistency, identity.

Anything under 8 needs a named cause and a fix before the user sees it: "the top band is empty", "four cards are the same rectangle", "the icons sit on the bay numbers". Then show the user the mock, the board and the scores, including what is still weak. Never present a render you have not looked at, and never call UI validated from its source code.

Things the measuring catches that the eye misses: display fonts sit high in their line box (Luckiest Guy needs about 0.2 of the text size as top padding to centre its ink); a flex row of cards overflows its panel unless each card may shrink.

## 7. The identity board

Before building in Roblox, put the DNA on one page and get a yes: personality and pillars, signature language, colour swatches with jobs, the type scale set in the real fonts, the primary button in four states (default, hover, pressed, unavailable), the motion list, do and don't, and the shop next to the HUD. This page is the reference for every later screen. When a new screen feels off, compare it with the board; change the board on purpose rather than letting a new style drift in.

## Before you show it

Take the picture small (a quarter of its size) and answer from that alone: what is this screen for, what do I press, whose game is it? Then take one thing away. A first version nearly always has one frame, one glow or one label too many, and removing it does more than any addition.

## Lessons

- Three mocks that passed every measured rule were still judged bland: a pet shop in a rounded gradient panel, a neon store on purple, a clean tile menu. None had a device from its world. Rebuilt around one each (cloud edge, pit markings, the village's own objects) they were accepted at once. Proportion rules prevent ugly; only identity prevents generic.
- The first "neon" store had no game behind it, so it had nothing to draw on and came out as purple glow. Invent the game's fiction first, even for a demo.
- Borrowing another style's icons breaks an identity instantly: cute sticker icons in an industrial store read as a mistake.
- A sober menu's weakness was padding, not style: 16 px inner padding and corner marks touching the title. Sober UI lives on its spacing scale.
