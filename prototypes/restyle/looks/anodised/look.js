/* Anodised: the faced disc, the rails, the live ring (cores + seconds), detents and canvas metalwork. */
(() => {
  const disc = (cls, x, y, r) => { const d = document.createElement("div"); d.className = cls; d.setAttribute("aria-hidden", "true"); d.style.cssText = `left:${x - r}px;top:${y - r}px;width:${2 * r}px;height:${2 * r}px`; d.innerHTML = "<s></s><i></i>"; return d; };
  const part = (cls) => { const d = document.createElement("i"); d.className = cls; d.setAttribute("aria-hidden", "true"); return d; };
  let clicks = [], sweep = 0, step = 0;
  function live(api) { /* ring slots = eight cores, eight slots each; one tick = the second hand */
    const S = api.S;
    api.$$(".f-seg").forEach((s, i) => { const c = i >> 3, v = S.cores[c]; s.classList.toggle("lit", (i & 7) < Math.max(1, Math.round(v / 12.5))); s.classList.toggle("busy", v > 60); });
    const k = api.now().getSeconds() * 3; api.$$(".f-tick").forEach((e, i) => e.classList.toggle("sec", i === k));
    api.$$(".core").forEach((e, i) => e.classList.toggle("busy", S.cores[i % 8] > 60));
  }
  /* plain rects: cheap enough to redraw every frame */
  window.LOOK = {
    render(api) {
      const stage = document.getElementById("stage"), svg = api.$(".field");
      if (svg) svg.after(disc("face", api.CX, api.CY, 325));
      const l = api.$(".lfield"); if (l) l.before(disc("lface", 538, 529, 326));
      const a = api.$(".aperture");
      if (a) { a.append(part("way t"), part("way u")); api.$$(".leaf", a).forEach((e) => e.prepend(part("carriage t"), part("carriage u"))); }
      live(api);
      if (!this.wired) {
        this.wired = true;
        api.on((e) => {
          if (e.type === "second") live(api);
          if (e.type === "workspace") { const n = api.$(".numeral"); if (n) { n.classList.remove("stamp"); void n.offsetWidth; n.classList.add("stamp"); } const f = api.$(".face"); f && !api.reduced && f.animate([{ transform: "rotate(-40deg)" }, { transform: "rotate(5deg)", offset: .75 }, { transform: "none" }], { duration: 550, easing: "cubic-bezier(.3,.7,.2,1)" }); live(api); }
          if (e.type === "hatch" && !api.reduced) setTimeout(() => { const h = api.$(".aperture"); if (h) { h.classList.remove("thud"); void h.offsetWidth; h.classList.add("thud"); } }, 780);
          if (e.type === "press" && !api.reduced && (e.x || e.y)) { const r = stage.getBoundingClientRect(), k = r.width / api.W; clicks.push({ x: (e.x - r.left) / k, y: (e.y - r.top) / k, t: 0 }); }
          if (e.type === "slide") { const n = Math.round(e.v * 20), el = e.el; if (el.dataset.d !== String(n)) { el.dataset.d = n; el.classList.remove("click"); void el.offsetWidth; el.classList.add("click"); } }
          if (e.type === "step") { step = e.step / e.of; sweep = 1.4; }
          if (e.type === "screen") live(api);
        });
      }
    },
    frame(t, dt, api) {
      const x = api.front; if (!x) return;
      if (clicks.length || this.dirty) {
        x.clearRect(0, 0, api.W, api.H);
        clicks = clicks.filter((c) => (c.t += dt) < .24);
        for (const c of clicks) { const n = Math.floor(c.t / .06), r = 14 + n * 6; x.lineWidth = 3; x.strokeStyle = n % 2 ? "#14161a" : "#ffffff"; for (let i = 0; i < 8; i++) { const a = i * Math.PI / 4 + n * .13; x.beginPath(); x.moveTo(c.x + Math.cos(a) * r, c.y + Math.sin(a) * r); x.lineTo(c.x + Math.cos(a) * (r + 7), c.y + Math.sin(a) * (r + 7)); x.stroke(); } }
        this.dirty = clicks.length > 0;
      }
      if (sweep > 0) { sweep -= dt; const s = api.$$(".f-seg"); s.forEach((e, i) => e.classList.toggle("sweep", sweep > 0 && i < step * s.length)); }
    },
    trace(x, w, h, data, key) {
      const col = { cpu: "#41d8d6", mem: "#f2b92a", net: "#dfe3e7", gpu: "#41d8d6" }[key], Y = (v) => h - 10 - Math.min(100, v * 1.6) / 100 * (h - 24), X = (i) => i / (data.length - 1) * (w - 16);
      x.fillStyle = "#ffffff12"; for (let i = 1; i < 6; i++) x.fillRect(0, i * h / 6, w, 2);
      x.beginPath(); data.forEach((v, i) => x.lineTo(X(i), Y(v))); x.lineTo(w - 16, h); x.lineTo(0, h); x.fillStyle = col + "40"; x.fill();
      x.beginPath(); data.forEach((v, i) => x.lineTo(X(i), Y(v))); x.strokeStyle = col; x.lineWidth = 6; x.lineJoin = "round"; x.stroke();
      const y = Y(data[data.length - 1]); x.fillStyle = "#fff"; x.beginPath(); x.arc(w - 16, y, 10, 0, 7); x.fill(); x.fillStyle = "#15171b"; x.beginPath(); x.arc(w - 16, y, 4, 0, 7); x.fill();
    },
    spectrum(x, w, h, bands) { /* 16 milled pins in stacked detents */
      const n = 16, p = w / n, rows = 14, rh = h / rows;
      for (let i = 0; i < n; i++) { const v = Math.max(bands[i * 2], bands[i * 2 + 1]), lit = Math.max(1, Math.round(Math.min(1, v * 1.25) * rows)); for (let j = 0; j < rows; j++) { const y = h - (j + 1) * rh + 3; x.fillStyle = j < lit ? (j === lit - 1 ? "#ffd3e9" : j > 9 ? "#ff6cb8" : "#cf1a7b") : "#2a2e35"; x.fillRect(i * p + 4, y, p - 8, rh - 5); } }
    },
  };
})();
