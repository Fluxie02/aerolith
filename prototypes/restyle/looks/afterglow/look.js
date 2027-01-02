/* AFTERGLOW: one phosphor. A sweep keeps the seconds; whatever moves writes light that cools mint -> teal (amber -> rust). */
(() => {
  const HOT = [238, 255, 245], MINT = [116, 247, 182], TEAL = [53, 181, 155];
  const mix = (a, b, k) => a.map((v, i) => Math.round(v + (b[i] - v) * k));
  const rgba = (c, a) => `rgba(${c},${Math.max(0, Math.min(1, a)).toFixed(3)})`;
  const cool = (k) => (k < .18 ? mix(HOT, MINT, k / .18) : mix(MINT, TEAL, (k - .18) / .82));
  const lit = new Float64Array(180).fill(-99), trail = [], ink = [], marks = [], ghosts = [], specHist = [];
  let tube, ctx, cov, centre = [518, 594], ang = null, vel = 0, prevSweep = 0, ws = 1, now = 0, skip = false;

  const target = (api) => { const p = api.station(api.S.ws - 1); return Math.atan2(p.y - api.CY, p.x - api.CX); };
  const line = (x, a, r0, r1, col, w, cx = 450, cy = 450) => { x.strokeStyle = col; x.lineWidth = w; x.beginPath(); x.moveTo(cx + Math.cos(a) * r0, cy + Math.sin(a) * r0); x.lineTo(cx + Math.cos(a) * r1, cy + Math.sin(a) * r1); x.stroke(); };
  const beam = (x, a, r0, r1, alpha, w) => { line(x, a, r0, r1, rgba(MINT, alpha * .22), w * 5); line(x, a, r0, r1, rgba(MINT, alpha * .7), w * 2); line(x, a, r0, r1, rgba(HOT, alpha), w); };

  function cores(api) {
    api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => {
      const v = api.S.cores[i] / 100, g = c.querySelector("s"); c.classList.toggle("warn", v > .62);
      if (g) { const old = +g.dataset.v || 0; g.style.transition = `transform ${v > old ? ".3s" : "6s"} ease-out`; g.style.transform = `scaleY(${v})`; g.dataset.v = v; }
    }));
    api.$$(".f-seg").forEach((s, i) => {
      const v = api.S.cores[i >> 3] / 100, on = i % 8 < Math.ceil(v * 8), was = s.classList.contains("lit");
      s.classList.toggle("lit", on); s.classList.toggle("warn", on && v > .62);
      if (was && !on && !api.reduced) s.animate([{ stroke: "#74f7b6" }, { stroke: "#35b59b", offset: .35 }, { stroke: "#27604a" }], { duration: 2600, easing: "ease-out" });
    });
  }

  function draw(t, dt, api) {
    if (!ctx) return; if (api.reduced) { lit.fill(-99); trail.length = ghosts.length = ink.length = 0; }
    const x = ctx, S = api.S, lock = S.screen === "lock", R = lock ? 346 : api.R, deck = !/desktop|notices|lock/.test(S.screen);
    x.clearRect(0, 0, 900, 900); x.lineCap = "round";
    /* the sweep is the second hand: one turn a minute */
    const sec = (api.now().getTime() % 60000) / 60000, sw = -Math.PI / 2 + sec * Math.PI * 2, amp = deck ? .4 : 1;
    for (let i = 0; i < 42; i++) { const k = i / 42; x.fillStyle = rgba(cool(k), .17 * amp * (1 - k) ** 2); x.beginPath(); x.moveTo(450, 450); x.arc(450, 450, R * (lock ? .98 : 1.035), sw - (i + 1) * .028, sw - i * .028 + .002); x.fill(); }
    beam(x, sw, lock ? R - 80 : R * .12, R * (lock ? .98 : 1.035), .75 * amp, 1.4);
    const idx = (a) => Math.round(((a + Math.PI / 2) / (Math.PI * 2)) * 180 + 1800) % 180;
    for (let i = idx(prevSweep), n = 0; n < 12; n++, i = (i + 1) % 180) { lit[i] = t; if (i === idx(sw)) break; } prevSweep = sw;
    if (!lock) {
      const to = target(api); if (ang === null) ang = to;
      vel += ((to - ang) * 90 - vel * 13) * dt; const before = ang; ang += api.reduced ? to - ang : vel * dt;
      if (Math.abs(ang - before) > .004) { const a = idx(Math.min(before, ang)), b = idx(Math.max(before, ang)); for (let i = a; ; i = (i + 1) % 180) { lit[i] = t + 1; if (i === b) break; } trail.push({ a: ang, from: before, t }); }
    }
    for (let i = 0; i < 180; i++) { const age = Math.max(0, t - lit[i]); if (age > 3.6) continue; const k = age / 3.6, a = i * Math.PI / 90 - Math.PI / 2, l = i % 15 ? (i % 5 ? 7 : 13) : 22, r = lock ? R + 36 : R * 1.05; line(x, a, r, r + l, rgba(cool(k), (1 - k) * amp), 3.2 - k * 2); }
    if (lock) return;
    while (trail.length && t - trail[0].t > 1.5) trail.shift();
    for (const p of trail) { const k = (t - p.t) / 1.5; for (let j = 0; j < 4; j++) line(x, p.from + (p.a - p.from) * j / 4, 150, 280, rgba(cool(k), .34 * (1 - k) ** 2), 3); }
    if (!deck) { beam(x, ang, 196, 278, 1, 2.4); x.fillStyle = rgba(HOT, 1); x.beginPath(); x.arc(450 + Math.cos(ang) * 278, 450 + Math.sin(ang) * 278, 4.5, 0, 7); x.fill(); }
    /* what the pointer writes inside the ring */
    while (ink.length && t - ink[0].t > 1.8) ink.shift();
    for (let i = 1; i < ink.length; i++) { const p = ink[i - 1], q = ink[i]; if (q.t - p.t > .15 || Math.hypot(q.x - p.x, q.y - p.y) > 70) continue; const k = (t - q.t) / 1.8; x.strokeStyle = rgba(cool(k), .5 * (1 - k)); x.lineWidth = 3.5 - k * 2.5; x.beginPath(); x.moveTo(p.x, p.y); x.lineTo(q.x, q.y); x.stroke(); }
    /* the last numeral stays burnt in for a moment */
    x.textBaseline = "alphabetic"; x.textAlign = "left"; x.font = "500 214px Saira"; x.letterSpacing = "-6px";
    while (ghosts.length && t - ghosts[0].t > 1.6) ghosts.shift();
    for (const g of ghosts) { const k = (t - g.t) / 1.6; x.fillStyle = rgba(cool(k), .55 * (1 - k) ** 1.5); x.fillText(g.n, 259 - centre[0] + 450 + k * 4, 602 - centre[1] + 450); }
  }

  function cover(t, api) {
    if (!cov) return; const x = cov, b = api.bands(t); x.globalCompositeOperation = "destination-out"; x.fillStyle = `rgba(0,0,0,${api.reduced ? 1 : api.S.playing ? .16 : .02})`; x.fillRect(0, 0, 132, 132); x.globalCompositeOperation = "source-over";
    if (!api.S.playing) return; const a = b[2] * 34 + 14, c = b[9] * 34 + 14; x.strokeStyle = rgba(mix(MINT, HOT, b[4]), .9); x.lineWidth = 2; x.beginPath();
    for (let i = 0; i <= 60; i++) { const u = i / 60 * Math.PI * 2; x.lineTo(66 + Math.sin(u * 2 + t * .7) * a, 66 + Math.sin(u * 3) * c); } x.stroke();
  }

  function burn(el) {
    if (!el || !el.animate) return;
    el.animate([{ boxShadow: "inset 0 0 0 3px #eefff5, inset 0 0 44px #b6ffda, 0 0 26px #74f7b6" }, { boxShadow: "inset 0 0 0 2px #74f7b6, inset 0 0 28px #35b59b, 0 0 12px #35b59b", offset: .3 }, { boxShadow: "inset 0 0 0 1px #35b59b00, inset 0 0 8px #35b59b00, 0 0 0 #35b59b00" }], { duration: 1500, easing: "ease-out" });
  }

  window.LOOK = {
    defs: `<radialGradient id="face" gradientUnits="userSpaceOnUse" cx="518" cy="594" r="392"><stop offset="0" stop-color="#22624a"/><stop offset=".62" stop-color="#17493a"/><stop offset="1" stop-color="#0e3226"/></radialGradient>`,
    render(api) {
      const { CX, CY, R, $, $$ } = api, lock = api.S.screen === "lock", stage = $("#stage");
      centre = lock ? [538, 529] : [CX, CY]; ws = api.S.ws;
      const ring = $(".field .f-ring");
      if (ring) {
        const c = (r, cls) => `<circle class="${cls}" cx="${CX}" cy="${CY}" r="${r}"/>`; let s = c(R * 1.035, "f-face") + c(R * 1.035, "f-rim") + c(R * 1.035 + 4, "f-lip");
        for (let i = 0; i < 12; i++) { const a = i * Math.PI / 6; s += `<path class="f-grat" d="M${CX + Math.cos(a) * 60} ${CY + Math.sin(a) * 60}L${CX + Math.cos(a) * R * .9} ${CY + Math.sin(a) * R * .9}"/>`; }
        for (let i = -20; i <= 20; i++) if (i) s += `<path class="f-grat" d="M${CX + i * 16} ${CY - (i % 5 ? 3 : 7)}v${i % 5 ? 6 : 14}M${CX - (i % 5 ? 3 : 7)} ${CY + i * 16}h${i % 5 ? 6 : 14}"/>`;
        ring.insertAdjacentHTML("beforebegin", `<g aria-hidden="true">${s + c(R * .22, "f-grat") + c(R * .42, "f-grat")}</g>`);
      }
      tube = document.createElement("canvas"); tube.className = "tube"; tube.setAttribute("aria-hidden", "true"); tube.width = tube.height = 900; tube.style.cssText = `left:${centre[0] - 450}px;top:${centre[1] - 450}px`;
      (lock ? $(".lfield") : $(".field")).after(tube); ctx = tube.getContext("2d");
      $$(".core").forEach((c) => c.insertAdjacentHTML("afterbegin", '<s aria-hidden="true"></s>'));
      $$(".slider").forEach((s) => s.insertAdjacentHTML("afterbegin", '<u aria-hidden="true"></u>'));
      cov = null; const cv = $(".cover"); if (cv) { const k = document.createElement("canvas"); k.width = k.height = 132; k.setAttribute("aria-hidden", "true"); cv.append(k); cov = k.getContext("2d"); for (let i = 20; i >= 0; i--) cover(performance.now() / 1000 - i * .05, api); }
      cores(api); draw(performance.now() / 1000, .016, api);
    },
    frame(t, dt, api) {
      now = t; skip = !skip; if (!skip || trail.length || ink.length || Math.abs(vel) > .01) draw(t, skip ? dt : Math.min(.05, dt * 2), api); cover(t, api);
      const f = api.front; if (!f) return; if (!marks.length && !f.dirty) return; f.clearRect(0, 0, 1920, 1080); f.dirty = false;
      while (marks.length && t - marks[0].t > 1.2) marks.shift();
      for (const m of marks) { const k = (t - m.t) / 1.2; f.strokeStyle = rgba(cool(k), (1 - k) ** 2); f.lineWidth = 2.5; f.beginPath(); f.arc(m.x, m.y, 8 + 34 * Math.sqrt(k), 0, 7); f.stroke(); f.fillStyle = rgba(HOT, (1 - k) ** 4); f.beginPath(); f.arc(m.x, m.y, 6, 0, 7); f.fill(); f.dirty = true; }
    },
    trace(x, w, h, data, key, api) {
      const col = key === "mem" ? [255, 190, 82] : MINT, old = key === "mem" ? [217, 113, 58] : TEAL, hist = (this.old ||= {})[key] ||= [];
      x.lineJoin = x.lineCap = "round"; x.strokeStyle = "rgba(143,230,189,.16)"; x.lineWidth = 1; x.beginPath();
      for (let i = 1; i < 10; i++) { x.moveTo(i * w / 10, 0); x.lineTo(i * w / 10, h); } for (let i = 1; i < 4; i++) { x.moveTo(0, i * h / 4); x.lineTo(w, i * h / 4); } for (let i = 1; i < 50; i++) { x.moveTo(i * w / 50, h / 2 - 4); x.lineTo(i * w / 50, h / 2 + 4); } x.stroke();
      const path = (d) => { x.beginPath(); d.forEach((v, i) => x.lineTo(i / (d.length - 1) * (w - 12) + 2, h - 8 - v / 100 * (h - 20))); };
      hist.forEach((d, i) => { path(d); x.strokeStyle = rgba(old, .08 + i * .06); x.lineWidth = 2; x.stroke(); });
      const g = x.createLinearGradient(0, 0, w, 0); g.addColorStop(0, rgba(old, .5)); g.addColorStop(.7, rgba(col, 1)); g.addColorStop(1, rgba(HOT, 1));
      path(data); x.strokeStyle = g; x.lineWidth = 4.5; x.stroke(); x.lineTo(w - 10, h); x.lineTo(2, h); const fill = x.createLinearGradient(0, 0, 0, h); fill.addColorStop(0, rgba(col, .26)); fill.addColorStop(1, rgba(old, .02)); x.fillStyle = fill; x.fill();
      const peak = h - 8 - Math.max(...data) / 100 * (h - 20); x.setLineDash([3, 9]); x.strokeStyle = "rgba(255,243,216,.45)"; x.lineWidth = 2; x.beginPath(); x.moveTo(0, peak); x.lineTo(w, peak); x.stroke(); x.setLineDash([]);
      const y = h - 8 - data[data.length - 1] / 100 * (h - 20); for (const [r, a] of [[14, .2], [8, .5], [4.5, 1]]) { x.fillStyle = rgba(r < 5 ? HOT : col, a); x.beginPath(); x.arc(w - 10, y, r, 0, 7); x.fill(); }
      hist.push(data.slice()); if (hist.length > 5) hist.shift();
    },
    spectrum(x, w, h, b, t, api) {
      specHist.push(b); if (specHist.length > 10) specHist.shift(); const cx = w / 2, cy = h / 2, r0 = h * .17, cv = x.canvas, sq = (cv.clientHeight / h) / (cv.clientWidth / w || 1); x.lineCap = "round"; x.save(); x.translate(cx, 0); x.scale(sq || 1, 1); x.translate(-cx, 0);
      x.strokeStyle = "rgba(143,230,189,.2)"; x.lineWidth = 1.5; for (const r of [r0, h * .32, h * .47]) { x.beginPath(); x.arc(cx, cy, r, 0, 7); x.stroke(); }
      specHist.forEach((s, j) => { const k = 1 - (j + 1) / specHist.length; x.strokeStyle = rgba(cool(k), (1 - k) ** 2 * .8 + .04); x.lineWidth = 2; x.beginPath(); for (let i = 0; i <= 64; i++) { const v = s[i < 32 ? i : 64 - i] ?? s[0], a = i / 64 * Math.PI * 2 - Math.PI / 2, r = r0 + v * h * .3; x.lineTo(cx + Math.cos(a) * r, cy + Math.sin(a) * r); } x.stroke(); });
      for (let i = 0; i < 64; i++) { const v = b[i < 32 ? i : 63 - i], a = (i + .5) / 64 * Math.PI * 2 - Math.PI / 2; line(x, a, r0 - 4 - v * 22, r0 - 4, rgba([255, 190, 82], .5 + v * .5), 4, cx, cy); }
      x.restore();
    },
  };

  addEventListener("aero", (e) => {
    const d = e.detail, api = window.AERO, t = performance.now() / 1000, q = (s) => api.$$(s);
    if (d.type === "second") cores(api);
    if (d.type === "screen" && d.from !== d.screen) q(".panel,.find").forEach((p) => p.classList.add("tubeon"));
    if (d.type === "workspace") {
      if (ws !== d.ws) { ghosts.push({ n: String(ws).padStart(2, "0"), t }); ws = d.ws; }
      q(".numeral").forEach((n) => n.animate([{ color: "#ffffff", textShadow: "0 0 6px #fff, 0 0 40px #74f7b6, 0 0 90px #74f7b6" }, { textShadow: "0 0 3px #eefff5, 0 0 34px #35b59b, 0 0 70px #35b59b", offset: .35 }, {}], { duration: 1600, easing: "ease-out" }));
      q(".station.on").forEach(burn); q(".sector.on").forEach(burn);
      if (api.reduced) draw(t, .016, api);
    }
    if (d.type === "press") { const s = api.$("#stage").getBoundingClientRect(), k = s.width / 1920; if (d.x || d.y) marks.push({ x: (d.x - s.left) / k, y: (d.y - s.top) / k, t }); burn(d.el); }
    if (d.type === "select") burn(d.el);
    if (d.type === "slide") burn(d.el.querySelector("b"));
    if (d.type === "apply") q(".panel").forEach(burn);
    if (d.type === "play") q(".playing .pp,.trans .pp").forEach(burn);
    if (d.type === "type") burn(d.el.closest(".ask"));
    if (d.type === "hatch") burn(api.$(".aperture"));
  });
  addEventListener("pointermove", (e) => {
    const s = document.getElementById("stage").getBoundingClientRect(), k = s.width / 1920, px = (e.clientX - s.left) / k, py = (e.clientY - s.top) / k;
    if (Math.hypot(px - centre[0], py - centre[1]) < 380) { ink.push({ x: px - centre[0] + 450, y: py - centre[1] + 450, t: now }); if (ink.length > 120) ink.shift(); }
  });
})();
