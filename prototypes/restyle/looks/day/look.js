/* PRISM, second round: the cut ring, the beam that finds your workspace, the wave it breaks into, the gem on the lock screen.
   Nothing moves for nothing: light runs when you act, while music plays and once a second, and then it rests. */
(() => {
  const NIGHT = document.documentElement.dataset.look === "night", NS = "http://www.w3.org/2000/svg";
  const COL = NIGHT ? ["#ff5b78", "#ffa63a", "#f4d63e", "#3fdc9c", "#5c9cff", "#ab7dff"] : ["#e42d4d", "#f2921a", "#ecc31c", "#10a870", "#1f74ea", "#7a3bd9"];
  const BRIGHT = ["#ff5b78", "#ffa63a", "#f4d63e", "#3fdc9c", "#5c9cff", "#ab7dff"]; // for graphs, which sit behind smoked glass in both versions
  const APP = { code: 4, foot: 3, firefox: 1, files: 2, steam: 5, spotify: 3, krita: 0 };
  const STEP = 5.3 / 64, HITA = .1, sparks = [];
  let facets = [], rays = [], pulses = [], ang = null, vel = 0, sec = -1, eq = [], drawn = false, wave = null, energy = 0, phase = 0, run = 0, gem = null, flash = 0, chosen = new Set(), from = "", lastWs = 0, disc = [], levels = [], peaks = new Float32Array(32), peakT = 0;
  const el = (tag, attrs, parent) => { const e = document.createElementNS(NS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); parent.appendChild(e); return e; };
  const at = (x, y, r, a) => (x + Math.cos(a) * r).toFixed(1) + " " + (y + Math.sin(a) * r).toFixed(1);
  const mix = (a, b, k) => { const p = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)), A = p(a), B = p(b); return `rgb(${A.map((v, i) => Math.round(v + (B[i] - v) * k))})`; };
  const stationAngle = (api) => { const p = api.station(api.S.ws - 1); return Math.atan2(p.y - api.CY, p.x - api.CX); };

  /* ---------- the ring on the desktop ---------- */
  function lens(api, svg) {
    const g = el("g", { "aria-hidden": "true" }, api.$(".f-ring", svg)), P = (r, a) => at(api.CX, api.CY, r, a); facets = []; disc = [];
    for (let i = 0; i < 90; i++) { const a = i * Math.PI / 45, e = el("path", { class: "px-ray0", d: `M${api.CX} ${api.CY}L${P(317, a)}L${P(317, a + Math.PI / 45 + .004)}Z` }, g); disc.push({ a, e }); }
    sun(stationAngle(api));
    for (let i = 0; i < 64; i++) {
      const a = -2.65 + i * STEP, b = a + STEP * .9, quad = (r1, r2, t) => `M${P(r1, a + t)}L${P(r1, b - t)}L${P(r2, b - t)}L${P(r2, a + t)}Z`;
      el("path", { class: "px-in", d: quad(322, 335, .006) }, g);
      const face = el("path", { class: "px-face" + (i % 2 ? " odd" : ""), d: quad(335, 367, 0) }, g);
      el("path", { class: "px-top", d: quad(367, 379, .007) }, g); el("path", { class: "px-cut", d: `M${P(336, a)}L${P(366, b)}` }, g); el("path", { class: "px-edge", d: quad(322, 379, .003) }, g).style.fill = "none";
      const spec = el("g", { class: "px-spec" }, g);
      COL.forEach((c, k) => { const t = a + STEP * (.1 + k * .14); el("path", { d: `M${P(337 + k, t)}L${P(377 - k * 2, t + .004)}` }, spec).style.stroke = c; });
      facets.push({ a: (a + b) / 2, face, spec });
    }
  }
  /* the plate in the ring is cut like the sun: its two bright rays point at your workspace */
  function sun(at) { const A = NIGHT ? "#0f0d1c" : "#d5d1e2", B = NIGHT ? "#2c2850" : "#f8f7fc"; disc.forEach((d, i) => { const k = Math.abs(Math.cos(d.a - at)) ** 5; d.e.style.fill = mix(A, B, Math.min(1, k * .9 + (i % 2) * .09)); }); }
  /* the beam leaves light on every piece of glass it passes, which cools down after it */
  function trail(api, a, b) { const lo = Math.min(a, b), hi = Math.max(a, b); facets.forEach((f) => { if (f.a < lo || f.a > hi || f.near) return; setTimeout(() => { f.spec.style.transitionDelay = "0s"; f.spec.classList.add("on"); setTimeout(() => f.near || f.spec.classList.remove("on"), 160); }, Math.abs(f.a - a) * 130); }); }
  function light(api) { const s = stationAngle(api); facets.forEach((f) => { f.near = Math.abs(f.a - HITA) < .16 || Math.abs(f.a - s) < .14; f.spec.style.transitionDelay = (Math.abs(f.a - s) * .25).toFixed(2) + "s"; f.spec.classList.toggle("on", f.near); }); }
  function aim(api, a, spread) {
    const hx = api.CX + Math.cos(HITA) * 350, hy = api.CY + Math.sin(HITA) * 350, tx = api.CX + Math.cos(a) * api.SR, ty = api.CY + Math.sin(a) * api.SR - 2, d = Math.hypot(tx - hx, ty - hy), nx = -(ty - hy) / d, ny = (tx - hx) / d;
    rays.forEach((r, k) => { const o = (k - 2.5) * spread, path = `M${hx} ${hy}L${(tx + nx * o).toFixed(1)} ${(ty + ny * o).toFixed(1)}`; r.setAttribute("d", path); pulses[k].setAttribute("d", path); });
  }
  const ribbon = (g, x0, y0, w, x1, y1) => { el("path", { class: "px-glow", d: `M${x0 - w * 3} ${y0}L${x0 + w * 3} ${y0}L${x1 + 9} ${y1}L${x1 - 9} ${y1}Z` }, g); el("path", { class: "px-ribbon", d: `M${x0 - w} ${y0}L${x0 + w} ${y0}L${x1 + 4} ${y1}L${x1 - 4} ${y1}Z` }, g); };
  function beam(api) {
    const g = el("g", { class: "px-beam", "aria-hidden": "true" }, api.$(".field")), hx = api.CX + Math.cos(HITA) * 350, hy = api.CY + Math.sin(HITA) * 350; ribbon(g, 925, 28, 9, hx, hy);
    rays = COL.map((c) => { const r = el("path", { class: "px-ray" }, g); r.style.stroke = c; return r; }); pulses = COL.map(() => el("path", { class: "px-pulse" }, g)); ang = stationAngle(api); vel = 0; aim(api, ang, 7); still();
  }
  const still = () => pulses.forEach((p) => (p.style.opacity = 0));

  /* ---------- the same beam on top of a panel: it breaks and runs off as a wave ---------- */
  const X0 = 925, Y0 = 28, X1 = 1300, Y1 = 297;
  function crest(api) {
    const p = api.$(".deck .panel"); if (!p) return; const left = parseFloat(p.style.left), w = parseFloat(p.style.width), cut = X0 + (X1 - X0) * (237 - Y0) / (Y1 - Y0);
    ribbon(el("g", { class: "px-deck", "aria-hidden": "true" }, api.$(".field")), X0, Y0, 9, X1, Y1);
    const svg = document.createElementNS(NS, "svg"); svg.setAttribute("class", "px-wave"); svg.setAttribute("viewBox", `0 0 ${w} 110`); svg.setAttribute("aria-hidden", "true"); p.prepend(svg); api.$(".edge", p).after(svg);
    const x = X1 - left; el("path", { class: "base", d: `M28 60H${x}` }, svg);
    const bands = COL.map((c) => { const e = el("path", {}, svg); e.style.fill = c; return e; }); ribbon(svg, cut - left, 0, 5.6, x, 60); const pf = api.$(".pf", p); let foot = null; if (pf) { const f = document.createElementNS(NS, "svg"); f.setAttribute("class", "px-foot"); f.setAttribute("viewBox", `0 0 ${w} 16`); f.setAttribute("preserveAspectRatio", "none"); f.setAttribute("aria-hidden", "true"); foot = el("path", {}, f); pf.prepend(f); }
    wave = { bands, x, w: w - 6, full: w, foot }; roll();
  }
  function roll() {
    const { bands, x, w, full, foot } = wave, n = 44, L = w - x, line = [];
    for (let k = 0; k < 7; k++) { const pts = []; for (let i = 0; i <= n; i++) { const u = i / n, open = Math.min(1, u * 1.6), env = open * open * (3 - 2 * open); pts.push([x + L * u, 60 + (k - 3) * 3.5 * env + Math.sin(u * L / 62 - phase - k * .17) * (6 + energy * 3) * env]); } line.push(pts); }
    bands.forEach((b, k) => b.setAttribute("d", "M" + line[k].map((p) => p[0].toFixed(1) + " " + p[1].toFixed(1)).join("L") + "L" + line[k + 1].slice().reverse().map((p) => p[0].toFixed(1) + " " + p[1].toFixed(1)).join("L") + "Z"));
    if (foot) { let d = `M0 17`; for (let i = 0; i <= 60; i++) d += `L${(i * full / 60).toFixed(1)} ${(8 + Math.sin(i * full / 60 / 74 + phase * .8) * (3 + energy * 2.4)).toFixed(1)}`; foot.setAttribute("d", d + `L${full} 17Z`); }
  }

  /* ---------- the lock: a cut stone in a ring of sixty seconds ---------- */
  function stone(api) {
    const svg = api.$(".lfield"), X = 538, Y = 529, P = (r, a) => at(X, Y, r, a), g = el("g", { "aria-hidden": "true" }, svg), N = 20, D = Math.PI * 2 / N, poly = (...p) => "M" + p.join("L") + "Z";
    el("circle", { class: "lp-seat", cx: X, cy: Y, r: 366 }, g); const crown = [];
    for (let i = 0; i < N; i++) { const a = i * D - Math.PI / 2, add = (mid, tilt, ...p) => crown.push({ e: el("path", { class: "lp-gem", d: poly(...p) }, g), a: mid, tilt });
      add(a, .9, P(310, a - D / 2), P(310, a + D / 2), P(262, a)); add(a + D / 2, .45, P(262, a), P(310, a + D / 2), P(262, a + D), P(222, a + D / 2)); add(a, 0, P(222, a - D / 2), P(262, a), P(222, a + D / 2)); }
    el("path", { class: "lp-table", d: poly(...Array.from({ length: N }, (_, i) => P(222, (i + .5) * D - Math.PI / 2))) }, g);
    const secs = []; for (let i = 0; i < 60; i++) { const a = (i - .44) * Math.PI / 30 - Math.PI / 2, b = a + .88 * Math.PI / 30, q = (r1, r2) => poly(P(r1, a), P(r1, b), P(r2, b), P(r2, a)); const s = el("g", { class: "lp-s" }, g), f = el("path", { class: "lp-f", d: q(318, 360) }, s); el("path", { class: "lp-top", d: q(351, 360) }, s); el("path", { class: "lp-in", d: q(318, 324) }, s); secs.push({ s, f }); }
    el("circle", { cx: X, cy: Y, r: 366 }, g); el("circle", { cx: X, cy: Y, r: 313 }, g);
    const hit = -.6, x = X + Math.cos(hit) * 366, y = Y + Math.sin(hit) * 366;
    COL.forEach((c, k) => (el("path", { class: "px-fan", d: `M${x} ${y}L1037 ${462 + k * 22}V${484 + k * 22}Z` }, svg).style.fill = c)); ribbon(svg, 890, 0, 10, x, y);
    gem = { crown, secs, from: null }; shine(api);
  }
  /* seconds: the newest is white-hot, older ones cool down through the spectrum until the glass is clear again */
  function shine(api) {
    const s = api.now().getSeconds(), A = NIGHT ? "#2a2648" : "#eceaf4", B = NIGHT ? "#1d1a33" : "#d9d5e6", hot = NIGHT ? "#ffffff" : "#17142a", L = -2.2 + s * Math.PI / 30;
    gem.secs.forEach((e, i) => { const age = (s - i + 60) % 60, base = i % 2 ? A : B; e.s.style.transform = age < 7 && !flash ? `scale(${(1.045 - age * .0065).toFixed(4)})` : ""; e.f.style.fill = flash ? (flash < 0 ? COL[0] : COL[Math.floor(i / 10)]) : age === 0 ? hot : age <= 30 ? mix(COL[Math.floor((age - 1) / 5)], base.startsWith("#") ? base : A, Math.max(0, (age - 18) / 16)) : base; });
    const dark = NIGHT ? "#0d0b18" : "#c5bfd6", lite = NIGHT ? "#4d4780" : "#ffffff";
    gem.crown.forEach((c) => { const k = .5 + .5 * Math.cos(c.a - L + c.tilt); c.e.style.fill = mix(dark, lite, k * k * (3 - 2 * k)); });
  }

  /* ---------- hatch ---------- */
  function hatch(api) {
    const hues = [["#d8a35a", "#a87328"], ["#68aa90", "#35765e"], ["#9a82c6", "#68509a"], ["#cf7c8a", "#9c4757"]];
    api.$$(".parked").forEach((r, i) => r.style.setProperty("--c", hues[i][1]));
    const wins = hues.map(([c, d], i) => `<i class="px-win" style="--c:${c};--d:${d};top:${16 + i * 75}px"></i>`).join("");
    api.$$(".leaf").forEach((leaf, side) => { const w = 331 / 22; let h = ""; for (let k = 0; k < 11; k++) { const n = k + side * 11, left = n * w, shift = Math.sin(n * .7), mid = left + w / 2; h += `<i class="px-flute" aria-hidden="true" style="left:${(k * 100) / 11}%"><i class="px-behind" style="left:${-left}px;transform-origin:${mid}px 0;transform:translate(${(shift * 7).toFixed(1)}px,${(shift * 6).toFixed(1)}px) scaleX(-1)">${wins}</i></i>`; } leaf.insertAdjacentHTML("afterbegin", h); });
  }
  const focused = (api) => { const w = api.S.windows.find((x) => x.ws === api.S.ws); api.$$(".reg").forEach((r) => r.classList.toggle("px-active", !!w && r.firstElementChild.textContent === w.title)); };
  const loads = (api) => api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => { const v = api.S.cores[i]; c.style.setProperty("--c", (b.closest(".corebus") ? BRIGHT : COL)[v > 60 ? 0 : v > 35 ? 1 : 3]); }));
  function music(api, t) { const b = api.bands(t); eq.forEach((e, i) => (e.style.transform = `scaleY(${Math.max(.1, b[i * 2]).toFixed(2)})`)); }
  const split = (x, y, n = 1) => sparks.push({ x, y, t: 0, r: n, dir: Math.random() * 6.28 });
  function coat(host, cls) { if (getComputedStyle(host).position === "static") host.style.position = "relative"; host.classList.add("px-iso"); const s = document.createElement("s"); s.className = cls; s.setAttribute("aria-hidden", "true"); host.append(s); return s; }
  function pour(host, dir = 1) { if (!host?.isConnected || window.AERO.reduced || host.querySelector(":scope>.px-pour")) return; const s = coat(host, "px-pour"), i = document.createElement("s"); s.append(i); i.animate([{ transform: `translateX(${-dir * 130}%) skewX(-18deg)` }, { transform: `translateX(${dir * 130}%) skewX(-8deg)` }], { duration: 720, easing: "cubic-bezier(.4,.1,.5,1)" }).onfinish = () => s.remove(); }
  function cool(host) { if (!host?.isConnected || window.AERO.reduced) return; const s = coat(host, "px-cool"); s.animate([{ opacity: .6 }, { opacity: .22, offset: .35 }, { opacity: 0 }], { duration: 1500, easing: "ease-out" }).onfinish = () => s.remove(); }
  const picked = (api) => new Set(api.$$(".station.on,.sector.on,.routine.on,.cat.on,.scope.on,.result.sel"));
  function choose(api, quiet) { const now = picked(api); if (!quiet) { chosen.forEach((x) => now.has(x) || cool(x)); now.forEach((x) => chosen.has(x) || pour(x)); } chosen = now; }
  const specimen = (api, s) => { const e = api.$(".specimen"); if (!e) return; const p = { "--sb": s[2], "--sk": s[6], "--sg2": s[5] }; for (const k in p) e.style.setProperty(k, p[k]); };

  window.LOOK = {
    render(api) {
      const stay = from === api.S.screen; document.getElementById("stage").classList.toggle("same", stay); from = api.S.screen; levels = [];
      facets = []; rays = []; pulses = []; eq = []; sec = -1; wave = null; gem = null; flash = 0; energy = 1;
      const svg = api.$(".field"); if (svg) { lens(api, svg); light(api); api.$(".ground") ? beam(api) : crest(api); } else stone(api);
      hatch(api); loads(api); focused(api); specimen(api, api.S.schemes[api.S.scheme]); api.$$(".socket").forEach((s) => s.style.setProperty("--ac", BRIGHT[APP[s.dataset.app]]));
      const np = api.$(".playing"); if (np) { const q = document.createElement("div"); q.className = "px-eq"; q.setAttribute("aria-hidden", "true"); q.innerHTML = Array.from({ length: 14 }, (_, i) => `<i style="--c:${BRIGHT[Math.floor(i * 6 / 14)]}"></i>`).join(""); np.appendChild(q); eq = [...q.children]; music(api, 2); }
      api.$$(".sector").forEach((c) => { const hue = { code: 4, foot: 3, firefox: 1, files: 2, steam: 5, krita: 0 }, l = [...new Set(api.$$(".thumb", c).map((x) => Object.keys(hue).find((k) => x.classList.contains(k))))].filter(Boolean); if (l.length) c.style.setProperty("--cap", `linear-gradient(90deg,${l.map((k, i) => `${COL[hue[k]]} ${i * 100 / l.length}% ${(i + 1) * 100 / l.length}%`).join(",")})`); });
      if (api.S.screen === "signal") api.$$(".device").forEach((d) => { const s = api.$(".slider", d); if (s && /^\s*(Built-in speakers|Spotify)/.test(d.textContent)) { const u = document.createElement("u"); u.setAttribute("aria-hidden", "true"); s.append(u); levels.push({ u, s }); } });
      choose(api, true); if (!stay) lastWs = api.S.ws;
      if (drawn) return; drawn = true;
      api.on((e) => {
        const st = document.getElementById("stage"); if (e.type !== "second" && e.type !== "screen") { energy = Math.min(1.4, energy + .5); run = 1.6; }
        if (e.type === "workspace") { if (api.S.screen === "windows" && lastWs !== api.S.ws) { cool(api.$(`.sector[data-ws="${lastWs}"]`)); pour(api.$(".sector.on"), api.S.ws > lastWs ? 1 : -1); } if (facets.length && ang !== null && !api.reduced) { light(api); trail(api, ang, stationAngle(api)); sun(stationAngle(api)); } lastWs = api.S.ws; focused(api); light(api); st.style.setProperty("--step", api.S.ws - 1); if (api.reduced && rays.length) aim(api, (ang = stationAngle(api)), 7); st.classList.remove("split"); void st.offsetWidth; st.classList.add("split"); }
        if (e.type === "second") { loads(api); if (gem) shine(api); }
        if (e.type === "scheme") { specimen(api, e.scheme); pour(api.$(".specimen")); pour(api.$(".scheme.on")); }
        if (e.type === "workspace" || e.type === "select") choose(api); else if (e.type === "press") { if (!e.el.matches(".aperture,.station,.sector,.routine,.cat,.scope,.result,.scheme,.slider")) pour(e.el); } else if (e.type === "results" || e.type === "type") choose(api, true);
        if (e.type === "play") pour(api.$(".playing,.player"), api.S.playing ? 1 : -1); if (e.type === "ask") pour(api.$(".proposal")); if (e.type === "type") pour(e.el?.closest(".ask")); if (e.type === "deny") pour(api.$(".auth .ask"), -1); if (e.type === "step") pour(api.$$(".step,.act")[e.step - (e.of === 3 && api.S.screen === "ai" ? 1 : 0)]);
        if (gem && (e.type === "deny" || e.type === "unlock")) { flash = e.type === "deny" ? -1 : 1; shine(api); if (flash < 0) setTimeout(() => { flash = 0; gem && shine(api); }, 600); }
        const k = st.getBoundingClientRect(), z = 1920 / k.width; if (api.reduced) return;
        if (e.type === "press") split((e.x - k.left) * z, (e.y - k.top) * z);
        if (e.type === "type" && gem) { const a = (api.$("#pw").value.length * 5 - 15) * Math.PI / 30; split(538 + Math.cos(a) * 340, 529 + Math.sin(a) * 340, .9); }
        if (e.type === "slide") { const b = e.el.getBoundingClientRect(); split((b.left + b.width * e.v - k.left) * z, (b.top + b.height / 2 - k.top) * z, .5); }
        if (e.type === "hatch") split(1132, 530, 2.6);
        if (e.type === "step") { const s = api.$$(".step,.act")[e.step - (e.of === 3 && api.S.screen === "ai" ? 1 : 0)]; if (s) { const b = s.getBoundingClientRect(); split((b.left - k.left) * z + 30, (b.top + b.height / 2 - k.top) * z, 1.4); } }
        if (e.type === "unlock" || e.type === "apply") split(1297, 640, 3);
      });
    },
    frame(t, dt, api) {
      if (rays.length) {
        const goal = stationAngle(api), busy = Math.abs(goal - ang) > .001 || Math.abs(vel) > .01; run = Math.max(0, run - dt);
        if (busy) { vel += ((goal - ang) * 70 - vel * 11) * dt; ang += vel * dt; aim(api, ang, 7.5 + Math.abs(vel) * 7); }
        if (run > 0) pulses.forEach((p, k) => { p.style.opacity = Math.min(1, run); p.style.strokeDashoffset = -((t * 150 + k * 11) % 640); }); else if (pulses[0].style.opacity !== "0") still();
        const s = api.now().getSeconds(); if (s !== sec) { sec = s; facets.forEach((f, i) => { const age = (s - i + 64) % 64; f.face.classList.toggle("sec", age === 0); f.face.style.fill = age && age < 13 ? mix(COL[Math.floor((age - 1) / 2)], NIGHT ? "#2b2749" : "#f1f0f7", age / 15) : ""; }); }
        const b = api.bands(t); for (let i = 12; i < 34; i++) { const f = facets[i]; if (!f.near) { const on = api.S.playing && b[i - 12] > .42; if (on !== f.on) { f.on = on; f.spec.style.transitionDelay = "0s"; f.spec.classList.toggle("on", on); } } }
      }
      if (wave && !api.reduced) { const hold = api.S.screen === "signal" && api.S.playing ? .45 : 0; if (energy > hold + .004 || hold) { energy += (hold - energy) * Math.min(1, dt * 1.1); phase += dt * 5.2 * energy; roll(); } }
      if (eq.length && api.S.playing) music(api, t);
      if (levels.length) { const b = api.bands(t), v = api.S.playing ? Math.min(1, (b[1] + b[4] + b[7]) / 1.6) : 0; levels.forEach((l) => (l.u.style.transform = `scaleX(${(v * (parseFloat(getComputedStyle(l.s).getPropertyValue("--v")) || 0)).toFixed(3)})`)); }
      const x = api.front; if (!x || !(sparks.length || x.dirty)) return;
      x.clearRect(0, 0, api.W, api.H); x.lineWidth = 2.5;
      for (let i = sparks.length - 1; i >= 0; i--) {
        const s = sparks[i]; s.t += dt * 2.4; if (s.t >= 1) { sparks.splice(i, 1); continue; }
        const e = 1 - (1 - s.t) ** 3, r0 = (8 + e * 34) * s.r, r1 = r0 + (1 - s.t) * 26 * s.r;
        COL.forEach((c, k) => { x.strokeStyle = c; for (const d of [s.dir, s.dir + Math.PI]) { const a = d + (k - 2.5) * .11; x.beginPath(); x.moveTo(s.x + Math.cos(a) * r0, s.y + Math.sin(a) * r0); x.lineTo(s.x + Math.cos(a) * r1, s.y + Math.sin(a) * r1); x.stroke(); } });
      }
      x.dirty = sparks.length > 0;
    },
    /* graphs: a bright line on dark glass, with its colour standing below it in thin cuts */
    trace(x, w, h, d, key) {
      const c = BRIGHT[{ cpu: 4, mem: 5, net: 3, gpu: 1 }[key]], px = (i) => i / (d.length - 1) * (w - 18), py = (v) => h - 10 - v / 100 * (h - 30), line = () => { x.beginPath(); d.forEach((v, i) => x.lineTo(px(i), py(v))); };
      x.fillStyle = "#ffffff1a"; for (let i = 1; i < 4; i++) x.fillRect(0, i * h / 4, w, 2);
      const g = x.createLinearGradient(0, h * .3, 0, h); g.addColorStop(0, c + "e6"); g.addColorStop(1, c + "59"); x.fillStyle = g; line(); x.lineTo(px(d.length - 1), h); x.lineTo(0, h); x.fill();
      x.fillStyle = "#0a081240"; for (let i = 0; i < w; i += 16) x.fillRect(i, 0, 4, h);
      x.lineJoin = "round"; x.strokeStyle = c + "50"; x.lineWidth = 14; line(); x.stroke(); x.strokeStyle = c; x.lineWidth = 6; line(); x.stroke();
      x.fillStyle = "#fff"; x.beginPath(); x.roundRect(px(d.length - 1) - 6, py(d[d.length - 1]) - 14, 12, 28, 4); x.fill();
    },
    spectrum(x, w, h, b, t) {
      const s = w / b.length, n = 20, ch = h / n, dt = Math.min(.05, Math.max(0, t - peakT)); peakT = t; // the white caps stay up for a moment and then fall
      b.forEach((v, i) => { peaks[i] = Math.max(v, peaks[i] - dt * .42); const on = Math.max(1, Math.round(v * n)), top = Math.max(on, Math.round(peaks[i] * n)), c = BRIGHT[Math.floor(i * 6 / b.length)]; for (let k = 0; k < n; k++) { x.fillStyle = k < on ? c : k === top ? "#fff" : "#ffffff12"; x.beginPath(); x.roundRect(i * s + 2, h - (k + 1) * ch + 2, s - 4, ch - 4, 3); x.fill(); } });
    },
  };
})();
