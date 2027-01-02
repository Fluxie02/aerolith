# Restyle: new looks for the same AEROLITH

Browser mockups, not an implementation. Every look draws the ten real screens
(desktop, search, windows, system, sound, routines, assistant, personalise,
lock, notices). In rounds 1 and 2 only colour, material, lettering, shape and movement
change. Round 3 also rebuilds the four screens the owner asked to rework. Nothing in
`shell/` uses these files.

Round 1 was ten looks. Round 2 is `day` and `night`: one design in a light and a
dark version, built from the parts the owner ticked in round 1, on Maybes as well as Loves. `night` loads the files
of `day` (`"base"` in its `meta.json`) and mostly changes colours. What each screen
took from which verdict is under `"from"` in `looks/day/meta.json`.

Round 3 is `night3` and `day3`, made from the verdicts on round 2, where the night version
won. They load the round 2 files and add `looks/day3/look.css` and `look.js`.

Round 4 is `night4` and `day4`, plus `night4b`, `night4c` and `night4d`, which only
have a desktop. Those four night versions are four answers to one question: where do the
ring and the open windows go (in the ring, on the dock, on one long shelf, in a pile).
The place is also a setting in Personalise. Round 4 also has the theme system:

- `lib/theme.js` turns a theme (a short recipe: which colours, how strong, which ground)
  into every colour the shell uses, by day and by night. It moves text that would be hard
  to read. It has no DOM, so it can be ported to `shell/lib` later.
- `node tools/theme-test.cjs` checks it on the ten themes that come with it and on 1,500 random ones.
- `looks/day4/look.js` holds the theme page and the four desktops.
- Themes are kept until the page is reloaded, not longer.

Round 5 is `night5`, `night5b`, `night5c` and `day5`. It only draws the screens that were not
settled yet; the code is in `looks/day5/`.

- Desktop: the giant ring of `night4c` with the open windows in it. Titles on the edge (`night5`, `day5`)
  or a list under the number (`night5b`).
- Personalise, three ideas: point at a part of the real desktop (`night5`, `day5`), the ring is the
  colour wheel (`night5b`), big pictures and three sliders (`night5c`).
- Routines, three ideas: one line of steps each (`night5`, `day5`), the steps in the ring (`night5b`),
  cards (`night5c`).

Settled after round 4, by night and by day: search, windows, system, sound, assistant, lock and
notices (`night4`, `day4`). The desktop was settled by night, and round 5 tries to go one better.

Asked for on every screen: no text at the top left, no diagonal dashes on panels, longer
and calmer movement in muted colours. By day: no black on white. Rebuilt:
system (after btop), assistant (after Claude Code), personalise (a live small desktop,
single changes can be undone), lock (time first, then a login that pops up).
`"rework"` in `meta.json` lists what may differ from today; `shoot.mjs` still checks the rest.

- `index.html`: the review board. Serve this folder and open it, for example
  `python3 -m http.server --bind 127.0.0.1 -d prototypes/restyle`. Keys 1, 2 and 3 judge, T shows today's look, P shows
  the round before.
- `core.js`, `core.css`: the ten screens in today's Limb look (`looks/now`).
- `looks/<name>/`: `meta.json`, `look.css` and `look.js` of one look.
- `tools/shoot.mjs <look> [screens]`: takes the pictures and exits with 1 if a look moved
  or reworded anything recorded in `tools/core.json`.
  Its contrast check takes the worst colour of a gradient, even where no text stands on it.
  It became that strict in round 2, so seven round 1 looks now exit with 1. They are kept as they were judged.
- `tools/build.py`, `tools/board.py`: rebuild the look pages, and the board's list and thumbnails.
- The tools need Python 3. `shoot.mjs` also needs Node with Playwright
  (`npm install playwright`), and `board.py` needs Pillow (`python3 -m pip install Pillow`).
- `fonts/`: Latin subsets from Google Fonts, all under the SIL Open Font License.

## Before one is built

Rounds 2 to 5 move when something happens, while music plays and once a second, and is
still otherwise. Several round 1 looks move all the time (a sweep hand, sloshing liquid). A shell that
only redraws on change should run those on events, or leave them out. Frame rates
were only measured in a headless browser without a GPU.
