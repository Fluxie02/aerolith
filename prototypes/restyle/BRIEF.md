# Restyle AEROLITH: same machine, new skin and new life

AEROLITH is a desktop shell for Hyprland. The owner likes the machine: the big ring with the workspace number, the hatch with its two doors, the workspace
stations on the ring, the app bus, the thin top strip, the deck panels. The owner's complaint: it "feels so incredibly lifeless and useless and just overwhelmingly
negative". They then rejected ten completely new desktops with: "a redesign, not a full change. **Keep the core, just change how it looks and feels.**"

So: you make **one look**. Put today's screenshot next to yours: anyone must say "same AEROLITH, but now I want to touch it".

## What you get (folder `prototypes/restyle`)
- `core.js` draws all ten real screens with the real geometry, words, live data and interaction. `core.css` is today's look. Read both once. **Never edit them.**
- `looks/now/shots/*.jpg`: today's screens. Look at desktop, command, systems and signal first.
- `icons.js`; `fonts/*.css` (families: list the folder; the family name is the file name in title case, `grep -o "font-family:[^;]*" fonts/x.css | sort -u`).

## What you write: only `looks/<yours>/`
- `meta.json`: `{"name","idea" (one plain sentence for the owner),"fonts":[file names],"libs":[] or ["three"],"feel" (what moves and what answers you, one sentence)}`
- `look.css`, loaded after core.css. - `look.js`: `window.LOOK = { defs, render(api), frame(t,dt,api), trace(ctx,w,h,data,key,api), spectrum(ctx,w,h,bands,t,api) }`, all optional. `defs` is SVG for gradients, patterns and
  filters inside the field. `render` runs after each screen is built (add decorative elements with aria-hidden, no text). `api.back` / `api.front` are 1920x1080 canvases behind and in front of everything.
  `api.on(e => …)` hears `workspace, hatch, press {x,y,el}, select, type, slide, step {step,of}, play, dismiss, unlock, deny, apply, scheme, ask, second, screen`. `api.S` holds live data, `api.CX/CY/R` the ring, `api.bands(t)` the music.
- `tools/shoot.mjs <yours> [screens]` writes `looks/<yours>/shots/` and prints problems.

## Locked (the tool checks it)
Position and size of every `[data-core]` element, the ring's centre, all words, the order of things, all functions. No new widgets, no removed ones, no mascots, no scenery replacing the instrument.

## Free (use all of it, boldly)
Colour, material, light and depth; line weight and line character; the drawing of the ring, segments, ticks, needle, carriers, second dial, joins; corner and panel shape (inside its box); typefaces, weight and size within the box;
spacing inside panels; icon treatment; how traces, core bars, sliders, meters and the spectrum are drawn; all motion, hover, press, open and arrival.

## The bar
1. **Alive.** On the idle desktop something always moves slowly, and it means something: the cores, the music, the clock, the focused workspace. Every press, hover, hatch, workspace change, routine step and slider has its own physical answer.
2. **Positive.** No gloom. Today's flat grey-green panels are the thing to kill: big empty slabs, one line weight, tiny grey text, one accent. Give surfaces substance, use at least three colours with clear jobs, and real contrast in size.
3. **Useful at a glance.** Now playing, open windows, the active workspace and busy cores must read from two metres. Raise text to 13px or more where the box allows; secondary text must still pass 4.5:1.
4. **One idea all the way.** The ring, the doors, the panel edge, a slider, a checkbox and a notice must clearly come from the same material and the same hand. Work out the ring and the panel first, then the rest follows.
5. **Every one of the ten screens is composed**: panels in signal, routines, ai and settings have empty lower halves today. Enlarge, space and scale the existing content so the panel feels full on purpose.
6. **Crafted.** No blurry glow on everything, no generic glassmorphism, no neon cyberpunk, no purple-blue AI gradient, no border-plus-tint cards everywhere, no emoji. Restraint in one place, generosity in another.
7. Runs at 60 fps on a laptop and could be built in Qt Quick (shapes, gradients, textures, small shaders). Animate transform and opacity; keep canvas work small; no full-screen blur filters; honour reduced motion through `api.reduced`. Offline: no external requests.

## How to work
Desktop first: ring, numeral, stations, hatch, bus, strip. Shoot, **look at the picture**, and compare with today's. Then the panel family, then screen by screen. Fix everything real the tool prints ("CORE MOVED", errors, off or hidden, overlaps, low contrast);
overlaps listed for `looks/now` too are fine. Look at all ten final pictures at full size before you stop, and try hatch, workspace change and a routine run with a small Playwright script if they carry your idea.
Keep it economical: about 300 lines CSS, 200 lines JS, at most 8 rounds of shooting. Write scratch files only in your own folder's `shots/`. No commits, no other agents, nothing outside your folder.

Reply in at most 5 lines: the idea, the best moment, what you are unsure about.
