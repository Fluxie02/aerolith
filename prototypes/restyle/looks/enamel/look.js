(() => {
  const GOLD = "#e3b75c", CREAM = "#f7ecd0";
  const DEEP = ["#1f3a9c", "#8c2a1c", "#0d6c53", "#8a6416"], LIT = ["#4d7bff", "#ff5a38", "#22c795", "#ffc33d"];
  const WS = ["#1f3a9c", "#0d6c53", "#a22e1b", "#0b6478", "#7d2560"];
  const P = (cx, cy, r, a) => (cx + Math.cos(a) * r).toFixed(1) + " " + (cy + Math.sin(a) * r).toFixed(1);
  const cell = (cx, cy, r0, r1, a, b) => `M${P(cx, cy, r1, a)}A${r1} ${r1} 0 0 1 ${P(cx, cy, r1, b)}L${P(cx, cy, r0, b)}A${r0} ${r0} 0 0 0 ${P(cx, cy, r0, a)}Z`;
  /* a jewelled band: 8 arcs of 8 cells, one arc per core; lit cells = that core's load */
  const band = (cx, cy, r0, r1) => { let s = `<g class="e-band">`; for (let i = 0; i < 64; i++) { const a = -2.65 + i * 5.3 / 64, d = cell(cx, cy, r0, r1, a + .006, a + 5.3 / 64 - .006), c = (i >> 3) % 4; s += `<path class="e-cell" style="fill:${DEEP[c]}" d="${d}"/><path class="e-lit" data-c="${i >> 3}" data-k="${i % 8}" style="fill:${LIT[c]};transition-delay:${(i % 8) * 60}ms" d="${d}"/>`; } return s + "</g>"; };
  const svgUrl = (w, h, body) => `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' width='${w}' height='${h}' viewBox='0 0 ${w} ${h}'>${body}</svg>`)}")`;
  /* the doors: the two leaves together make AEROLITH's own ring, arcs and ticks */
  function door() {
    const x = 156, y = 150; let s = "";
    const col = ["#c93c24", "#0f8060", "#ffc33d", "#f7ecd0"];
    for (let i = 0; i < 24; i++) { const a = i * Math.PI / 12; s += `<path d='${cell(x, y, 80, 122, a + .012, a + Math.PI / 12 - .012)}' fill='${col[i % 4]}' stroke='${GOLD}' stroke-width='2'/>`; }
    for (let i = 0; i < 12; i++) { const a = i * Math.PI / 6 + Math.PI / 12; s += `<path d='${cell(x, y, 40, 70, a - .25, a + .25)}' fill='${i % 2 ? "#1795b0" : "#2c4fc4"}' stroke='${GOLD}' stroke-width='2'/>`; }
    s += `<circle cx='${x}' cy='${y}' r='29' fill='#ffc33d' stroke='${GOLD}' stroke-width='3'/><circle cx='${x}' cy='${y}' r='132' fill='none' stroke='${GOLD}' stroke-width='1.5'/>`;
    for (let i = 0; i < 90; i++) { const a = i * Math.PI / 45; s += `<path d='M${P(x, y, 134, a)}L${P(x, y, i % 5 ? 139 : 146, a)}' stroke='${GOLD}' stroke-width='1.5'/>`; }
    return svgUrl(312, 339, s);
  }
  function corners(a, b, pa, pb) {
    const q = (rot) => svgUrl(46, 46, `<g transform='rotate(${rot} 23 23)' stroke='${GOLD}' stroke-width='1.5'><path d='${cell(0, 0, 0, 16, 0, Math.PI / 2)}' fill='#c93c24'/><path d='${cell(0, 0, 16, 29, 0, .76)}' fill='#2c4fc4'/><path d='${cell(0, 0, 16, 29, .8, Math.PI / 2)}' fill='#0f8060'/><path d='${cell(0, 0, 33, 40, .1, 1.47)}' fill='#ffc33d'/></g>`);
    return `${q(a)} ${pa} no-repeat,${q(b)} ${pb} no-repeat`;
  }
  const css = document.createElement("style"); css.textContent = `#stage{--door:${door()};--head-corners:${corners(0, 90, "0 0", "100% 0")};--foot-corners:${corners(270, 180, "0 100%", "100% 100%")}}`; document.head.append(css);

  const NS = "http://www.w3.org/2000/svg";
  const addSvg = (parent, html, before) => { const t = document.createElementNS(NS, "svg"); t.innerHTML = html; [...t.childNodes].forEach((n) => parent.insertBefore(n, before || null)); };
  function light(api) {
    api.$$(".e-lit").forEach((p) => p.classList.toggle("on", +p.dataset.k < Math.max(1, Math.round(api.S.cores[+p.dataset.c] / 100 * 11))));
  }
  function pour(el, color, from = -1) {
    if (!el || AERO.reduced) return; const s = document.createElement("i"); s.className = "pour"; s.setAttribute("aria-hidden", "true");
    if (color) s.style.background = color; if (getComputedStyle(el).position === "static") el.style.position = "relative"; el.classList.add("clip"); el.append(s);
    s.animate([{ transform: `translateX(${from * 105}%) skewX(-18deg)`, opacity: .9 }, { transform: `translateX(${-from * 5}%) skewX(6deg)`, opacity: .8, offset: .45 }, { transform: `translateX(${from * 2}%) skewX(-2deg)`, opacity: .6, offset: .65 }, { transform: "none", opacity: 0 }], { duration: 750, easing: "ease-out" }).onfinish = () => { s.remove(); el.classList.remove("clip"); };
  }
  let halo = false;
  window.LOOK = {
    defs: `<radialGradient id="egloss" cx=".38" cy=".22" r=".85"><stop offset="0" stop-color="#fff" stop-opacity=".22"/><stop offset=".45" stop-color="#fff" stop-opacity=".03"/><stop offset="1" stop-color="#000" stop-opacity=".34"/></radialGradient>`,
    render(api) {
      const { CX, CY, R, S, $, $$ } = api, ring = $(".f-ring"); halo = false;
      if (ring) {
        const col = WS[S.ws - 1], r = 330;
        let s = `<clipPath id="edisc"><circle cx="${CX}" cy="${CY}" r="${r}"/></clipPath><circle class="e-disc" cx="${CX}" cy="${CY}" r="${r}" style="fill:${col}"/><g clip-path="url(#edisc)"><rect class="e-pour" x="${CX - r}" y="${CY - r}" width="${r * 2}" height="${r * 2}" style="fill:${col}"/></g><circle class="e-gloss" cx="${CX}" cy="${CY}" r="${r}"/>`;
        for (const k of [.61, .69, .79]) s += `<circle class="e-hair" cx="${CX}" cy="${CY}" r="${R * k}"/>`;
        addSvg(ring, s, ring.firstChild);
        addSvg(ring, band(CX, CY, R * .912, R * 1.005) + `<circle class="e-bead" r="8"/>`); halo = !api.S.screen.match(/command|windows|systems|signal|routines|ai|settings/);
        const second = $(".f-second"); let t = ""; const col2 = ["#1f3a9c", "#0d6c53", "#8c2a1c", "#8a6416"];
        for (let i = 0; i < 20; i++) if (i % 4 !== 3) { const a = -2.8 + i * .24; t += `<path class="e-gem" style="fill:${col2[(i >> 2) % 4]}" d="${cell(1574, 421, 605 * .9, 605 * .945, a, a + .22)}"/>`; }
        for (let k = 0; k < 7; k++) t += `<circle class="e-gem" style="fill:${LIT[k % 4]}" cx="${1920 * (.5 + k * .024)}" cy="194" r="5"/>`;
        addSvg(second.parentNode, t, second.nextSibling);
      }
      const lf = $(".lfield");
      if (lf) addSvg(lf, `<circle cx="538" cy="529" r="300"/>` + band(538, 529, 308, 340));
      light(api); this.frame(performance.now() / 1000, 0, api);
      const panel = $(".panel:not(.auth)"); if (panel && api.S.screen !== from) pour(panel, "#ffc33d");
      from = api.S.screen;
    },
    frame(t, dt, api) {
      const bead = api.$(".e-bead"), { CX, CY, R } = api;
      const n = api.now(), sec = n.getSeconds();
      if (bead && bead.dataset.s !== String(sec)) { bead.dataset.s = sec; const a = sec / 60 * Math.PI * 2 - Math.PI / 2; bead.setAttribute("cx", CX + Math.cos(a) * R * 1.035); bead.setAttribute("cy", CY + Math.sin(a) * R * 1.035); }
      const x = api.back; x.clearRect(0, 60, 1040, 1020); if (!halo) return;
      const b = api.bands(t); x.lineCap = "round"; x.lineWidth = 7;
      for (let i = 0; i < 72; i++) { const a = i / 72 * Math.PI * 2 - Math.PI / 2; if (a > 1.85 && a < 2.75) continue; const v = b[(i < 36 ? i : 71 - i) % 32], r0 = R * 1.12, r1 = r0 + 6 + v * 46; x.strokeStyle = LIT[(i / 9 | 0) % 4]; x.globalAlpha = .85; x.beginPath(); x.moveTo(CX + Math.cos(a) * r0, CY + Math.sin(a) * r0); x.lineTo(CX + Math.cos(a) * r1, CY + Math.sin(a) * r1); x.stroke(); }
      x.globalAlpha = 1;
    },
    trace(x, w, h, d, key) {
      const col = { cpu: "#e0492e", mem: "#14936f", net: "#1795b0", gpu: "#e8a51c" }[key], pts = d.map((v, i) => [i / (d.length - 1) * w, h - 16 - v / 100 * (h - 40) * (key === "mem" ? 1.3 : 1.5)]);
      x.strokeStyle = "#e3b75c45"; x.lineWidth = 2; for (let i = 1; i < 8; i++) { x.beginPath(); x.moveTo(i * w / 8, 0); x.lineTo(i * w / 8, h); x.stroke(); }
      x.beginPath(); x.moveTo(0, h); pts.forEach((p) => x.lineTo(...p)); x.lineTo(w, h); x.fillStyle = col; x.fill();
      x.beginPath(); pts.forEach((p) => x.lineTo(...p)); x.strokeStyle = "#f2cd77"; x.lineWidth = 6; x.lineJoin = "round"; x.stroke();
    },
    spectrum(x, w, h, b) {
      const n = 16, cw = w / n, ch = h / 12, paths = [new Path2D(), new Path2D(), new Path2D(), new Path2D(), new Path2D()];
      for (let i = 0; i < n; i++) { const on = Math.max(1, Math.round((b[i * 2] + b[i * 2 + 1]) * 6.5)); for (let k = 0; k < 12; k++) paths[k < on ? i >> 2 : 4].rect(i * cw + 4, h - (k + 1) * ch + 3, cw - 8, ch - 6); }
      x.strokeStyle = "#f2cd77"; x.lineWidth = 2; paths.forEach((p, c) => { x.fillStyle = LIT[c] || "#ffffff12"; x.fill(p); if (c < 4) x.stroke(p); });
    },
  };
  let from = "", lastWs = 1;
  addEventListener("aero", ({ detail: e }) => {
    const api = window.AERO, { $, $$, S } = api;
    if (e.type === "second") light(api);
    if (e.type === "workspace") {
      const col = WS[e.ws - 1], dir = e.ws >= lastWs ? 1 : -1; lastWs = e.ws; const disc = $(".e-disc"), r = $(".e-pour");
      if (disc && r) { r.style.fill = col; const done = () => (disc.style.fill = col); if (api.reduced) done(); else r.animate([{ transform: `translateX(${dir * 660}px)` }, { transform: `translateX(${-dir * 24}px)`, offset: .7 }, { transform: "none" }], { duration: 620, easing: "cubic-bezier(.3,.7,.3,1)" }).onfinish = done; }
      pour($(`.station[data-ws="${e.ws}"]`), "#fff3c4", -dir); const n = $(".numeral"); if (n && !api.reduced) n.animate([{ transform: `translateX(${dir * 40}px)`, opacity: 0 }, { transform: "none", opacity: 1 }], { duration: 420, easing: "cubic-bezier(.3,1.5,.5,1)" });
    }
    if (e.type === "press" && !e.el.matches(".aperture,.station,[data-ws]")) pour(e.el);
    if (e.type === "select") pour(e.el);
    if (e.type === "step") { const el = $(".step.done:nth-child(" + e.step + ")") || $$(".act")[e.step - 1]; pour(el, "#8fe0b4"); }
    if (e.type === "slide") e.el.querySelector("b").animate([{ transform: "scale(1.3)" }, { transform: "none" }], { duration: 250 });
    if (e.type === "hatch") pour($(".btn.open"), "#ffc33d");
    if (e.type === "play") pour($(".playing"), "#ffc33d", e.playing ? -1 : 1);
    if (e.type === "scheme" || e.type === "apply") pour($(".specimen"), "#ffc33d");
    if (e.type === "deny") pour($(".auth .ask"), "#e0492e", 1);
    if (e.type === "type") pour(e.el.closest(".ask"), "#fbe6a6");
    if (e.type === "unlock") $$(".lfield .e-lit").forEach((p) => p.classList.add("on"));
  });
})();
