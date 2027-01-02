/* Tactile: the jog wheel, the lamps, the springs and the painted screens. */
(() => {
  const defs = `<linearGradient id="t-rubber" gradientUnits="userSpaceOnUse" x1="250" y1="330" x2="790" y2="860"><stop offset="0" stop-color="#4a6a5f"/><stop offset=".45" stop-color="#2a463e"/><stop offset="1" stop-color="#172c26"/></linearGradient>
    <radialGradient id="t-dish" cx=".36" cy=".3" r=".8"><stop offset="0" stop-color="#eee8d9"/><stop offset=".7" stop-color="#ded4c0"/><stop offset="1" stop-color="#c9bda7"/></radialGradient>
    <linearGradient id="t-dimple" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0d1d18"/><stop offset="1" stop-color="#55776b"/></linearGradient>`;
  const wheel = (x, y, r, dish) => {
    const p = (a, k) => `${(x + Math.cos(a) * k).toFixed(1)} ${(y + Math.sin(a) * k).toFixed(1)}`;
    let n = ""; for (let i = 0; i < 48; i++) { const a = i * Math.PI / 24; n += `<path class="notch" d="M${p(a, r + 13)}L${p(a, r + 27)}"/><path class="glint" d="M${p(a + .03, r + 13)}L${p(a + .03, r + 26)}"/>`; }
    const d = p(-.87, r - 3).split(" ");
    return `<g class="wheel" aria-hidden="true"><circle class="shadow" cx="${x + 9}" cy="${y + 13}" r="${r}"/>${dish ? `<circle class="dish" cx="${x}" cy="${y}" r="${r - 26}"/>` : ""}<circle class="rubber" cx="${x}" cy="${y}" r="${r}"/><circle class="lip" cx="${x}" cy="${y}" r="${r - 30}"/><g class="turn" style="transform-origin:${x}px ${y}px">${n}<circle class="dimple" cx="${d[0]}" cy="${d[1]}" r="11"/></g></g>`;
  };
  let api, turn = 0, ws = 1;
  const spring = (el, y = 6, ms = 420) => el && !api.reduced && el.animate([{ translate: "0 0" }, { translate: `0 ${y}px`, offset: .2 }, { translate: `0 ${-y / 3}px`, offset: .6 }, { translate: "0 0" }], { duration: ms, easing: "ease-out" });
  const setTurn = (v) => { turn = v; document.getElementById("stage").style.setProperty("--turn", v + "deg"); };
  const lamps = () => { const s = api.S, segs = api.$$(".f-seg"), k = Math.floor(s.pos / s.track[2] * segs.length); segs.forEach((e, i) => { e.classList.toggle("lit", i <= k); e.classList.toggle("head-lamp", i === k); }); };
  const answer = (e) => {
    if (e.type === "press") spring(e.el, e.el.matches(".sector") ? 9 : 5);
    else if (e.type === "workspace") { setTurn(turn + (e.ws - ws) * 24); ws = e.ws; const n = api.$(".numeral"); if (n) { n.classList.remove("pop"); void n.offsetWidth; n.classList.add("pop"); } }
    else if (e.type === "second") lamps();
    else if (e.type === "hatch") { setTurn(turn + (e.open ? 8 : -8)); spring(api.$(".hatch .aperture"), 5, 560); }
    else if (e.type === "step") { setTurn(turn + 12); spring(api.$$(".step,.act")[Math.min(e.step, e.of - 1)], 4); }
    else if (e.type === "type") spring(e.el.closest(".ask"), 2, 180);
    else if (e.type === "select") spring(e.el, 4);
    else if (e.type === "apply") api.$$(".scheme.on,.specimen").forEach((x) => spring(x, 6, 560));
    else if (e.type === "deny") spring(api.$(".unlock"), 8);
  };
  window.LOOK = {
    defs,
    render(a) {
      if (!api) { api = a; a.on(answer); }
      const ring = a.$(".f-ring"); if (ring) { ring.querySelector(".f-tick").insertAdjacentHTML("beforebegin", wheel(a.CX, a.CY, a.R * .955, true)); lamps(); }
      const lk = a.$(".lfield"); if (lk) lk.insertAdjacentHTML("afterbegin", `<defs>${defs}</defs>` + wheel(538, 529, 318, true));
    },
    trace(c, w, h, data, key) {
      const col = { cpu: "#ef7a4e", mem: "#f0bb45", net: "#b9d0a2", gpu: "#efe6d0" }[key], X = (i) => i / (data.length - 1) * (w - 24) + 12, Y = (v) => h - 16 - Math.min(100, v) / 100 * (h - 32);
      c.fillStyle = "rgba(200,225,205,.14)"; for (let x = 24; x < w; x += 48) for (let y = 20; y < h; y += 44) c.fillRect(x, y, 4, 4);
      c.beginPath(); data.forEach((v, i) => c[i ? "lineTo" : "moveTo"](X(i), Y(v))); c.lineJoin = c.lineCap = "round"; c.lineWidth = 7; c.strokeStyle = col; c.stroke();
      c.lineTo(X(data.length - 1), h); c.lineTo(X(0), h); c.globalAlpha = .2; c.fillStyle = col; c.fill(); c.globalAlpha = 1;
      c.beginPath(); c.arc(X(data.length - 1) - 2, Y(data[data.length - 1]), 10, 0, 7); c.fillStyle = "#fff6d8"; c.fill();
    },
    spectrum(c, w, h, b) {
      const cols = 16, cw = w / cols, rows = 11, rh = h / rows;
      for (let i = 0; i < cols; i++) { const v = Math.max(b[i * 2], b[i * 2 + 1]); for (let j = 0; j < rows; j++) { c.fillStyle = j >= Math.ceil(v * rows) ? "#274339" : j > 7 ? "#e0683f" : j > 4 ? "#eeb23a" : "#a9c292"; c.beginPath(); c.roundRect(i * cw + 4, h - (j + 1) * rh + 3, cw - 8, rh - 6, 6); c.fill(); } }
    },
  };
})();
