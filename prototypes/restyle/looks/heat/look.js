(() => {
  // Temper colours in their one true order, cool to hot. Below .14 the steel is bare.
  const T = [[0, 166, 159, 148], [.13, 166, 159, 148], [.27, 219, 178, 88], [.41, 172, 106, 48], [.56, 146, 48, 118], [.72, 40, 76, 168], [.9, 150, 196, 218]];
  const temper = (v, a = 1) => { let i = 1; while (i < T.length - 1 && v > T[i][0]) i++; const p = T[i - 1], q = T[i], k = Math.max(0, Math.min(1, (v - p[0]) / (q[0] - p[0]))); return `rgba(${[1, 2, 3].map((j) => Math.round(p[j] + (q[j] - p[j]) * k))},${a})`; };
  const NS = "http://www.w3.org/2000/svg";
  const el = (parent, tag, attrs) => { const e = document.createElementNS(NS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); parent.appendChild(e); return e; };
  let segs = [], blooms = [], torch = 0, torchAt = 0, lastRing = -1, dirty = false;

  const arc = (x, y, r, a, b) => `M${x + Math.cos(a) * r} ${y + Math.sin(a) * r}A${r} ${r} 0 ${b - a > Math.PI ? 1 : 0} 1 ${x + Math.cos(b) * r} ${y + Math.sin(b) * r}`;
  // Brush grain: hairline circles over the band, so the tint sits in the metal and not on it.
  function brush(parent, x, y, r0, r1) {
    const g = el(parent, "g", { class: "brush", "aria-hidden": "true" });
    for (let r = r0, i = 0; r < r1; r += 2.3, i++) el(g, "circle", { cx: x, cy: y, r, style: `stroke:${i % 2 ? "#fff" : "#2a251e"};stroke-opacity:${(.06 + ((i * 37) % 11) / 55).toFixed(2)};stroke-width:1;stroke-dasharray:${90 + (i * 53) % 210} ${3 + (i * 7) % 19}` });
    return g;
  }
  // A stacked TIG bead: overlapping coins along a circle.
  function bead(parent, x, y, r, a, b, size = 3.8) {
    const g = el(parent, "g", { class: "bead", "aria-hidden": "true" }), step = size * .95 / r;
    for (let t = a; t <= b; t += step) el(g, "circle", { cx: (x + Math.cos(t) * r).toFixed(1), cy: (y + Math.sin(t) * r).toFixed(1), r: size });
  }
  function paintRing(t, api) {
    const c = api.S.cores, n = segs.length;
    segs.forEach((s, i) => {
      const p = i / (n - 1) * 7, a = Math.floor(p), k = (1 - Math.cos((p - a) * Math.PI)) / 2;
      let v = (c[a] * (1 - k) + c[Math.min(7, a + 1)] * k) / 100 * 1.18 + .015 + .035 * Math.sin(t * .6 + i * .33);
      if (torch > 0) { const ang = -2.65 + i * 5.3 / 64; v += torch * Math.exp(-(((ang - torchAt) / .34) ** 2)) * .9; }
      s.style.stroke = temper(Math.min(.95, v));
    });
  }
  const tintCores = (api) => api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => c.style.setProperty("--tc", temper(Math.max(.2, api.S.cores[i] / 100 * 1.15)))));
  const spot = (x, y) => { const r = document.getElementById("stage").getBoundingClientRect(), k = 1920 / r.width; return [(x - r.left) * k, (y - r.top) * k]; };
  const bloom = (x, y, size = 110, heat = .92) => blooms.push({ x, y, size, heat, t: performance.now() });
  const mid = (e) => { const r = e.getBoundingClientRect(); return spot(r.left + r.width / 2, r.top + r.height / 2); };

  window.LOOK = {
    render(api) {
      const { CX, CY, R, S } = api, stage = document.getElementById("stage"), field = api.$(".field");
      segs = [];
      if (field) {
        const ring = api.$(".f-ring", field); segs = api.$$(".f-seg", ring);
        const under = ring.firstElementChild;
        const face = el(ring, "circle", { class: "face", cx: CX, cy: CY, r: R * .875 }); ring.insertBefore(face, under);
        brush(ring, CX, CY, R * .905, R * 1.005);
        brush(ring, CX, CY, R * .32, R * .87).classList.add("faint");
        bead(ring, CX, CY, R * .893, -2.9, 2.8); bead(ring, CX, CY, R * 1.022, -2.9, 2.8);
        if (!field.nextElementSibling.matches(".sheen")) { const d = document.createElement("div"); d.className = "sheen"; d.setAttribute("aria-hidden", "true"); d.style.animationDelay = `-${api.now().getSeconds()}s`; field.after(d); }
      }
      const lock = api.$(".lfield");
      if (lock) {
        const x = 538, y = 529;
        el(lock, "circle", { class: "lband", cx: x, cy: y, r: 303 });
        for (let i = 0; i < 64; i++) { const a = -2.65 + i * 5.3 / 64; segs.push(el(lock, "path", { class: "lseg", d: arc(x, y, 303, a, a + 4.4 / 64) })); }
        brush(lock, x, y, 282, 325); bead(lock, x, y, 279, -2.9, 2.8); bead(lock, x, y, 328, -2.9, 2.8);
      }
      api.$$(".panel,.find,.notice,.register,.playing,.sector,.device,.player,.proposal,.specimen").forEach((p) => { if (!p.querySelector(":scope>.seam")) { const i = document.createElement("i"); i.className = "seam"; i.setAttribute("aria-hidden", "true"); p.prepend(i); } });
      tintCores(api); paintRing(performance.now() / 1000, api); dirty = true;
      if (!this.wired) {
        this.wired = true;
        api.on((e) => {
          if (e.type === "second") tintCores(api);
          if (api.reduced) return;
          if (e.type === "press") bloom(...spot(e.x, e.y));
          if (e.type === "workspace") { torch = 1; torchAt = Math.atan2(e.at.y - CY, e.at.x - CX); const s = api.$(".station.on"); if (s) bloom(...mid(s), 150); }
          if (e.type === "hatch") { const a = api.$(".aperture"); if (a) bloom(...mid(a), 210, .72); }
          if (e.type === "step") { const s = api.$$(".step,.act")[e.step - (api.S.screen === "ai" ? 1 : 0)]; if (s) bloom(...mid(s.firstElementChild), 120, .3 + .65 * (e.step + 1) / (e.of + 1)); }
          if (e.type === "select" && e.el.isConnected) bloom(...mid(e.el), 90, .6);
          if (e.type === "deny") { const a = api.$("#pw"); bloom(...mid(a), 260, .58); }
          if (e.type === "unlock") bloom(538, 529, 560);
          if (e.type === "apply") { const a = api.$("[data-do=apply]"); bloom(...mid(a), 260); }
          if (e.type === "slide") { const r = e.el.getBoundingClientRect(); if (Math.random() < .2) bloom(...spot(r.left + r.width * e.v, r.top + r.height / 2), 36, .2 + e.v * .7); }
        });
      }
    },
    frame(t, dt, api) {
      if (torch > 0) torch = Math.max(0, torch - dt * .8);
      if (segs.length && (torch > 0 || t - lastRing > .9)) { lastRing = t; paintRing(t, api); }
      const x = api.front; if (!x || (!blooms.length && !dirty)) return;
      x.clearRect(0, 0, 1920, 1080); const now = performance.now(); blooms = blooms.filter((b) => now - b.t < 1100); dirty = blooms.length > 0;
      for (const b of blooms) {
        const k = (now - b.t) / 1100, r = b.size * (.25 + .75 * (1 - (1 - k) ** 3)), heat = b.heat * (1 - k * .72), a = (1 - k) ** 1.3 * .8;
        // hottest at the centre, cooler outward, bare beyond: the order holds while it cools
        const g = x.createRadialGradient(b.x, b.y, r * .18, b.x, b.y, r);
        g.addColorStop(0, temper(heat, 0)); [0, .2, .4, .6, .8].forEach((s, i) => g.addColorStop(.25 + s * .7, temper(Math.max(.27, heat - i * .15), a * (i > 2 && heat - i * .15 < .2 ? .4 : 1)))); g.addColorStop(1, temper(.27, 0));
        x.fillStyle = g; x.beginPath(); x.arc(b.x, b.y, r, 0, 7); x.fill();
      }
    },
    trace(x, w, h, d, key) {
      x.strokeStyle = "rgba(230,220,200,.11)"; x.lineWidth = 1;
      for (let i = 1; i < 12; i++) { x.beginPath(); x.moveTo(i * 60 + .5, 0); x.lineTo(i * 60 + .5, h); x.stroke(); }
      for (let i = 1; i < 4; i++) { x.beginPath(); x.moveTo(0, i * h / 4); x.lineTo(w, i * h / 4); x.stroke(); }
      const Y = (v) => h - 6 - Math.min(100, v) / 100 * (h - 14), ramp = (a) => { const g = x.createLinearGradient(0, Y(0), 0, Y(100)); [0, .13, .27, .41, .56, .72, .9].forEach((s) => g.addColorStop(s, s < .14 ? `rgba(214,206,192,${a})` : temper(s, a))); return g; };
      const line = () => { x.beginPath(); d.forEach((v, i) => x.lineTo(i / (d.length - 1) * w, Y(v))); };
      line(); x.lineTo(w, h); x.lineTo(0, h); x.fillStyle = ramp(.34); x.fill();
      line(); x.strokeStyle = ramp(1); x.lineWidth = 6; x.lineJoin = "round"; x.stroke();
      const v = d[d.length - 1]; x.fillStyle = "#f6efe2"; x.beginPath(); x.arc(w - 6, Y(v), 6, 0, 7); x.fill();
    },
    spectrum(x, w, h, bands) {
      const g = x.createLinearGradient(0, h, 0, 0); g.addColorStop(0, "#d6cec0"); [.27, .41, .56, .72, .9].forEach((s) => g.addColorStop(s, temper(s)));
      x.fillStyle = g; x.beginPath(); bands.forEach((v, i) => { const n = Math.max(1, Math.round(v * h / 14)); for (let k = 0; k < n; k++) x.roundRect(i * 20 + 2, h - (k + 1) * 14, 16, 11, 5); }); x.fill();
    },
  };
})();
