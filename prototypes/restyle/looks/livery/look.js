(() => {
  /* one stripe: in from the strip, round the left of the ring band, over the hatch doors, down into the bus */
  const CX = 518, CY = 594, BR = 367 * .955;
  const bez = (a, b, c, d, n = 40) => Array.from({ length: n + 1 }, (_, i) => { const t = i / n, u = 1 - t; return [0, 1].map((k) => u * u * u * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t * t * t * d[k]); });
  const arc = Array.from({ length: 61 }, (_, i) => { const a = -Math.PI / 2 - i / 60 * Math.PI; return [CX + Math.cos(a) * BR, CY + Math.sin(a) * BR]; });
  const path = [...bez([1010, -20], [930, 150], [760, CY - BR], [CX, CY - BR]), ...arc.slice(1), ...bez([CX, CY + BR], [880, CY + BR], [900, 610], [1140, 572]).slice(1), ...bez([1140, 572], [1360, 536], [1520, 500], [1660, 610]).slice(1), ...bez([1660, 610], [1800, 722], [1780, 890], [1746, 1040]).slice(1)];
  const off = (d) => "M" + path.map((p, i) => { const a = path[Math.max(0, i - 1)], b = path[Math.min(path.length - 1, i + 1)], x = b[0] - a[0], y = b[1] - a[1], l = Math.hypot(x, y) || 1; return (p[0] - y / l * d).toFixed(1) + " " + (p[1] + x / l * d).toFixed(1); }).join("L");
  const STRANDS = [["b", 0], ["w", 21], ["o", 31], ["y", 46]];
  const stripes = () => STRANDS.map(([c, d]) => `<path class="stripe st-${c}" d="${off(d)}"/>`).join("");
  const len = [0]; for (let i = 1; i < path.length; i++) len.push(len[i - 1] + Math.hypot(path[i][0] - path[i - 1][0], path[i][1] - path[i - 1][1]));

  /* paint blocks behind the right-hand instruments */
  const blocks = `<g class="paint"><path class="paint" style="fill:#1033a6" d="M1322 28H1920V428L1300 446Z"/><path class="paint" style="fill:#ff4a1c" d="M1300 452L1920 434V458L1299 470Z"/><path class="paint" style="fill:#ffd21f" d="M1299 476L1920 465V474L1299 482Z"/></g>`;

  let segs = [], glint = null, rev = 0, vel = 0, lit = -1, drawn = 0, dist = 0, kickT = 0;
  const kick = (n) => { vel += n; };
  const restart = (el, c) => { el.classList.remove(c); void el.offsetWidth; el.classList.add(c); clearTimeout(kickT); kickT = setTimeout(() => el.classList.remove(c), 600); };
  const colour = (api) => api.$$(".core").forEach((c, i) => { const v = api.S.cores[i % 8]; c.classList.toggle("hot", v > 40); c.classList.toggle("max", v > 65); });

  window.LOOK = {
    render(api) {
      const svg = api.$(".field"), stage = document.getElementById("stage"); segs = []; glint = null; lit = -1;
      if (svg) {
        const ring = svg.querySelector(".f-ring");
        if (api.S.screen === "desktop" || api.S.screen === "notices") svg.querySelector(".f-second").insertAdjacentHTML("afterend", blocks);
        ring.insertAdjacentHTML("beforebegin", `<g class="paint">${stripes()}</g>`);
        ring.querySelector(".f-annulus").style.stroke = "#1033a6";
        segs = api.$$(".f-seg", ring);
        glint = document.createElement("i"); glint.className = "glint"; glint.setAttribute("aria-hidden", "true"); svg.after(glint);
      }
      const s = stage.getBoundingClientRect(), k = s.width / 1920;
      api.$$(".leaf").forEach((leaf) => {
        const r = leaf.getBoundingClientRect(), x = (r.x - s.x) / k, y = (r.y - s.y) / k, w = r.width / k, h = r.height / k;
        leaf.insertAdjacentHTML("afterbegin", `<svg aria-hidden="true" style="left:-2px;top:-2px" width="${w}" height="${h}" viewBox="${x} ${y} ${w} ${h}">${stripes()}</svg>`);
      });
      api.$$(".panel").forEach((p) => [[14, 68], [null, 68], [14, -58], [null, -58]].forEach(([l, t]) => { const i = document.createElement("i"); i.className = "dz"; i.setAttribute("aria-hidden", "true"); i.style.cssText = (l ? "left:14px;" : "right:14px;") + (t > 0 ? `top:${t}px` : "bottom:58px"); p.append(i); }));
      colour(api); kick(2.2);
    },
    /* rev counter: idles on CPU load, breathes with the music, kicks on launch */
    frame(t, dt, api) {
      vel += (-rev * 90 - vel * 11) * dt; rev += vel * dt;
      if (segs.length && t - drawn > .09) {
        drawn = t;
        const beat = api.S.playing && !api.reduced && /desktop|notices/.test(api.S.screen) ? api.bands(t)[2] * 4 : 0, n = Math.round(Math.max(0, Math.min(64, 14 + api.S.cpu * .55 + beat + rev * 110)));
        if (n !== lit) { lit = n; segs.forEach((s, i) => { s.classList.toggle("lit", i < n); s.classList.toggle("y", i >= 44 && i < 54); s.classList.toggle("o", i >= 54); }); }
      }
      if (glint && !api.reduced) {
        dist = (dist + dt * (90 + api.S.cpu * 4 + Math.max(0, rev) * 2500)) % len[len.length - 1];
        let i = 1; while (len[i] < dist) i++;
        const a = path[i - 1], b = path[i], f = (dist - len[i - 1]) / (len[i] - len[i - 1] || 1);
        glint.style.transform = `translate(${a[0] + (b[0] - a[0]) * f}px,${a[1] + (b[1] - a[1]) * f}px) rotate(${Math.atan2(b[1] - a[1], b[0] - a[0])}rad)`;
      }
    },
    trace(x, w, h, data, key) {
      const pt = (v, i) => [i / (data.length - 1) * w, h - 8 - Math.min(96, v) / 100 * (h - 20)];
      x.fillStyle = "#c9d0ea"; for (let i = 1; i < 4; i++) x.fillRect(0, i * h / 4, w, 2);
      x.beginPath(); x.moveTo(0, h); data.forEach((v, i) => x.lineTo(...pt(v, i))); x.lineTo(w, h); x.fillStyle = key === "mem" ? "#ffd21f" : "#1033a6"; x.fill();
      x.beginPath(); data.forEach((v, i) => x.lineTo(...pt(v, i))); x.lineJoin = "round"; x.strokeStyle = key === "mem" ? "#0a1650" : "#ff4a1c"; x.lineWidth = 7; x.stroke();
      const [px, py] = pt(data[data.length - 1], data.length - 1); x.fillStyle = "#0a1650"; x.beginPath(); x.arc(px - 9, py, 9, 0, 7); x.fill();
    },
    spectrum(x, w, h, bands) {
      for (let i = 0; i < 24; i++) {
        const v = bands[i], bw = (w - 36) / 24, top = h - Math.max(10, v * h * .96);
        for (let y = h - 14; y >= top; y -= 18) { const q = 1 - y / h, sk = (h - y) * .12; x.fillStyle = q > .66 ? "#ff4a1c" : q > .4 ? "#ffd21f" : "#fbfaf5"; x.beginPath(); x.moveTo(i * bw + sk + 2, y + 13); x.lineTo(i * bw + sk + bw - 5, y + 13); x.lineTo(i * bw + sk + bw - 3, y); x.lineTo(i * bw + sk + 4, y); x.fill(); }
      }
    },
  };
  addEventListener("aero", (ev) => {
    const e = ev.detail, api = window.AERO, stage = document.getElementById("stage");
    if (e.type === "second") colour(api);
    if (e.type === "workspace") { kick(2.6); restart(stage, "kick"); }
    if (e.type === "app" || e.type === "apply" || e.type === "unlock") kick(5);
    if (e.type === "press" && e.el.closest(".socket,.result,.routine,.btn")) kick(3.2);
    if (e.type === "step" || e.type === "hatch" || e.type === "play") kick(2);
    if (e.type === "slide" || e.type === "type") kick(.5);
  });
})();
