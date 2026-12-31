# Restyle: ten new looks for the same AEROLITH

Browser mockups, not an implementation. Every look draws the ten real screens
(desktop, search, windows, system, sound, routines, assistant, personalise,
lock, notices) with today's layout, words and functions; only colour, material,
lettering, shape and movement change. Nothing in `shell/` uses these files.

- `index.html`: the review board. Serve this folder and open it, for example
  `python3 -m http.server --bind 127.0.0.1 -d prototypes/restyle`. Keys 1, 2 and 3 judge, T shows today's look.
- `core.js`, `core.css`: the ten screens in today's Limb look (`looks/now`).
- `looks/<name>/`: `meta.json`, `look.css` and `look.js` of one look.
- `tools/shoot.mjs <look> [screens]`: takes the pictures and exits with 1 if a look moved
  or reworded anything recorded in `tools/core.json`.
- `tools/build.py`, `tools/board.py`: rebuild the look pages, and the board's list and thumbnails.
- The tools need Python 3. `shoot.mjs` also needs Node with Playwright
  (`npm install playwright`), and `board.py` needs Pillow (`python3 -m pip install Pillow`).
- `fonts/`: Latin subsets from Google Fonts, all under the SIL Open Font License.

## Before one is built

Several looks move all the time (a sweep hand, sloshing liquid). A shell that
only redraws on change should run those on events, or leave them out. Frame rates
were only measured in a headless browser without a GPU.
