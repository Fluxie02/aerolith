/* Ferro: one liquid model. A ring of fluid (spring-driven pool + 1D wave surface), ripples, door surfaces, liquid traces. */
(() => {
  const TAU = Math.PI * 2, N = 128, u = new Float32Array(N), v = new Float32Array(N), ripples = [];
  const pool = { a: null, v: 0 }; let spikes = 0, hatchAt = -9, clock = 0, tick = 0, dirty = false, bound = false, api;
  const wrap = (a) => Math.atan2(Math.sin(a), Math.cos(a)), clamp = (x, a, b) => Math.max(a, Math.min(b, x));
  const target = () => { const p = api.station(api.S.ws - 1); return Math.atan2(p.y - api.CY, p.x - api.CX); };
  const kick = (angle, amp) => { const c = Math.round(((angle + TAU) % TAU) / TAU * N); for (let k = -5; k <= 5; k++) v[(c + k + N) % N] += amp * Math.exp(-k * k / 6); };
  const wave = (a) => { const x = ((a + TAU * 2) % TAU) / TAU * N, i = x | 0, f = x - i; return u[i % N] * (1 - f) + u[(i + 1) % N] * f; };
  function physics(dt) {
    const tg = target(); if (pool.a === null) pool.a = tg;
    for (let s = 0; s < 2; s++) { const h = dt / 2; pool.v += (wrap(tg - pool.a) * 30 - pool.v * 4.6) * h; pool.a += pool.v * h;
      for (let i = 0; i < N; i++) v[i] += ((u[(i + 1) % N] + u[(i + N - 1) % N] - 2 * u[i]) * 900 - u[i] * 6 - v[i] * 1.7) * h;
      for (let i = 0; i < N; i++) u[i] += v[i] * h; }
    spikes += ((api.S.playing ? 1 : 0) - spikes) * Math.min(1, dt * 4);
  }
  /* the sealed glass tube and what is in it */
  function ring(x, cx, cy, r, a0, a1, segs, t) {
    const tube = 50, span = a1 - a0, step = span / segs, per = 14, b = api.bands(t), outer = [], inner = [], shine = [];
    x.lineCap = "round";
    const arc = (rad, w, style) => { x.beginPath(); x.arc(cx, cy, rad, a0, a1); x.lineWidth = w; x.strokeStyle = style; x.stroke(); };
    arc(r, tube + 4, "rgba(61,26,58,.55)"); arc(r, tube, "#f7ecdf"); arc(r, tube - 12, "#fbf4e9");
    const speed = Math.min(1, Math.abs(pool.v) * .7);
    for (let i = 0; i <= segs * per; i++) {
      const s = i / per, a = a0 + s * step, local = s - Math.floor(s), edge = i === segs * per ? 0 : Math.min(local, 1 - local), d = wrap(a - pool.a), h = wave(a);
      const near = Math.exp(-d * d / .15), stir = clamp(Math.max(near * 1.35, speed * Math.exp(-d * d / 1.6), Math.abs(h) * .16) - .12, 0, 1);
      const k = clamp((edge - .1 * (1 - stir)) / .38, 0, 1), bead = Math.sqrt(1 - (1 - k) * (1 - k)), f = bead + (1 - bead) * stir;
      const cap = Math.sqrt(clamp(Math.min(a - a0, a1 - a) / .05, .04, 1));
      let half = (10 + 8 * near + clamp(h, -6, 8)) * f * cap * (1 + .05 * Math.sin(t * 1.3 + Math.floor(s) * .55)); half = clamp(half, 0, tube / 2 - 3);
      const tooth = Math.pow(Math.abs(Math.cos(d * 34)), 7), sp = spikes * Math.exp(-d * d / .07) * tooth * (5 + 22 * b[(Math.abs(Math.round(d * 34 / Math.PI)) * 3 + 1) % 32]);
      const o = r + Math.min(half + sp * f, tube / 2 - 1), n = r - half, c = Math.cos(a), sn = Math.sin(a);
      outer.push(cx + c * o, cy + sn * o); inner.push(cx + c * n, cy + sn * n); shine.push(half > 6 && k > .5 ? [cx + c * (r - half * .5), cy + sn * (r - half * .5)] : null);
    }
    const g = x.createConicGradient(pool.a - Math.PI, cx, cy);
    [[0, "#1e0f2b"], [.385, "#2d1540"], [.42, "#a91f3a"], [.455, "#f0452f"], [.5, "#ff9433"], [.545, "#f0452f"], [.58, "#a91f3a"], [.615, "#2d1540"], [1, "#1e0f2b"]].forEach((s) => g.addColorStop(s[0], s[1]));
    x.beginPath(); for (let i = 0; i < outer.length; i += 2) x.lineTo(outer[i], outer[i + 1]); for (let i = inner.length - 2; i >= 0; i -= 2) x.lineTo(inner[i], inner[i + 1]); x.fillStyle = g; x.fill();
    x.beginPath(); let pen = false; for (const p of shine) { if (p) pen ? x.lineTo(p[0], p[1]) : x.moveTo(p[0], p[1]); pen = !!p; } x.lineWidth = 2.5; x.strokeStyle = "rgba(255,246,232,.6)"; x.stroke();
    arc(r - tube / 2 + 5, 2, "rgba(255,255,255,.95)"); arc(r + tube / 2 - 4, 1.5, "rgba(255,255,255,.7)");
    /* an air bubble goes round once a minute: the second hand */
    const sa = -Math.PI / 2 + (api.now().getTime() / 60000 % 1) * TAU; if (sa % TAU && wrap(sa) >= a0 && wrap(sa) <= a1) { x.beginPath(); x.arc(cx + Math.cos(sa) * (r + 13), cy + Math.sin(sa) * (r + 13), 6, 0, TAU); x.fillStyle = "#fffdf8"; x.fill(); x.lineWidth = 2; x.strokeStyle = "#ff6a3d"; x.stroke(); }
  }
  const stagePoint = (el) => { const s = document.getElementById("stage").getBoundingClientRect(), k = s.width / 1920, r = el.getBoundingClientRect(); return [(r.left + r.width / 2 - s.left) / k, (r.top + r.height / 2 - s.top) / k]; };
  const ripple = (x, y, size = 70, color = "#e8452c") => !api.reduced && ripples.push({ x, y, size, color, t: 0 });
  function doors(t) {
    const p = t - hatchAt, pull = p < 1.2 ? Math.sin(Math.min(1, p / .7) * Math.PI) * 46 + (p > .7 ? Math.sin((p - .7) * 18) * 6 * (1.2 - p) : 0) : 0;
    document.querySelectorAll(".leaf").forEach((l) => { const left = l.classList.contains("l"), w = l.offsetWidth, h = l.offsetHeight, pts = [];
      for (let i = 0; i <= 16; i++) { const y = i / 16, inset = 1.5 + 1.5 * Math.sin(y * 9 + t * 1.4 + (left ? 0 : 2)) + pull * (1 - Math.sin(y * Math.PI)); pts.push((left ? w - inset : inset).toFixed(1) + "px " + (y * h).toFixed(1) + "px"); }
      l.style.clipPath = `polygon(${left ? "0 0," + pts.join(",") + ",0 100%" : "100% 0," + pts.join(",") + ",100% 100%"})`; });
  }
  function on(e) {
    const tg = target();
    if (e.type === "workspace") { kick(pool.a + .4, 70); const n = document.querySelector(".numeral"); if (n && !api.reduced) n.animate([{ backgroundPositionY: "190px" }, { backgroundPositionY: "40px", offset: .6 }, { backgroundPositionY: "74px" }], { duration: 900, easing: "ease-out" }); const s = document.querySelector(".station.on"); if (s) ripple(...stagePoint(s), 90); }
    if (e.type === "press") { const r = document.getElementById("stage").getBoundingClientRect(), k = r.width / 1920; ripple((e.x - r.left) / k, (e.y - r.top) / k); }
    if (e.type === "hatch") { hatchAt = clock; kick(tg - 1.4, 90); }
    if (e.type === "step") { kick(tg + (e.step % 2 ? 1 : -1) * .5 * e.step, 110); const b = document.querySelectorAll(".step .box, .act .ic")[Math.min(e.step, e.of - 1)]; if (b) ripple(...stagePoint(b), 60); }
    if (e.type === "slide") { const b = e.el.querySelector("b"); if (b && Math.random() < .12) ripple(...stagePoint(b), 30); }
    if (e.type === "play") kick(tg, 80); if (e.type === "apply" || e.type === "unlock" || e.type === "ask") { kick(tg, 160); ripple(api.CX, api.CY, 360); }
    if (e.type === "deny") kick(tg, -140); if (e.type === "dismiss") kick(0, 60); if (e.type === "type") kick(tg + (Math.random() - .5) * 3, 28);
    if (e.type === "second") { const i = api.S.cores.indexOf(Math.max(...api.S.cores)); kick(i * .7 - 2.5, api.S.cores[i] * .45); }
    if (api.reduced) setTimeout(() => { pool.a = null; draw(clock); }, 0);
  }
  function draw(t) {
    const x = api.back; if (!x) return; if (pool.a === null) pool.a = target(); const L = api.S.screen === "lock", cx = L ? 538 : api.CX, cy = L ? 529 : api.CY, c = x.canvas;
    /* shrink the back canvas to the instrument: 840 px square instead of the whole screen */
    if (c.width !== 840) { c.width = c.height = 840; Object.assign(c.style, { left: cx - 420 + "px", top: cy - 420 + "px", width: "840px", height: "840px" }); x.translate(420 - cx, 420 - cy); }
    x.clearRect(cx - 420, cy - 420, 840, 840);
    if (L) ring(x, cx, cy, 368, -Math.PI, Math.PI - .001, 76, t); else ring(x, cx, cy, api.R * .955, -2.65, 2.65, 64, t);
  }
  window.LOOK = {
    render(a) { api = a; if (!bound) { bound = true; api.on(on); } kick(target() - 1.2, 50); draw(clock); doors(clock); },
    frame(t, dt, a) {
      api = a; clock = t; physics(dt); const odd = (tick = (tick + 1) % 4); if (Math.abs(pool.v) > .15 || !(odd % 2)) draw(t); if (t - hatchAt < 1.4 || !odd) doors(t);
      const x = api.front; if (!x) return; if (dirty) x.clearRect(0, 0, 1920, 1080); dirty = ripples.length > 0;
      for (let i = ripples.length - 1; i >= 0; i--) { const r = ripples[i]; r.t += dt / .55; if (r.t >= 1) { ripples.splice(i, 1); continue; } const e = 1 - (1 - r.t) ** 3; x.beginPath(); x.arc(r.x, r.y, 6 + r.size * e, 0, TAU); x.globalAlpha = 1 - r.t; x.lineWidth = 1 + 5 * (1 - r.t); x.strokeStyle = r.color; x.stroke(); x.globalAlpha = 1; }
    },
    /* live graphs are tanks: the area under the line is liquid */
    trace(x, w, h, d, key) {
      const C = { cpu: ["#ff9433", "#e5382c"], mem: ["#4a2160", "#1e0f2b"], net: ["#ff9433", "#e5382c"], gpu: ["#4a2160", "#1e0f2b"] }[key], Y = (q) => h - 14 - q / 100 * (h - 30), pts = d.map((q, i) => [i / (d.length - 1) * w, Y(q)]);
      const line = () => { x.beginPath(); x.moveTo(...pts[0]); for (let i = 1; i < pts.length; i++) x.quadraticCurveTo(...pts[i - 1], (pts[i - 1][0] + pts[i][0]) / 2, (pts[i - 1][1] + pts[i][1]) / 2); x.lineTo(...pts[pts.length - 1]); };
      line(); x.lineTo(w, h); x.lineTo(0, h); const g = x.createLinearGradient(0, h * .3, 0, h); g.addColorStop(0, C[0]); g.addColorStop(1, C[1]); x.fillStyle = g; x.fill();
      line(); x.lineWidth = 6; x.strokeStyle = C[1]; x.stroke(); x.save(); x.translate(0, 9); line(); x.lineWidth = 3; x.strokeStyle = "rgba(255,240,225,.45)"; x.stroke(); x.restore();
    },
    /* the player: ferrofluid bristling over a magnet */
    spectrum(x, w, h, b) {
      const base = h - 34, step = (w - 40) / b.length, path = (k, lift) => { x.beginPath(); x.moveTo(8, h - 8); x.lineTo(20, base + lift);
        b.forEach((q, i) => { const px = 20 + i * step, env = .35 + .65 * Math.sin((i + .5) / b.length * Math.PI), tip = base + lift - Math.max(.03, q) * env * k; x.bezierCurveTo(px + step * .34, base + lift, px + step * .46, tip + 14, px + step * .5, tip); x.bezierCurveTo(px + step * .54, tip + 14, px + step * .66, base + lift, px + step, base + lift); });
        x.lineTo(w - 8, h - 8); x.quadraticCurveTo(w / 2, h + 6, 8, h - 8); };
      const g = x.createLinearGradient(0, 0, 0, h); g.addColorStop(0, "#ffb347"); g.addColorStop(.6, "#ff5b3e"); g.addColorStop(1, "#c4253a"); path(h * .95, 0); x.fillStyle = g; x.fill(); path(h * .5, 12); x.fillStyle = "#4a2160"; x.fill();
    },
  };
})();
