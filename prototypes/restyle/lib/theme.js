/* The theme engine. A theme is a short recipe (which colours, how strong, which ground). make(recipe, mode) turns it into
   every colour the shell needs, by day and by night, and moves any text that would be hard to read.
   No DOM in here, so the same rules can be tested in Node and ported to shell/lib later. */
(function (root) {
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v)), TAU = 360, wrap = (h) => ((h % TAU) + TAU) % TAU, near = (a, b) => ((b - a + 540) % TAU) - 180;
  /* ---------- OKLCH, so equal steps look equal ---------- */
  const lin = (v) => (v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4), gam = (v) => (v <= .0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - .055);
  const rgb = (x) => [1, 3, 5].map((i) => parseInt(x.slice(i, i + 2), 16) / 255);
  function lch(x) {
    const [r, g, b] = rgb(x).map(lin), l = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b), m = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b), s = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
    const A = 1.9779984951 * l - 2.428592205 * m + .4505937099 * s, B = .0259040371 * l + .7827717662 * m - .808675766 * s; return [.2104542553 * l + .793617785 * m - .0040720468 * s, Math.hypot(A, B), wrap(Math.atan2(B, A) * 180 / Math.PI)];
  }
  function raw(L, C, h) {
    const a = C * Math.cos(h * Math.PI / 180), b = C * Math.sin(h * Math.PI / 180), l = (L + .3963377774 * a + .2158037573 * b) ** 3, m = (L - .1055613458 * a - .0638541728 * b) ** 3, s = (L - .0894841775 * a - 1.291485548 * b) ** 3;
    return [4.0767416621 * l - 3.3077115913 * m + .2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - .3413193965 * s, -.0041960863 * l - .7034186147 * m + 1.707614701 * s];
  }
  const fits = (c) => c.every((v) => v > -.0015 && v < 1.0015);
  function hex(L, C, h) { L = clamp(L, 0, 1); let c = raw(L, C, h); if (!fits(c)) { let a = 0, b = C; for (let i = 0; i < 14; i++) { const m = (a + b) / 2; fits(raw(L, m, h)) ? (a = m) : (b = m); } c = raw(L, a, h); } return "#" + c.map((v) => Math.round(clamp(gam(clamp(v, 0, 1)), 0, 1) * 255).toString(16).padStart(2, "0")).join(""); }
  const lum = (x) => { const [r, g, b] = rgb(x).map(lin); return .2126 * r + .7152 * g + .0722 * b; }, ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + .05) / (Math.min(x, y) + .05); };
  const worst = (c, on) => Math.min(...on.map((b) => ratio(c, b)));
  /* move a colour lighter or darker, and no further than needed, until it can be read on every ground given */
  function read(c, on, min, dir) { if (worst(c, on) >= min) return c; const [L, C, h] = lch(c), go = (d) => { for (let i = 1; i <= 60; i++) { const l = L + d * i * .0167; if (l < -.01 || l > 1.01) break; const x = hex(l, C, h); if (worst(x, on) >= min) return x; } return d > 0 ? "#ffffff" : "#000000"; }; if (dir) return go(dir); const up = go(1), down = go(-1); return worst(up, on) >= min && (worst(down, on) < min || Math.abs(lch(up)[0] - L) <= Math.abs(lch(down)[0] - L)) ? up : down; }

  /* ---------- where the colours start: the two versions the owner picked, as lightness and strength per part ---------- */
  const GROUND = {
    night: { bg: "#0c0a17", panel: "#1a172b", lift: "#332e54", well: "#100e1d", ink: "#f4f2fc", dim: "#c6c0dc", edge: "#5a5382", soft: "#373258", under: "#07060f", hi: "#7c74ac", smoke: "#090812", smoke2: "#2a2648", onsmoke: "#f6f4fd", smokedim: "#bdb7d6", smokeline: "#4a446f", cut: "#8079ae", back: "#0d0b19", f0: "#131022", f1: "#3a355a", f2: "#221f38", f3: "#16132a", f4: "#565080", "x-g1": "#2b2749", "x-g2": "#1f1b36", "x-g3": "#4d467a", "x-g4": "#0a0813", "x-g5": "#5d5688", "x-tb": "#12101f", "x-find": "#1b172f", "x-ask": "#0b0915", "x-foot": "#2c2753", fa: "#332e55", fb: "#272344", sunA: "#0f0d1c", sunB: "#2c2850", secA: "#2a2648", secB: "#1d1a33", gemA: "#0d0b18", gemB: "#4d4780" },
    day: { bg: "#e3e0ea", panel: "#f6f4fb", lift: "#ffffff", well: "#dcd8e8", ink: "#17142a", dim: "#46415c", edge: "#a39dba", soft: "#c9c4da", under: "#bdb8d0", hi: "#ffffff", smoke: "#d6d1e4", smoke2: "#ffffff", onsmoke: "#17142a", smokedim: "#46415c", smokeline: "#b3adc8", cut: "#8f88ac", back: "#c4bdd8", f0: "#eae8f1", f1: "#b4aec7", f2: "#d0ccdc", f3: "#d7d3e3", f4: "#8d87a5", "x-g1": "#f1f0f7", "x-g2": "#dedae9", "x-g3": "#ffffff", "x-g4": "#b7b1cc", "x-g5": "#8f89a8", "x-tb": "#eceaf4", "x-find": "#1c1833", "x-ask": "#1c1833", "x-foot": "#d6d1e4", fa: "#ffffff", fb: "#efedf5", sunA: "#d5d1e2", sunB: "#f8f7fc", secA: "#eceaf4", secB: "#d9d5e6", gemA: "#c5bfd6", gemB: "#ffffff" },
  };
  const SIX = { night: ["#d9697e", "#d99c5a", "#cbb95f", "#5dbb95", "#7199d8", "#9d85d6"], day: ["#bd5568", "#c98a43", "#bda13f", "#4b9578", "#4a7abd", "#7b5bb2"] };
  const JOB = { // job, its text, its deep edge, its wash, the band over a panel
    night: [["#ff7089", "#ff95a7", "#a52840", "#4b1b2a", "#a52840"], ["#ffb13d", "#ffc56e", "#8f5400", "#48330f", "#865000"], ["#3fdc9c", "#6be9b4", "#0f7f54", "#12402f", "#0b6643"], ["#38d4cf", "#5fe0dc", "#0e7d7a", "#123f45", "#0a6562"], ["#6aa5ff", "#8fbcff", "#2759ad", "#22335c", "#2759ad"], ["#b18aff", "#c5a8ff", "#6336b8", "#332458", "#6336b8"], ["#e07fb4", "#f09cc8", "#8f2e63", "#4b1a3d", "#8f2e63"]],
    day: [["#c01a37", "#b01530", "#7f1025", "#fbd9df", "#c01a37"], ["#dca24a", "#854700", "#a8742a", "#fdebc8", "#dca24a"], ["#067049", "#06683f", "#044a30", "#cdeedd", "#067049"], ["#087075", "#07656a", "#064e52", "#cdebec", "#087075"], ["#125ac9", "#1450b8", "#0d3f91", "#d3e2fb", "#125ac9"], ["#6a2cc4", "#5a22ab", "#431886", "#e6dafb", "#6a2cc4"], ["#c4146f", "#a80f5e", "#7c0a45", "#fbd8e9", "#c4146f"]],
  };
  const BOOK = { night: ["#bd2a4a", "#9c4a00", "#0a6943", "#08696a", "#2455bb", "#6a36c9"], day: ["#b01530", "#9a4200", "#06683f", "#07656a", "#1450b8", "#5a22ab"] }, PANE = { night: ["#e2476a", "#ffad33", "#15895b", "#128f8c", "#3f7fe6", "#7d4fe0"], day: ["#a33a55", "#a85410", "#06683f", "#07656a", "#1450b8", "#5f3aa8"] };
  const STATE = { night: { nominal: "#6be9b4", caution: "#ffbe5c", critical: "#ff8d9f" }, day: { nominal: "#06683f", caution: "#8a4d00", critical: "#b01530" } };
  /* lightness and strength for any hue, read between the anchors above */
  const table = (l) => l.map(lch).sort((a, b) => a[2] - b[2]);
  function shape(t, h) { h = wrap(h); let i = t.findIndex((a) => a[2] > h); if (i < 0) i = 0; const b = t[i], a = t[(i + t.length - 1) % t.length], w = wrap(b[2] - a[2]) || TAU, k = wrap(h - a[2]) / w; return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]; }
  const T = {}; for (const m of ["night", "day"]) T[m] = { six: table(SIX[m]), jobs: [0, 1, 2, 3, 4].map((k) => table(JOB[m].map((j) => j[k]))), book: table(BOOK[m]), pane: table(PANE[m]), ground: Object.fromEntries(Object.entries(GROUND[m]).map(([k, v]) => [k, lch(v)])) };
  const RAIN = SIX.night.map((c) => lch(c)[2]);

  /* ---------- the recipe ---------- */
  const SCREENS = ["desktop", "command", "windows", "systems", "signal", "routines", "ai", "settings"];
  const DEF = { rule: "rainbow", hue: 0, spread: 120, vivid: 1, light: 0, gh: 293, gt: 1, gd: 0, guard: 4.5, ws: 0, own: {}, pin: {},
    jobs: { desktop: [4, 1], command: [4, 1], windows: [3.34, 1], systems: [2.98, 1], signal: [5.72, 1], routines: [1.1, 1], ai: [5, 1], settings: [4.7, .6] } };
  const RULES = { rainbow: "Rainbow", near: "Neighbours", duo: "Two colours", mono: "One colour" };
  const APPS = { code: 4, foot: 3.34, firefox: 1, files: 3, steam: 5, krita: 0, spotify: 3.15 }, WSPOS = [4, 1, 5.72, 5, 3];
  /* day or night only keeps what differs from the shared part */
  function flat(R, mode) { const a = R.both || {}, b = R[mode] || {}, o = { ...DEF, ...a, ...b }; for (const k of ["own", "pin", "jobs"]) o[k] = { ...DEF[k], ...(a[k] || {}), ...(b[k] || {}) }; return o; }
  function hues(r) {
    const l = { rainbow: () => RAIN.map((h) => h + r.hue), near: () => RAIN.map((_, i) => r.hue + (i / 5 - .5) * r.spread), duo: () => RAIN.map((_, i) => (i < 3 ? r.hue + (i - 1) * 9 : r.hue + r.spread + (i - 4) * 9)), mono: () => RAIN.map(() => r.hue) }[r.rule](); return l.map((h, i) => (r.own[i] ? r.own[i][0] : wrap(h)));
  }
  const power = (r, i) => (r.own[i] ? r.own[i][1] : r.vivid);
  /* a place on the spectrum: 0 is the first colour, 5 the last, and after 5 it runs back to the first */
  function spot(r, p) { const h = hues(r), i = Math.floor(p) % 6, k = p - Math.floor(p), j = (i + 1) % 6; let d = near(h[i], h[j]); if (r.rule === "rainbow" && !r.own[i] && !r.own[j]) d = wrap(h[j] - h[i]); return [wrap(h[i] + d * k), power(r, i) * (1 - k) + power(r, j) * k]; }
  const tone = (r, p) => (r.rule === "mono" ? ((p % 6) - 2.5) * .045 : 0);

  function make(R, mode) {
    const r = flat(R, mode), t = T[mode], night = mode === "night", v = {}, checks = [], min = r.guard, pin = r.pin;
    const put = (name, c, on, lo = min, dir = 0) => { const was = worst(c, on), out = read(c, on, lo, dir); checks.push({ name, was, now: worst(out, on), moved: out !== c, need: lo }); return out; };
    /* ground: same steps of light, another hue, tint and depth */
    const g = {}; for (const [k, [L, C]] of Object.entries(t.ground)) { const text = /^(ink|dim|onsmoke|smokedim)$/.test(k), w = night ? clamp(1 - (L - .15) / .3, 0, 1) : clamp((L - .6) / .3, 0, 1); g[k] = hex(text ? L : L + r.gd * (night ? .15 : .06) * (r.gd < 0 && !night ? 1.6 : 1) * w, C * r.gt * (text && r.gt > 1 ? 1 / r.gt : 1), r.gh); }
    if (pin.bg) { const [L, C, h] = lch(pin.bg), b = lch(g.bg); for (const k of ["f0", "f3", "sunA", "under", "back", "x-tb"]) { const q = lch(g[k]); g[k] = hex(q[0] + (L - b[0]) * .9, C || q[1], h); } g.bg = pin.bg; } for (const [k, set] of [["panel", ["panel"]], ["lift", ["lift", "fa", "fb"]], ["edge", ["edge"]], ["ink", ["ink"]], ["dim", ["dim"]]]) if (pin[k]) set.forEach((x) => (g[x] = pin[k]));
    g.ink = put("Text", g.ink, [g.bg, g.panel, g.lift, g.fb, g.well], Math.max(min, 7)); g.dim = put("Quiet text", g.dim, [g.bg, g.panel, g.well, g.lift, g.f0, g["x-foot"]]);
    g.onsmoke = put("Text on the dock", night ? g.onsmoke : g.ink, [g.smoke, g.smoke2]); g.smokedim = put("Quiet text on the dock", night ? g.smokedim : g.dim, [g.smoke, g["x-foot"], g.well]); g["x-askink"] = put("Search field", night ? g.ink : hex(.97, .01, r.gh), [g["x-ask"], g["x-find"]]); g["x-askdim"] = put("Search hint", hex(.8, .04 * Math.min(1, r.gt), r.gh), [g["x-ask"], g["x-find"]]);
    Object.assign(v, g);
    /* the six */
    const H = hues(r), cols = H.map((h, i) => { const [L, C] = shape(t.six, h); return hex(L + r.light * .1 + tone(r, i), C * power(r, i), h); }); ["red", "amb", "yel", "grn", "blu", "vio"].forEach((k, i) => (v[k] = cols[i]));
    /* a colour per screen */
    const white = "#ffffff", black = hex(.16, .03 * Math.min(1, r.gt), r.gh), on = (c, name, lo = min) => { const a = ratio(white, c), b = ratio(black, c); return put(name, a >= lo || a > b ? white : black, [c], lo); };
    const job = (p, calm, name) => { const [h, pw] = spot(r, p), k = calm * pw, [job, jobt, deep, wash, band] = t.jobs.map((q, i) => { const [L, C] = shape(q, h); return hex(L + (i < 2 ? r.light * .07 : 0) + (i < 2 ? tone(r, p) * .6 : 0), C * (i === 3 ? Math.min(1, k) : k), h); });
      let J = pin["job:" + name] || job; let best = ratio(white, J) >= min ? white : ratio(black, J) >= min ? black : null; if (!best) { best = ratio(white, J) > ratio(black, J) ? white : black; J = read(J, [best], min); }
      const bt = ratio(white, band) >= ratio(black, band) ? white : black, B = pin["job:" + name] ? read(pin["job:" + name], [bt], min) : read(band, [bt], min);
      const ws = worst(g.ink, [wash]) >= min ? wash : read(wash, [g.ink], min, night ? -1 : 1);
      return { job: J, onjob: best, jobt: put("Coloured text, " + name, pin["job:" + name] || jobt, [g.panel, g.bg, g.lift, ws]), jobdeep: deep, wash: ws, band: B, onband: bt, js: J }; };
    const jobs = {}; for (const s of SCREENS) { const [p, c] = r.jobs[s]; jobs[s] = job(p, c, s); } const wsJobs = WSPOS.map((p) => (r.ws ? job(p, 1, "desktop") : jobs.desktop));
    /* apps: white on their book, and the best of black and white on their pane */
    for (const [a, p] of Object.entries(APPS)) { const [h, pw] = spot(r, p), [L, C] = shape(t.book, h), [l, c] = shape(t.pane, h); v["b-" + a] = read(hex(L + tone(r, p) * .8, C * pw, h), [white], Math.max(4.5, min), -1); const q = hex(l + tone(r, p), c * pw, h); v["t-" + a] = q; v["q-" + a] = ratio(white, q) > 3.4 ? white : ratio(black, q) > ratio(white, q) ? black : white; }
    checks.push({ name: "Book titles", was: 4.5, now: Math.min(...Object.keys(APPS).map((a) => ratio(white, v["b-" + a]))), need: min });
    /* good, attention and wrong keep their meaning in every theme */
    for (const [k, n] of [["nominal", "Good"], ["caution", "Attention"], ["critical", "Wrong"]]) v[k] = put(n, pin[k] || STATE[mode][k], [g.panel, g.bg, g.lift]);
    v.hot = v.critical; const ramp = (d, s) => `linear-gradient(${d},${["red", "amb", "yel", "grn", "blu", "vio"].map((k, i) => `var(--${k}) ${i ? 0 : 0} ${((i + 1) * 100 / 6).toFixed(1)}%`).join(",")})`; v.spec = ramp("90deg"); v["spec-v"] = ramp("180deg"); v.facet = `linear-gradient(${g.fa},${g.fb})`;
    const c = (h, L, C) => hex(L, C * r.vivid, h), s4 = (i) => cols[i], term = [g.well, v.critical, v.nominal, v.caution, s4(4), s4(5), v["t-foot"], g.dim, g.edge, s4(0), s4(3), s4(1), jobs.desktop.jobt, jobs.ai.jobt, jobs.windows.jobt, g.ink].map((x, i) => (i === 0 || i === 8 ? x : read(x, [g.well], 4.5)));
    return { vars: v, cols, hues: H, powers: H.map((_, i) => power(r, i)), jobs, wsJobs, checks, term, ground: g, r, js: { sunA: g.sunA, sunB: g.sunB, seg: g["x-g1"], secA: g.secA, secB: g.secB, hot: g.ink, gemA: g.gemA, gemB: g.gemB, cap: g.ink } };
  }

  /* ---------- starting points: AEROLITH's own eight schemes as recipes, and the one you picked ---------- */
  const P = (name, line, both, day = {}, night = {}) => ({ name, line, both, day, night });
  const PRESETS = [
    P("Prism", "six colours from one light", {}, { jobs: { windows: [4.02, .6], signal: [4.45, .72] } }),
    P("Limb", "mineral green, phosphor", { rule: "near", hue: 158, spread: 130, vivid: .9, gh: 205, gt: .55, jobs: { command: [3.4, 1], desktop: [1, 1], windows: [4.6, 1], systems: [2, 1], signal: [5, .9], routines: [0, 1], ai: [4, 1], settings: [3, .6] } }),
    P("Bathyal", "deep petrol, sea glass", { rule: "near", hue: 212, spread: 95, vivid: .95, gh: 205, gt: 1, jobs: { desktop: [1, 1], command: [3, 1], signal: [5, 1], routines: [0, .9], ai: [4.5, 1] } }),
    P("Corona", "indigo field, ion blue", { rule: "near", hue: 302, spread: 115, vivid: 1.05, gh: 274, gt: 1.15, jobs: { desktop: [1, 1], command: [1, 1], windows: [0, 1], systems: [2, 1], signal: [5, 1], routines: [4.4, 1], ai: [3, 1] } }),
    P("Cinder", "carbon brown, fired copper", { rule: "near", hue: 56, spread: 88, vivid: .95, gh: 48, gt: .75, jobs: { desktop: [2, 1], command: [2, 1], windows: [3.6, 1], systems: [5, .9], signal: [0, 1], routines: [4, 1], ai: [1, 1], settings: [3, .6] } }),
    P("Ferrite", "oxide red, rose alloy", { rule: "near", hue: 22, spread: 120, vivid: .9, gh: 352, gt: .8, jobs: { desktop: [2, 1], command: [2, 1], windows: [3.8, 1], systems: [4.8, .9], signal: [0, 1], routines: [4, 1], ai: [1, 1], settings: [1.6, .6] } }),
    P("Iris", "violet shale, lilac light", { rule: "duo", hue: 305, spread: 290, vivid: 1, gh: 302, gt: 1.15 }),
    P("Argent", "graphite, silver", { rule: "mono", hue: 225, vivid: .28, gh: 225, gt: .22 }),
    P("Lichen", "olive stone, living lime", { rule: "near", hue: 125, spread: 95, vivid: .95, gh: 118, gt: .75, jobs: { desktop: [3, 1], command: [3, 1], windows: [5, 1], systems: [4, 1], signal: [0, 1], routines: [1, 1], ai: [2, 1], settings: [3, .6] } }),
    P("Premix", "petrol amber, two-stroke blue", { rule: "duo", hue: 68, spread: 185, vivid: 1.1, gh: 250, gt: .5, jobs: { desktop: [1, 1], command: [4, 1], windows: [5, 1], systems: [0, 1], signal: [2, 1], routines: [1, 1], ai: [4, 1], settings: [4, .6] } }),
  ];
  const copy = (o) => JSON.parse(JSON.stringify(o));

  /* ---------- from a picture: its most used hues become the six, its quiet parts the ground ---------- */
  function fromPixels(d, name = "From a picture") {
    const bins = new Float64Array(36), str = new Float64Array(36); let gx = 0, gy = 0, gc = 0, n = 0, all = 0;
    for (let i = 0; i < d.length; i += 4) { if (d[i + 3] < 200) continue; const x = "#" + [d[i], d[i + 1], d[i + 2]].map((v) => v.toString(16).padStart(2, "0")).join(""), [L, C, h] = lch(x); all++; const w = C * (1 - Math.abs(L - .62)); if (C > .035 && L > .2) { bins[Math.floor(h / 10) % 36] += w; str[Math.floor(h / 10) % 36] += w * C; } if (L < .45 || C < .07) { const a = h * Math.PI / 180; gx += Math.cos(a) * C; gy += Math.sin(a) * C; gc += C; n++; } }
    const smooth = [...bins].map((v, i) => v + .5 * (bins[(i + 1) % 36] + bins[(i + 35) % 36])), total = smooth.reduce((a, b) => a + b, 0); let peaks = smooth.map((v, i) => [v, i]).filter(([v, i]) => v > total * .012 && v >= smooth[(i + 1) % 36] && v >= smooth[(i + 35) % 36]).sort((a, b) => b[0] - a[0]).slice(0, 6).map(([, i]) => i * 10 + 5);
    const gh = n ? wrap(Math.atan2(gy, gx) * 180 / Math.PI) : 293, gt = n ? clamp(gc / n / .05, .1, 1.3) : .2; if (!peaks.length) return { name, line: "read from a picture", both: { rule: "mono", hue: gh, vivid: .25, gh, gt: Math.min(gt, .3) }, day: {}, night: {} };
    peaks.sort((a, b) => a - b); while (peaks.length < 6) { const g = peaks.map((h, i) => [wrap(peaks[(i + 1) % peaks.length] - h) || 30, i]).filter(([w]) => w <= 180).sort((a, b) => b[0] - a[0])[0]; if (!g || g[0] < 12) { peaks.push(wrap(peaks.at(-1) + 14)); } else peaks.splice(g[1] + 1, 0, wrap(peaks[g[1]] + g[0] / 2)); }
    const c = str.reduce((a, b) => a + b, 0) / (bins.reduce((a, b) => a + b, 0) || 1), power = +clamp(c / .125, .45, 1.35).toFixed(2); return { name, line: "read from a picture", both: { rule: "rainbow", vivid: power, gh: Math.round(gh), gt: +gt.toFixed(2), own: Object.fromEntries(peaks.map((h, i) => [i, [Math.round(h), power]])) }, day: {}, night: {} };
  }
  const fromColour = (x, name) => { const [, C, h] = lch(x); return { name: name || "From " + x, line: "built from one colour", both: { rule: "near", hue: Math.round(h), spread: 110, vivid: +clamp(C / .125, .2, 1.4).toFixed(2), gh: Math.round(h), gt: +clamp(C / .15, .15, .9).toFixed(2), jobs: { desktop: [2.5, 1], command: [2.5, 1] } }, day: {}, night: {} }; };

  /* ---------- share a theme as a line of text; anything that is not a theme is refused ---------- */
  const code = (R) => "AERO1." + btoa(unescape(encodeURIComponent(JSON.stringify([R.name, R.both, R.day, R.night])))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  const NUM = { hue: [-360, 720], spread: [0, 360], vivid: [0, 1.6], light: [-1, 1], gh: [0, 360], gt: [0, 2], gd: [-1, 1], guard: [4.5, 7], ws: [0, 1] }, HEX = /^#[0-9a-f]{6}$/;
  function clean(o) { const r = {}; if (!o || typeof o !== "object" || Array.isArray(o)) throw 0; for (const k of Object.keys(o)) { const v = o[k], num = (x, a, b) => { if (typeof x !== "number" || !(x >= a && x <= b)) throw 0; return x; }; if (NUM[k]) r[k] = num(v, ...NUM[k]); else if (k === "rule" && Object.hasOwn(RULES, v)) r[k] = v; else if (k === "own") r[k] = Object.fromEntries(Object.entries(v).map(([i, a]) => { if (!/^[0-5]$/.test(i)) throw 0; return [i, [num(a[0], 0, 360), num(a[1], 0, 1.6)]]; })); else if (k === "jobs") r[k] = Object.fromEntries(Object.entries(v).map(([s, a]) => { if (!SCREENS.includes(s)) throw 0; return [s, [num(a[0], 0, 6), num(a[1], 0, 1.5)]]; })); else if (k === "pin") r[k] = Object.fromEntries(Object.entries(v).map(([s, x]) => { if (!/^(bg|panel|lift|edge|ink|dim|nominal|caution|critical|job:[a-z]+)$/.test(s) || !HEX.test(x)) throw 0; return [s, x]; })); else throw 0; } return r; }
  function decode(s) { try { s = s.trim(); if (!s.startsWith("AERO1.") || s.length > 6000) return null; const [n, a, b, c] = JSON.parse(decodeURIComponent(escape(atob(s.slice(6).replace(/-/g, "+").replace(/_/g, "/"))))); if (typeof n !== "string" || !n.trim()) return null; return { name: n.slice(0, 40), line: "from a code", both: clean(a), day: clean(b), night: clean(c) }; } catch { return null; } }

  const api = { make, flat, hues, spot, shape, lch, hex, ratio, read, PRESETS, RULES, SCREENS, DEF, fromPixels, fromColour, code, decode, copy, wrap, clamp };
  if (typeof module !== "undefined") module.exports = api; else root.THEME = api;
})(typeof window === "undefined" ? globalThis : window);
