/* PRISM: the lens ring, the beam that finds the focused station, and light split at every touch. */
(() => {
  const COL = ["#dc2a48", "#e98500", "#c9a800", "#0c9a66", "#1566dc", "#7132c8"], NS = "http://www.w3.org/2000/svg";
  const STEP = 5.3 / 64, HITA = .1, sparks = [];
  let facets = [], rays = [], pulses = [], ribbon, ang = null, vel = 0, sec = -1, eq = [], drawn = false;
  const el = (tag, attrs, parent) => { const e = document.createElementNS(NS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); parent.appendChild(e); return e; };
  const pol = (api, r, a) => (api.CX + Math.cos(a) * r).toFixed(1) + " " + (api.CY + Math.sin(a) * r).toFixed(1);
  const stationAngle = (api) => { const p = api.station(api.S.ws - 1); return Math.atan2(p.y - api.CY, p.x - api.CX); };

  function lens(api, svg) {
    const g = el("g", { "aria-hidden": "true" }, api.$(".f-ring", svg));
    facets = [];
    for (let i = 0; i < 64; i++) {
      const a = -2.65 + i * STEP, b = a + STEP * .9, quad = (r1, r2, t) => `M${pol(api, r1, a + t)}L${pol(api, r1, b - t)}L${pol(api, r2, b - t)}L${pol(api, r2, a + t)}Z`;
      el("path", { class: "px-in", d: quad(322, 335, .006) }, g);
      const face = el("path", { class: "px-face" + (i % 2 ? " odd" : ""), d: quad(335, 367, 0) }, g);
      el("path", { class: "px-top", d: quad(367, 379, .007) }, g);
      el("path", { class: "px-cut", d: `M${pol(api, 336, a)}L${pol(api, 366, b)}` }, g);
      el("path", { class: "px-edge", d: quad(322, 379, .003) }, g).style.fill = "none";
      const spec = el("g", { class: "px-spec" }, g);
      COL.forEach((c, k) => { const t = a + STEP * (.1 + k * .14); el("path", { d: `M${pol(api, 337 + k, t)}L${pol(api, 377 - k * 2, t + .004)}` }, spec).style.stroke = c; });
      facets.push({ a: (a + b) / 2, face, spec });
    }
  }
  /* which facets are bending light: where the beam enters, and above the focused station */
  function light(api) {
    const s = stationAngle(api);
    facets.forEach((f) => { const near = Math.abs(f.a - HITA) < .16 || Math.abs(f.a - s) < .14; f.spec.style.transitionDelay = (Math.abs(f.a - s) * .25).toFixed(2) + "s"; f.spec.classList.toggle("on", near); f.near = near; });
  }
  /* rays from the hit point to the top of the focused station; `a` is the station angle being shown */
  function aim(api, a, spread) {
    const hx = api.CX + Math.cos(HITA) * 350, hy = api.CY + Math.sin(HITA) * 350;
    const tx = api.CX + Math.cos(a) * api.SR, ty = api.CY + Math.sin(a) * api.SR - 36;
    const d = Math.hypot(tx - hx, ty - hy), nx = -(ty - hy) / d, ny = (tx - hx) / d;
    rays.forEach((r, k) => { const o = (k - 2.5) * spread, path = `M${hx} ${hy}L${(tx + nx * o).toFixed(1)} ${(ty + ny * o).toFixed(1)}`; r.setAttribute("d", path); pulses[k].setAttribute("d", path); });
  }
  function beam(api) {
    const svg = api.$(".field"), g = el("g", { class: "px-beam", "aria-hidden": "true" }, svg), hx = api.CX + Math.cos(HITA) * 350, hy = api.CY + Math.sin(HITA) * 350;
    ribbon = el("path", { class: "px-ribbon", d: `M916 28L934 28L${hx + 4} ${hy + 1}L${hx - 4} ${hy - 1}Z` }, g);
    pulses = [el("path", { class: "px-pulse in", d: `M925 28L${hx} ${hy}` }, g)];
    rays = COL.map((c) => { const r = el("path", { class: "px-ray" }, g); r.style.stroke = c; return r; });
    const inner = pulses[0]; pulses = COL.map(() => el("path", { class: "px-pulse" }, g)); pulses.in = inner;
    ang = stationAngle(api); vel = 0; aim(api, ang, 7);
  }
  /* the lock dial is the same lens, ground finer */
  function lockBeam(api) {
    const svg = api.$(".lfield"), g = el("g", { "aria-hidden": "true" }, svg), at = (r, a) => (538 + Math.cos(a) * r).toFixed(1) + " " + (529 + Math.sin(a) * r).toFixed(1), hit = -.6;
    for (let i = 0; i < 60; i++) {
      const a = i * Math.PI / 30 - Math.PI, b = a + .092, quad = (r1, r2) => `M${at(r1, a)}L${at(r1, b)}L${at(r2, b)}L${at(r2, a)}Z`;
      el("path", { class: "px-in", d: quad(314, 324) }, g); el("path", { class: "px-face" + (i % 2 ? " odd" : ""), d: quad(324, 346) }, g); el("path", { class: "px-top", d: quad(346, 356) }, g);
      el("path", { class: "px-cut", d: `M${at(325, a)}L${at(345, b)}` }, g);
      if (Math.abs((a + b) / 2 - hit) < .2) COL.forEach((c, k) => { el("path", { class: "px-ray", d: `M${at(325 + k, a + .012 + k * .013)}L${at(354 - k * 2, a + .016 + k * .013)}` }, g).style.stroke = c; });
    }
    const x = 538 + Math.cos(hit) * 340, y = 529 + Math.sin(hit) * 340;
    el("path", { class: "px-ribbon", d: `M880 0L900 0L${x + 4} ${y + 1}L${x - 4} ${y - 1}Z` }, svg);
    COL.forEach((c, k) => { el("path", { class: "px-ray", d: `M${x} ${y}L1037 ${500 + k * 15}` }, svg).style.stroke = c; });
    svg.appendChild(api.$(".l-hot", svg));
  }
  /* two fluted slabs: the four parked windows stand behind them, each flute a small cylinder lens */
  function hatch(api) {
    const hues = [["#d8a35a", "#a87328"], ["#68aa90", "#35765e"], ["#9a82c6", "#68509a"], ["#cf7c8a", "#9c4757"]];
    api.$$(".parked").forEach((r, i) => r.style.setProperty("--c", hues[i][1]));
    const wins = hues.map(([c, d], i) => `<i class="px-win" style="--c:${c};--d:${d};top:${16 + i * 75}px"></i>`).join("");
    api.$$(".leaf").forEach((leaf, side) => {
      const w = 331 / 22;
      let h = "";
      for (let k = 0; k < 11; k++) {
        const n = k + side * 11, left = n * w, shift = Math.sin(n * .7), mid = left + w / 2;
        /* mirrored about the flute's own centre, then slid by a slow sine */
        h += `<i class="px-flute" aria-hidden="true" style="left:${(k * 100) / 11}%"><i class="px-behind" style="left:${-left}px;transform-origin:${mid}px 0;transform:translate(${(shift * 7).toFixed(1)}px,${(shift * 6).toFixed(1)}px) scaleX(-1)">${wins}</i></i>`;
      }
      leaf.insertAdjacentHTML("afterbegin", h);
    });
  }
  const focused = (api) => { const w = api.S.windows.find((x) => x.ws === api.S.ws); api.$$(".reg").forEach((r) => r.classList.toggle("px-active", !!w && r.firstElementChild.textContent === w.title)); };
  const loads = (api) => api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => { const v = api.S.cores[i]; c.style.setProperty("--c", v > 60 ? COL[0] : v > 35 ? COL[1] : COL[3]); }));
  function music(api, t) { const b = api.bands(t); eq.forEach((e, i) => (e.style.transform = `scaleY(${Math.max(.14, b[i * 2]).toFixed(2)})`)); return b; }
  const split = (x, y, n = 1) => sparks.push({ x, y, t: 0, r: n, dir: Math.random() * 6.28 });

  window.LOOK = {
    render(api) {
      facets = []; rays = []; eq = []; sec = -1;
      const svg = api.$(".field");
      if (svg) { lens(api, svg); beam(api); light(api); } else lockBeam(api);
      hatch(api); loads(api); focused(api);
      const np = api.$(".playing");
      if (np) { const q = document.createElement("div"); q.className = "px-eq"; q.setAttribute("aria-hidden", "true"); q.innerHTML = Array.from({ length: 16 }, (_, i) => `<i style="--c:${COL[Math.floor(i * 6 / 16)]}"></i>`).join(""); np.appendChild(q); eq = [...q.children]; music(api, 2); }
      if (drawn) return; drawn = true;
      api.on((e) => {
        if (e.type === "workspace") { focused(api); light(api); if (api.reduced && rays.length) aim(api, (ang = stationAngle(api)), 7); }
        if (e.type === "second") loads(api);
        const k = document.getElementById("stage").getBoundingClientRect(), z = 1920 / k.width;
        if (api.reduced) return;
        if (e.type === "press") split((e.x - k.left) * z, (e.y - k.top) * z);
        if (e.type === "slide") { const b = e.el.getBoundingClientRect(); split((b.left + b.width * e.v - k.left) * z, (b.top + b.height / 2 - k.top) * z, .5); }
        if (e.type === "hatch") split(1132, 530, 2.6);
        if (e.type === "step") { const s = api.$$(".step,.act")[e.step - (e.of === 3 && api.S.screen === "ai" ? 1 : 0)]; if (s) { const b = s.getBoundingClientRect(); split((b.left - k.left) * z + 30, (b.top + b.height / 2 - k.top) * z, 1.4); } }
        if (e.type === "unlock" || e.type === "apply") split(1297, 640, 3);
      });
    },
    frame(t, dt, api) {
      if (rays.length && api.S.screen === "desktop" || api.S.screen === "notices") {
        const goal = stationAngle(api);
        vel += ((goal - ang) * 70 - vel * 11) * dt; ang += vel * dt;
        aim(api, ang, 6 + api.S.cpu / 16 + Math.sin(t * .8) * 1.6 + Math.abs(vel) * 7);
        pulses.forEach((p, k) => (p.style.strokeDashoffset = -((t * 46 + k * 11) % 640)));
        pulses.in.style.strokeDashoffset = -((t * 70) % 1040);
        const s = api.now().getSeconds();
        if (s !== sec && facets.length) { sec = s; facets.forEach((f, i) => f.face.classList.toggle("sec", i === s)); }
        const b = api.bands(t);
        for (let i = 12; i < 34; i++) { const f = facets[i]; if (f && !f.near) { f.spec.style.transitionDelay = "0s"; f.spec.classList.toggle("on", api.S.playing && b[i - 12] > .42); } }
      }
      if (eq.length) music(api, t);
      const x = api.front; if (!x) return;
      if (sparks.length || x.dirty) {
        x.clearRect(0, 0, api.W, api.H); x.lineWidth = 2.5;
        for (let i = sparks.length - 1; i >= 0; i--) {
          const s = sparks[i]; s.t += dt * 2.4; if (s.t >= 1) { sparks.splice(i, 1); continue; }
          const e = 1 - (1 - s.t) ** 3, r0 = (8 + e * 34) * s.r, r1 = r0 + (1 - s.t) * 26 * s.r;
          COL.forEach((c, k) => { x.strokeStyle = c; for (const d of [s.dir, s.dir + Math.PI]) { const a = d + (k - 2.5) * .11; x.beginPath(); x.moveTo(s.x + Math.cos(a) * r0, s.y + Math.sin(a) * r0); x.lineTo(s.x + Math.cos(a) * r1, s.y + Math.sin(a) * r1); x.stroke(); } });
        }
        x.dirty = sparks.length > 0;
      }
    },
    trace(x, w, h, d, key) {
      const c = { cpu: COL[4], mem: COL[5], net: COL[3], gpu: COL[1] }[key], px = (i) => i / (d.length - 1) * w, py = (v) => h - 8 - v / 100 * (h - 20);
      x.fillStyle = "#e4e1ee"; for (let i = 1; i < 4; i++) x.fillRect(0, i * h / 4, w, 2);
      x.fillStyle = c; x.globalAlpha = .45; d.forEach((v, i) => x.fillRect(px(i), py(v), 2, h - py(v))); x.globalAlpha = 1;
      x.strokeStyle = "#17142a"; x.lineWidth = 5; x.beginPath(); d.forEach((v, i) => x.lineTo(px(i), py(v))); x.stroke();
      x.fillStyle = c; x.fillRect(w - 14, py(d[d.length - 1]) - 10, 14, 20);
    },
    spectrum(x, w, h, b) {
      const s = w / b.length;
      b.forEach((v, i) => { const bh = Math.max(8, v * (h - 6)), px = i * s + 3; x.fillStyle = "#77719a"; x.fillRect(px, h - bh, s - 6, bh); x.fillStyle = "#4a4470"; x.fillRect(px + (s - 6) * .7, h - bh, (s - 6) * .3, bh); x.fillStyle = COL[Math.floor(i * 6 / b.length)]; x.fillRect(px, h - bh, s - 6, 9); });
    },
  };
})();
