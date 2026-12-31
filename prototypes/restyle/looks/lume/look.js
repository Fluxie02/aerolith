(() => {
  const P = (r, a, x = 0, y = 0) => [(x + Math.cos(a) * r).toFixed(1), (y + Math.sin(a) * r).toFixed(1)];
  const svg = (w, h, body, cls = "") => `<svg class="${cls}" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" aria-hidden="true">${body}</svg>`;
  const grad = (id, a, b, c) => `<linearGradient id="${id}" x1="0" y1="0" x2="1" y2="1"><stop stop-color="${a}"/><stop offset=".5" stop-color="${b}"/><stop offset="1" stop-color="${c}"/></linearGradient>`;
  const R = 367;
  const defs = grad("gold1", "#fff1e2", "#f3bb92", "#c98159") + grad("gold2", "#c8815a", "#8e4a2d", "#d8956c") +
    `<radialGradient id="rehaut" gradientUnits="userSpaceOnUse" cx="518" cy="594" r="${R * 1.11 + 17}"><stop offset=".905" stop-color="#021017"/><stop offset=".945" stop-color="#14546a"/><stop offset=".985" stop-color="#2b7488"/><stop offset="1" stop-color="#e3a57f"/></radialGradient>`;

  /* applied markers, railway track, rehaut and lume plots */
  function furniture(api) {
    const { CX, CY } = api, c = (cls, r, extra = "") => `<circle class="${cls}" cx="${CX}" cy="${CY}" r="${r.toFixed(1)}" ${extra}/>`;
    let s = c("m-rehaut", R * 1.11) + c("m-lip", R * 1.11 - 17) + c("m-rail", R * 1.022) + c("m-rail", R * 1.052) + c("m-min", R * 1.037, 'pathLength="240"') + c("m-five", R * 1.037, 'pathLength="240"');
    for (let h = 0; h < 12; h++) {
      const a = h * Math.PI / 6 - Math.PI / 2, wide = h % 3 === 0 ? 8 : 5.5, r0 = R * .915, r1 = R * .995, deg = a * 180 / Math.PI;
      const quad = (y0, y1) => `M${r0} ${y0}L${r1} ${y0 * 1.15}L${r1} ${y1 * 1.15}L${r0} ${y1}Z`;
      s += `<g transform="translate(${CX + 2} ${CY + 5}) rotate(${deg})"><path class="m-shadow" d="${quad(-wide, wide)}"/></g><g transform="translate(${CX} ${CY}) rotate(${deg})"><path class="m-a" d="${quad(-wide, 0)}"/><path class="m-b" d="${quad(0, wide)}"/></g>`;
    }
    for (let i = 0; i < 60; i++) {
      const a = i * Math.PI / 30 - Math.PI / 2, [x, y] = P(R * .955, a, CX, CY), five = i % 5 === 0, [u, v] = five ? P(R * .885, a, CX, CY) : [x, y];
      s += `<circle class="m-dot" cx="${u}" cy="${v}" r="${five ? 5 : 2.6}"/>`;
    }
    return `<g class="f-lume">${s}</g>`;
  }

  const glow = (x, y, r, i) => `<i class="glow" data-i="${i}" style="left:${x}px;top:${y}px;width:${r * 2}px;height:${r * 2}px;margin:-${r}px"></i>`;
  const lume = (cx, cy, at) => Array.from({ length: 60 }, (_, i) => { const five = i % 5 === 0, [x, y] = P(at(five), i * Math.PI / 30 - Math.PI / 2, cx, cy); return glow(x, y, five ? 6 : 4, i); }).join("");

  /* the movement under glass */
  function movement() {
    const jewel = (x, y, r = 7) => `<circle cx="${x}" cy="${y}" r="${r + 5}" fill="#f0b48c"/><circle cx="${x}" cy="${y}" r="${r}" fill="#a91f4c"/><circle cx="${x - 2}" cy="${y - 2}" r="${r / 3}" fill="#ffb3c8"/>`;
    const screw = (x, y) => `<circle cx="${x}" cy="${y}" r="7" fill="#3b63c4"/><path d="M${x - 5} ${y - 3}L${x + 5} ${y + 3}" stroke="#0e1f4d" stroke-width="2"/>`;
    const stripes = `<pattern id="geneva" width="34" height="34" patternUnits="userSpaceOnUse" patternTransform="rotate(38)"><rect width="34" height="34" fill="#46545a"/><rect width="17" height="34" fill="url(#gs)"/></pattern><linearGradient id="gs"><stop stop-color="#38464d"/><stop offset=".6" stop-color="#6d7c80"/><stop offset="1" stop-color="#46545a"/></linearGradient>`;
    let spring = "M240 250"; for (let i = 1; i < 130; i++) { const [x, y] = P(3 + i * .27, i * .28, 240, 250); spring += `L${x} ${y}`; }
    let wheel = `<circle cx="240" cy="250" r="50" fill="none" stroke="#f0b48c" stroke-width="7"/><path d="M190 250H290" stroke="#f0b48c" stroke-width="5"/>`; for (let i = 0; i < 12; i++) { const [x, y] = P(55, i * Math.PI / 6, 240, 250); wheel += `<circle cx="${x}" cy="${y}" r="3.5" fill="#ffd9bd"/>`; }
    return `<svg class="movement" viewBox="0 0 331 349" preserveAspectRatio="none" aria-hidden="true"><defs>${stripes}</defs><rect width="331" height="349" fill="#14232a"/><path d="M-5 -5H336V120C260 130 230 90 200 150S120 250 -5 232Z" fill="url(#geneva)" stroke="#e3a57f" stroke-width="2"/><path d="M-5 262C90 250 130 270 160 320L180 354H-5Z" fill="url(#geneva)" stroke="#e3a57f" stroke-width="2"/><circle cx="240" cy="250" r="72" fill="#08151b" stroke="#e3a57f" stroke-width="2"/><g class="bal">${wheel}</g><path d="${spring}" fill="none" stroke="#8fb4ff" stroke-width="1.4"/><path d="M336 190C290 196 262 222 246 244" fill="none" stroke="url(#gs)" stroke-width="22" stroke-linecap="round"/>${jewel(240, 250, 8)}${jewel(285, 92)}${jewel(214, 46, 5)}${jewel(60, 312, 6)}${screw(312, 196)}${screw(308, 24)}${screw(24, 334)}<rect width="331" height="349" fill="#06151c" opacity=".38"/></svg>`;
  }

  const hand = () => svg(460, 60, `<g transform="translate(110 30)"><path d="M0 -4L-48 -4.5A20 20 0 1 0 -48 4.5L0 4Z" fill="#2f5ac0"/><circle cx="-66" r="9" fill="#0b2f3d"/><path d="M0 -5L196 -2.5L214 -11L296 0L214 11L196 2.5L0 5Z" fill="#2f5ac0"/><path d="M0 -5L196 -2.5L214 -11L296 0H0Z" fill="#8fb0f8"/><path d="M218 -4L270 0L218 4Z" fill="#dff6e4"/><circle r="17" fill="url(#gold1)"/><circle r="7" fill="#24479e"/></g>`);
  const sweeper = (len) => svg(800, 800, `<g transform="translate(400 400)"><path d="M-1 0L-.6 ${-len}H.6L1 0Z" stroke="#ffc9a6" stroke-width="1" fill="#ffc9a6"/><path d="M0 0V74" stroke="#ffc9a6" stroke-width="4"/><circle cy="82" r="11" fill="none" stroke="#ffc9a6" stroke-width="4"/><circle cy="${-len * .84}" r="7" fill="#dff6e4" stroke="#ffc9a6" stroke-width="2.5"/><circle r="8" fill="#ffc9a6"/><circle r="2.5" fill="#3a1d10"/></g>`);

  let sweep = null, plots = [], lastWs = 1, hot = -1;
  const charge = (i, delay = 0) => { const e = plots[((i % 60) + 60) % 60]; if (!e) return; setTimeout(() => { e.classList.add("on"); e.getBoundingClientRect(); requestAnimationFrame(() => requestAnimationFrame(() => e.classList.remove("on"))); }, delay); };
  const all = (ms = 12) => plots.forEach((_, i) => charge(i, i * ms));
  const plotAt = (api, x, y) => Math.round((Math.atan2(y - api.CY, x - api.CX) + Math.PI / 2) * 30 / Math.PI);

  let wired = false;
  function wire(api) {
    if (wired) return; wired = true; const stage = document.getElementById("stage");
    const local = (x, y) => { const b = stage.getBoundingClientRect(), k = b.width / 1920; return [(x - b.left) / k, (y - b.top) / k]; };
    addEventListener("pointermove", (e) => { const [x, y] = local(e.clientX, e.clientY), lock = api.S.screen === "lock", c = lock ? { CX: 538, CY: 529 } : api; const d = Math.hypot(x - c.CX, y - c.CY); if (d > 270 && d < 440) { const i = plotAt(c, x, y); charge(i - 1); charge(i); charge(i + 1); } });
    api.on((e) => {
      if (e.type === "press" && (e.x || e.y)) { const [x, y] = local(e.x, e.y), s = document.createElement("i"); s.className = "spark"; s.setAttribute("aria-hidden", "true"); s.style.cssText = `left:${x}px;top:${y}px`; stage.append(s); setTimeout(() => s.remove(), 650); }
      if (e.type === "workspace") { const from = plotAt(api, api.station(lastWs - 1).x, api.station(lastWs - 1).y), to = plotAt(api, e.at.x, e.at.y), step = Math.sign(to - from) || 1; for (let i = from, n = 0; ; i += step, n++) { charge(i, n * 40); if (i === to || n > 60) break; } lastWs = e.ws; const q = api.$(".numeral"); if (q) { q.classList.remove("pop"); q.offsetWidth; q.classList.add("pop"); } }
      if (e.type === "hatch" || e.type === "scheme" || e.type === "apply" || e.type === "unlock") all(e.type === "hatch" && !e.open ? 4 : 14);
      if (e.type === "step") for (let i = Math.floor(60 * e.step / e.of); i < 60 * Math.min(e.of, e.step + 1) / e.of; i++) charge(i, (i % 20) * 20);
      if (e.type === "play") all(8); if (e.type === "second") window.LOOK.hot(api);
    });
  }

  window.LOOK = {
    defs,
    render(api) {
      wire(api); const { $, $$, S } = api, stage = $("#stage") || document.getElementById("stage"), field = $(".field"), lock = $(".lfield");
      const div = (cls, x, y, html) => { const d = document.createElement("div"); d.className = cls; d.setAttribute("aria-hidden", "true"); d.style.cssText = `left:${x}px;top:${y}px`; d.innerHTML = html; return d; };
      sweep = null;
      if (field) {
        field.before(div("dial", api.CX, api.CY, `<i class="plate"></i><i class="sun"></i>`));
        field.querySelector(".f-ring").insertAdjacentHTML("afterend", furniture(api));
        const d = div("sweep", api.CX, api.CY, sweeper(372)); field.after(d); sweep = d; field.after(div("lumes", 0, 0, lume(api.CX, api.CY, (five) => R * (five ? .885 : .955))));
      }
      if (lock) {
        lock.before(div("dial", 538, 529, `<i class="plate"></i><i class="sun"></i>`));
        lock.after(div("lumes", 0, 0, lume(538, 529, () => 322))); const d = div("sweep", 538, 529, sweeper(372)); lock.after(d); sweep = d;
        const h = d.firstElementChild; h.style.maskImage = `radial-gradient(circle at ${getComputedStyle(h).transformOrigin.split(" ").slice(0, 2).join(" ")}, #0000 262px, #000 270px)`; // the time stays clear
      }
      plots = $$(".glow");
      const n = $(".needle"); if (n) n.insertAdjacentHTML("beforeend", hand().replace("url(#gold1)", "#f3bb92"));
      const a = $(".aperture"); if (a) { $(".well", a).insertAdjacentHTML("beforebegin", movement()); $(".well", a).insertAdjacentHTML("afterend", `<i class="glass" aria-hidden="true"></i>`); }
      this.hot(api); lastWs = S.ws; this.frame(0, 0, api);
      if (S.screen === "desktop" || S.screen === "lock") all(18);
    },
    hot(api) { api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => c.classList.toggle("hot", api.S.cores[i] > 35))); },
    frame(t, dt, api) {
      if (!sweep) return; const d = api.now(), s = d.getSeconds() + (api.reduced ? 0 : Math.floor(d.getMilliseconds() / 125) / 8), deg = s * 6;
      sweep.firstElementChild.style.transform = `rotate(${deg}deg)`; const i = Math.floor(deg / 6); if (i !== hot) { hot = i; charge(i); }
    },
    trace(x, w, h, data, key) {
      const col = { cpu: "#22489f", mem: "#a4542b", net: "#0f7f74", gpu: "#173f50" }[key], pt = (v, i) => [i / (data.length - 1) * (w - 14), h - 10 - v / 100 * (h - 24)];
      x.lineWidth = 1; x.strokeStyle = "#a98b5540"; for (let j = 1; j < 24; j++) { x.beginPath(); for (let k = 0; k <= w; k += 12) x.lineTo(k, j * 11 + Math.sin(k / 24 + j * .5) * 3); x.stroke(); }
      x.beginPath(); data.forEach((v, i) => x.lineTo(...pt(v, i))); x.lineTo(w - 14, h); x.lineTo(0, h); x.closePath(); x.fillStyle = col + "2e"; x.fill();
      x.beginPath(); data.forEach((v, i) => x.lineTo(...pt(v, i))); x.strokeStyle = col; x.lineWidth = 5; x.lineJoin = "round"; x.stroke();
      const [px, py] = pt(data[data.length - 1], data.length - 1); x.fillStyle = "#e59a6e"; x.beginPath(); x.arc(px, py, 10, 0, 7); x.fill(); x.lineWidth = 3; x.stroke();
    },
    spectrum(x, w, h, bands, t) {
      const cx = w / 2, cy = h / 2, r = 92; x.lineCap = "round";
      for (let i = 0; i < 64; i++) { const v = bands[i < 32 ? i : 63 - i], a = i * Math.PI / 32 - Math.PI / 2 + Math.PI / 64; x.strokeStyle = v > .45 ? "#f0b48c" : v > .15 ? "#86f7e2" : "#f4ebd2"; x.lineWidth = 7; x.beginPath(); x.moveTo(...P(r, a, cx, cy)); x.lineTo(...P(r + 8 + v * 80, a, cx, cy)); x.stroke(); }
      x.lineWidth = 2; x.strokeStyle = "#e3a57f"; for (const k of [74, 54]) { x.beginPath(); x.arc(cx, cy, k, 0, 7); x.stroke(); }
      const a = t * 1.4; x.lineWidth = 6; x.strokeStyle = "#8fb0f8"; x.beginPath(); x.moveTo(...P(-14, a, cx, cy)); x.lineTo(...P(52, a, cx, cy)); x.stroke(); x.fillStyle = "#f4ebd2"; x.beginPath(); x.arc(cx, cy, 8, 0, 7); x.fill();
    },
  };

})();
