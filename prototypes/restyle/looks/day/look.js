/* PRISM, second round: the cut ring, the light it drops on the dial at your workspace, the bookshelf, the gem on the lock screen.
   Nothing moves for nothing: light runs when you act, while music plays and once a second, and then it rests. */
(() => {
  const LOOKID = document.documentElement.dataset.look, R3 = /[345]/.test(LOOKID), NS = "http://www.w3.org/2000/svg";
  let NIGHT = LOOKID.startsWith("night");
  /* round 3 (R3) keeps this drawing code but moves longer, all at one pace, and in muted colours */
  const SOFT = NIGHT ? ["#d9697e", "#d99c5a", "#cbb95f", "#5dbb95", "#7199d8", "#9d85d6"] : ["#bd5568", "#c98a43", "#bda13f", "#4b9578", "#4a7abd", "#7b5bb2"], GLIDE = "cubic-bezier(.3,.1,.2,1)";
  let COL = R3 ? SOFT : NIGHT ? ["#ff5b78", "#ffa63a", "#f4d63e", "#3fdc9c", "#5c9cff", "#ab7dff"] : ["#e42d4d", "#f2921a", "#ecc31c", "#10a870", "#1f74ea", "#7a3bd9"];
  let BRIGHT = R3 ? SOFT : ["#ff5b78", "#ffa63a", "#f4d63e", "#3fdc9c", "#5c9cff", "#ab7dff"]; // for graphs, which sit behind smoked glass in both versions
  /* the neutral tints that are drawn from here; round 4 replaces them, and the colours above, through LOOK.tint */
  let N = NIGHT ? { sunA: "#0f0d1c", sunB: "#2c2850", seg: "#2b2749", secA: "#2a2648", secB: "#1d1a33", hot: "#ffffff", gemA: "#0d0b18", gemB: "#4d4780" } : { sunA: "#d5d1e2", sunB: "#f8f7fc", seg: "#f1f0f7", secA: "#eceaf4", secB: "#d9d5e6", hot: "#17142a", gemA: "#c5bfd6", gemB: "#ffffff" };
  const APP = { code: 4, foot: 3, firefox: 1, files: 2, steam: 5, spotify: 3, krita: 0 };
  const STEP = 5.3 / 64, sparks = [];
  let facets = [], spill = null, ang = null, vel = 0, sec = -1, eq = [], drawn = false, wave = null, energy = 0, phase = 0, gem = null, flash = 0, chosen = new Set(), from = "", lastWs = 0, disc = [], levels = [], peaks = new Float32Array(32), peakT = 0;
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
  function sun(at) { const A = N.sunA, B = N.sunB; disc.forEach((d, i) => { const k = Math.abs(Math.cos(d.a - at)) ** 5; d.e.style.fill = mix(A, B, Math.min(1, k * .9 + (i % 2) * .09)); }); }
  /* the beam leaves light on every piece of glass it passes, which cools down after it */
  function trail(api, a, b) { const lo = Math.min(a, b), hi = Math.max(a, b); facets.forEach((f) => { if (f.a < lo || f.a > hi || f.near) return; setTimeout(() => { f.spec.style.transitionDelay = "0s"; f.spec.classList.add("on"); setTimeout(() => f.near || f.spec.classList.remove("on"), R3 ? 320 : 160); }, Math.abs(f.a - a) * (R3 ? 340 : 130)); }); }
  function light(api) { const s = stationAngle(api); facets.forEach((f) => { f.near = Math.abs(f.a - s) < .18; f.spec.style.transitionDelay = (Math.abs(f.a - s) * .25).toFixed(2) + "s"; f.spec.classList.toggle("on", f.near); }); }
  /* light falls through the glass at your workspace and lies on the dial: six soft colours that fade before they reach the words */
  function fall(api) {
    spill = el("g", { class: "px-fall", "aria-hidden": "true" }, api.$(".f-ring")); const cx = api.CX, cy = api.CY;
    COL.forEach((c, k) => { const g = el("linearGradient", { id: "fall" + k, gradientUnits: "userSpaceOnUse", x1: cx + 318, x2: cx + 128, y1: 0, y2: 0 }, spill); [[0, .95], [.28, .55], [.52, .14], [.68, 0]].forEach(([o, a]) => el("stop", { offset: o, "stop-color": c, "stop-opacity": a }, g));
      const y = (q, w) => (cy + (q - 3) * w).toFixed(1); el("path", { d: `M${cx + 318} ${y(k, 16)}V${y(k + 1, 16)}L${cx + 128} ${y(k + 1, 30)}V${y(k, 30)}Z`, style: `fill:url(#fall${k});stroke:none` }, spill); });
    ang = stationAngle(api); vel = 0; turn(api);
  }
  const turn = (api) => { const v = Math.min(1, Math.abs(vel) * .12); spill.setAttribute("transform", `rotate(${(ang * 180 / Math.PI).toFixed(2)} ${api.CX} ${api.CY})`); spill.style.opacity = (1 - v * .45).toFixed(2); };

  /* ---------- the wave along the head of a panel ---------- */
  function crest(api) {
    const p = api.$(".deck .panel, .auth"); if (!p) return; const w = p.offsetWidth;
    const svg = document.createElementNS(NS, "svg"); svg.setAttribute("class", "px-wave"); svg.setAttribute("viewBox", `0 0 ${w} 110`); svg.setAttribute("aria-hidden", "true"); p.prepend(svg);
    const x = 0;
    const bands = COL.map((c) => { const e = el("path", {}, svg); e.style.fill = c; return e; }); const pf = api.$(".pf", p); let foot = null; if (pf) { const f = document.createElementNS(NS, "svg"); f.setAttribute("class", "px-foot"); f.setAttribute("viewBox", `0 0 ${w} 16`); f.setAttribute("preserveAspectRatio", "none"); f.setAttribute("aria-hidden", "true"); foot = el("path", {}, f); pf.prepend(f); }
    wave = { bands, x, w: w - 6, full: w, foot }; roll();
  }
  function roll() {
    const { bands, x, w, full, foot } = wave, n = 110, L = w - x, line = [];
    for (let k = 0; k < 7; k++) { const pts = []; for (let i = 0; i <= n; i++) { const u = i / n, open = Math.min(1, .22 + u * 1.3), env = open * open * (3 - 2 * open); pts.push([x + L * u, 60 + (k - 3) * 3.5 * env + Math.sin(u * L / 62 - phase - k * .17) * (6 + energy * 3) * env]); } line.push(pts); }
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
    gem = { crown, secs, from: null }; shine(api);
  }
  /* seconds: the newest is white-hot, older ones cool down through the spectrum until the glass is clear again */
  function shine(api) {
    const s = api.now().getSeconds(), A = N.secA, B = N.secB, hot = N.hot, L = -2.2 + s * Math.PI / 30;
    gem.secs.forEach((e, i) => { const age = (s - i + 60) % 60, base = i % 2 ? A : B; e.s.style.transform = age < 7 && !flash ? `scale(${(1.045 - age * .0065).toFixed(4)})` : ""; e.f.style.fill = flash ? (flash < 0 ? COL[0] : COL[Math.floor(i / 10)]) : age === 0 ? hot : age <= 30 ? mix(COL[Math.floor((age - 1) / 5)], base.startsWith("#") ? base : A, Math.max(0, (age - 18) / 16)) : base; });
    const dark = N.gemA, lite = N.gemB;
    gem.crown.forEach((c) => { const k = .5 + .5 * Math.cos(c.a - L + c.tilt); c.e.style.fill = mix(dark, lite, k * k * (3 - 2 * k)); });
  }

  /* ---------- the hatch is a bookshelf: open windows stand on it, parked ones lie below, and the case slides apart like a secret door ---------- */
  function shelf(api) {
    const hue = (app) => `--c:var(--b-${app})`, name = (t) => t.split(" — ")[0], wins = [...api.S.windows].sort((a, b) => a.ws - b.ws), icon = (app) => api.$(`.socket[data-app="${app}"] .ic`)?.outerHTML || "";
    api.$$(".leaf").forEach((leaf, side) => {
      const half = Math.ceil(wins.length / 2), up = wins.slice(side * half, side * half + half), low = api.S.parked.slice(side * 2, side * 2 + 2);
      leaf.insertAdjacentHTML("afterbegin", `<i class="bs-row" data-extra>${up.map((x, i) => `<i class="bs-book" data-ws="${x.ws}" title="${x.title}, workspace ${x.ws}" style="${hue(x.app)};height:${200 - ((i * 7 + side * 5) % 4) * 7}px;--i:${i + side * half}"><b>${x.ws}</b><span>${name(x.title)}</span>${icon(x.app)}</i>`).join("")}</i><i class="bs-board"></i><i class="bs-pile" data-extra>${low.map((x, i) => `<i class="bs-flat" style="${hue(x[0])};margin-${i ? "right" : "left"}:${6 + side * 4}px">${icon(x[0])}<span>${x[1]}</span></i>`).join("")}</i>`);
    });
    /* a click on a book goes to the workspace its window is on; a click anywhere else still opens the scratch space */
    api.$(".aperture").addEventListener("click", (e) => { const b = e.target.closest(".bs-book"); if (!b || api.$(".hatch-open")) return; e.stopPropagation(); api.$$(".station")[b.dataset.ws - 1].click(); });
    stand(api);
  }
  const stand = (api) => api.$$(".bs-book").forEach((b) => b.classList.toggle("now", +b.dataset.ws === api.S.ws));
  const focused = (api) => { const w = api.S.windows.find((x) => x.ws === api.S.ws); api.$$(".reg").forEach((r) => r.classList.toggle("px-active", !!w && r.firstElementChild.textContent === w.title)); };
  const loads = (api) => api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => { const v = api.S.cores[i]; c.style.setProperty("--c", (b.closest(".corebus") ? BRIGHT : COL)[v > 60 ? 0 : v > 35 ? 1 : 3]); }));
  function music(api, t) { const b = api.bands(t); eq.forEach((e, i) => (e.style.transform = `scaleY(${Math.max(.1, b[i * 2]).toFixed(2)})`)); }
  const split = (x, y, n = 1) => R3 || sparks.push({ x, y, t: 0, r: n, dir: Math.random() * 6.28 });
  function coat(host, cls) { if (getComputedStyle(host).position === "static") host.style.position = "relative"; host.classList.add("px-iso"); const s = document.createElement("s"); s.className = cls; s.setAttribute("aria-hidden", "true"); host.append(s); return s; }
  function pour(host, dir = 1) { if (!host?.isConnected || window.AERO.reduced || host.querySelector(":scope>.px-pour")) return; const s = coat(host, "px-pour"), i = document.createElement("s"); s.append(i); i.animate([{ transform: `translateX(${-dir * 130}%) skewX(-18deg)` }, { transform: `translateX(${dir * 130}%) skewX(-8deg)` }], R3 ? { duration: 1200, easing: GLIDE } : { duration: 720, easing: "cubic-bezier(.4,.1,.5,1)" }).onfinish = () => s.remove(); }
  function cool(host) { if (!host?.isConnected || window.AERO.reduced) return; const s = coat(host, "px-cool"); s.animate([{ opacity: .6 }, { opacity: .22, offset: .35 }, { opacity: 0 }], { duration: R3 ? 1200 : 1500, easing: "ease-out" }).onfinish = () => s.remove(); }
  const picked = (api) => new Set(api.$$(".station.on,.sector.on,.routine.on,.cat.on,.scope.on,.result.sel"));
  function choose(api, quiet) { const now = picked(api); if (!quiet) { chosen.forEach((x) => now.has(x) || cool(x)); now.forEach((x) => chosen.has(x) || pour(x)); } chosen = now; }
  const specimen = (api, s) => { const e = api.$(".specimen"); if (!e) return; const p = { "--sb": s[2], "--sk": s[6], "--sg2": s[5] }; for (const k in p) e.style.setProperty(k, p[k]); };

  /* new colours on a running screen: everything that was drawn with the old ones is painted again, without rebuilding the page */
  function tint(api, night, cols, neutrals) {
    NIGHT = night; COL = BRIGHT = cols; N = neutrals; if (!api) return;
    facets.forEach((f) => [...f.spec.children].forEach((p, k) => (p.style.stroke = COL[k]))); sec = -1; if (spill) { spill.querySelectorAll("linearGradient").forEach((g, k) => [...g.children].forEach((s) => s.setAttribute("stop-color", COL[k]))); sun(stationAngle(api)); }
    wave?.bands.forEach((b, k) => (b.style.fill = COL[k])); eq.forEach((e, i) => e.style.setProperty("--c", BRIGHT[Math.floor(i * 6 / 14)])); loads(api); if (gem) shine(api); api.$$(".socket").forEach((s) => s.style.setProperty("--ac", BRIGHT[APP[s.dataset.app]]));
  }

  window.LOOK = {
    tint,
    render(api) {
      const stay = from === api.S.screen; document.getElementById("stage").classList.toggle("same", stay); from = api.S.screen; levels = [];
      facets = []; spill = null; eq = []; sec = -1; wave = null; gem = null; flash = 0; energy = 1;
      const svg = api.$(".field"); if (svg) { lens(api, svg); light(api); fall(api); } else stone(api); crest(api);
      if (api.$(".leaf")) shelf(api); loads(api); focused(api); specimen(api, api.S.schemes[api.S.scheme]); api.$$(".socket").forEach((s) => s.style.setProperty("--ac", BRIGHT[APP[s.dataset.app]]));
      const np = api.$(".playing"); if (np) { const q = document.createElement("div"); q.className = "px-eq"; q.setAttribute("aria-hidden", "true"); q.innerHTML = Array.from({ length: 14 }, (_, i) => `<i style="--c:${BRIGHT[Math.floor(i * 6 / 14)]}"></i>`).join(""); np.appendChild(q); eq = [...q.children]; music(api, 2); }
      api.$$(".sector").forEach((c) => { const hue = { code: 4, foot: 3, firefox: 1, files: 2, steam: 5, krita: 0 }, l = [...new Set(api.$$(".thumb", c).map((x) => Object.keys(hue).find((k) => x.classList.contains(k))))].filter(Boolean); if (l.length) c.style.setProperty("--cap", `linear-gradient(90deg,${l.map((k, i) => `${COL[hue[k]]} ${i * 100 / l.length}% ${(i + 1) * 100 / l.length}%`).join(",")})`); });
      if (api.S.screen === "signal") api.$$(".device").forEach((d) => { const s = api.$(".slider", d); if (s && /^\s*(Built-in speakers|Spotify)/.test(d.textContent)) { const u = document.createElement("u"); u.setAttribute("aria-hidden", "true"); s.append(u); levels.push({ u, s }); } });
      choose(api, true); if (!stay) lastWs = api.S.ws;
      if (drawn) return; drawn = true;
      api.on((e) => {
        const st = document.getElementById("stage"); if (e.type !== "second" && e.type !== "screen") { energy = Math.min(1.4, energy + .5); }
        if (e.type === "workspace") { if (api.S.screen === "windows" && lastWs !== api.S.ws) { cool(api.$(`.sector[data-ws="${lastWs}"]`)); pour(api.$(".sector.on"), api.S.ws > lastWs ? 1 : -1); } if (facets.length && ang !== null && !api.reduced) { light(api); trail(api, ang, stationAngle(api)); sun(stationAngle(api)); } lastWs = api.S.ws; focused(api); stand(api); light(api); st.style.setProperty("--step", api.S.ws - 1); if (api.reduced && spill) { ang = stationAngle(api); turn(api); } st.classList.remove("split"); void st.offsetWidth; st.classList.add("split"); }
        if (e.type === "second") { loads(api); if (gem) shine(api); }
        if (e.type === "scheme") { specimen(api, e.scheme); pour(api.$(".specimen")); pour(api.$(".scheme.on")); }
        if (e.type === "workspace" || e.type === "select") choose(api); else if (e.type === "press") { if (!e.el.closest("[data-quiet]") && !e.el.matches(".aperture,.station,.sector,.routine,.cat,.scope,.result,.scheme,.slider")) pour(e.el); } else if (e.type === "results" || e.type === "type") choose(api, true);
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
      if (spill) {
        const goal = stationAngle(api); if (Math.abs(goal - ang) > .001 || Math.abs(vel) > .01) { vel += ((goal - ang) * (R3 ? 22 : 70) - vel * (R3 ? 9.4 : 11)) * dt; ang += vel * dt; turn(api); }
        const s = api.now().getSeconds(); if (s !== sec) { sec = s; facets.forEach((f, i) => { const age = (s - i + 64) % 64; f.face.classList.toggle("sec", age === 0); f.face.style.fill = age && age < 13 ? mix(COL[Math.floor((age - 1) / 2)], N.seg, age / 15) : ""; }); }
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
      b.forEach((v, i) => { peaks[i] = Math.max(v, peaks[i] - dt * .42); const on = Math.max(1, Math.round(v * n)), top = Math.max(on, Math.round(peaks[i] * n)), c = BRIGHT[Math.floor(i * 6 / b.length)]; for (let k = 0; k < n; k++) { x.fillStyle = k < on ? c : k === top ? (R3 && !NIGHT ? "#17142a" : "#fff") : R3 && !NIGHT ? "#17142a12" : "#ffffff12"; x.beginPath(); x.roundRect(i * s + 2, h - (k + 1) * ch + 2, s - 4, ch - 4, 3); x.fill(); } });
    },
  };
})();
