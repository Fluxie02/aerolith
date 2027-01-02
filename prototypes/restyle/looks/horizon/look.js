/* Horizon: an atmosphere with a true horizon behind the same instrument. Light follows the shell clock; the horizon banks and settles. */
(() => {
  const NS = "http://www.w3.org/2000/svg";
  /* hour, zenith, mid sky, glow at the horizon, ground at the horizon, deep ground. All stay light enough for ink text. */
  const LIGHT = [
    [0, "#8ea9cc", "#aec2da", "#d5d9dc", "#b9aa9a", "#98897e"], [6, "#93b8e8", "#cddcf0", "#ffe0cc", "#f2b993", "#d8966f"],
    [9, "#6fbaf2", "#b4ddf8", "#f4f6ee", "#f4cf9c", "#e2b074"], [13, "#5cb0f4", "#a8d8fa", "#eef8fb", "#f2d3a0", "#dfb477"],
    [16.7, "#66b2ee", "#b9def5", "#fff0d2", "#ffc283", "#ee9a55"], [19, "#7fa6da", "#c3cfe6", "#ffd9ae", "#f6a66d", "#d47d4c"],
    [21, "#8ea9cc", "#aec2da", "#d5d9dc", "#b9aa9a", "#98897e"], [24, "#8ea9cc", "#aec2da", "#d5d9dc", "#b9aa9a", "#98897e"]];
  const mix = (a, b, k) => "#" + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - k) + parseInt(b.slice(i, i + 2), 16) * k).toString(16).padStart(2, "0")).join("");
  const light = (api) => {
    const d = api.now(), h = d.getHours() + d.getMinutes() / 60, i = LIGHT.findIndex((l) => l[0] > h), a = LIGHT[i - 1], b = LIGHT[i], k = (h - a[0]) / (b[0] - a[0]), st = document.getElementById("stage");
    ["--s1", "--s2", "--s3", "--g1", "--g2"].forEach((n, j) => st.style.setProperty(n, mix(a[j + 1], b[j + 1], k)));
  };
  let roll = 0, vel = 0, hz, ptr, lastWs = 1;
  const kick = (v) => (vel += v);
  const zone = (v) => (v > 85 ? "r" : v > 60 ? "y" : "g");
  const paint = () => { if (hz) hz.style.transform = `rotate(${roll.toFixed(3)}deg)`; if (ptr) ptr.setAttribute("transform", `rotate(${(roll * 4).toFixed(2)} 518 594)`); };
  /* live values onto existing parts: ring segments are the CPU scale, core bars and disk meters carry airspeed-arc colours */
  const values = (api) => {
    const seg = api.$$(".f-seg"), lit = Math.round(api.S.cpu / 100 * seg.length);
    seg.forEach((s, i) => { s.classList.toggle("lit", i < lit); if (i >= 8) s.dataset.z = i < 38 ? "g" : i < 54 ? "y" : "r"; });
    api.$$(".bars").forEach((b) => api.$$(".core", b).forEach((c, i) => (c.dataset.z = zone(api.S.cores[i]))));
  };
  let wired = false;
  const wire = (api) => {
    wired = true;
    api.on((e) => {
      if (e.type === "workspace") { const d = Math.sign(e.ws - lastWs) || 1; lastWs = e.ws; kick(d * 22); }
      else if (e.type === "hatch") kick(e.open ? -5 : 5);
      else if (e.type === "step") kick(e.step % 2 ? 4 : -4);
      else if (e.type === "deny") kick(22);
      else if (e.type === "unlock") kick(-14);
      else if (e.type === "apply" || e.type === "ask") kick(7);
      else if (e.type === "second") { values(api); light(api); }
      else if (e.type === "slide") e.el.classList.add("moving");
      if (api.reduced) { roll = vel = 0; }
    });
    addEventListener("pointerup", () => api.$$(".slider.moving").forEach((s) => s.classList.remove("moving")));
  };
  window.LOOK = {
    render(api) {
      if (!wired) wire(api);
      light(api);
      const bg = api.$(".bg");
      bg.innerHTML = `<div class="hz" aria-hidden="true"><div class="sky"><i class="band b1"></i><i class="band b2"></i><i class="band b3"></i></div><div class="earth"><i class="band b4"></i><i class="band b5"></i></div><i class="line"></i><div class="ladder">${[-132, -66, 66, 132].map((y, i) => `<i style="top:${y}px;width:${i === 0 || i === 3 ? 92 : 48}px"></i>`).join("")}</div></div>`;
      hz = bg.firstChild; lastWs = api.S.ws; ptr = null;
      const field = api.$(".field");
      if (field) {
        const cross = api.$(".f-cross"); cross.setAttribute("d", "M440 594h48l30 24l30-24h48");
        cross.insertAdjacentHTML("beforebegin", `<path class="cross-shadow" aria-hidden="true" transform="translate(0 4)" d="${cross.getAttribute("d")}"/>`);
        const face = document.createElementNS(NS, "g"); face.setAttribute("class", "bezel"); face.setAttribute("aria-hidden", "true");
        face.innerHTML = `<circle class="rim-shadow" cx="518" cy="602" r="355"/><circle class="rim" cx="518" cy="594" r="355"/><circle class="lip" cx="518" cy="594" r="381"/><circle class="lip in" cx="518" cy="594" r="329"/>`;
        api.$(".f-ring").prepend(face);
        ptr = document.createElementNS(NS, "path"); ptr.setAttribute("class", "roll"); ptr.setAttribute("d", "M518 228l-15-30h30z"); ptr.setAttribute("aria-hidden", "true"); field.append(ptr);
      }
      const lf = api.$(".lfield");
      if (lf) lf.insertAdjacentHTML("afterbegin", `<circle class="rim" cx="538" cy="529" r="358"/><circle class="face" cx="538" cy="529" r="330"/>`);
      api.$$(".disk .meter").forEach((m) => (m.dataset.z = +m.style.getPropertyValue("--v") > .8 ? "y" : "g"));
      values(api); paint();
    },
    frame(t, dt) {
      if (!roll && !vel) return;
      vel += (-42 * roll - 4.6 * vel) * dt; roll = Math.max(-3, Math.min(3, roll + vel * dt));
      if (Math.abs(roll) < .004 && Math.abs(vel) < .02) roll = vel = 0;
      paint();
    },
    /* a tape instrument: ink trace over sky, coloured range arc on the right edge, orange index at the live value */
    trace(x, w, h, d, key) {
      const y = (v) => h - 10 - Math.max(0, Math.min(100, v)) / 100 * (h - 20), W = w - 46;
      x.lineCap = "butt"; x.fillStyle = "#dcecfa"; x.fillRect(0, 0, W, h);
      x.strokeStyle = "#ffffff"; x.lineWidth = 3; for (let v = 25; v < 100; v += 25) { x.beginPath(); x.moveTo(0, y(v)); x.lineTo(W, y(v)); x.stroke(); }
      x.beginPath(); x.moveTo(0, h); d.forEach((v, i) => x.lineTo(i / (d.length - 1) * W, y(v))); x.lineTo(W, h); x.fillStyle = "#ffd9ae"; x.fill();
      x.beginPath(); d.forEach((v, i) => x.lineTo(i / (d.length - 1) * W, y(v))); x.strokeStyle = "#12234a"; x.lineWidth = 6; x.lineJoin = "round"; x.stroke();
      for (const [a, b, c] of [[0, 60, "#1e9e58"], [60, 85, "#f6b800"], [85, 100, "#d7263d"]]) { x.fillStyle = c; x.fillRect(w - 16, y(b), 16, y(a) - y(b)); }
      x.fillStyle = "#12234a"; for (let v = 0; v <= 100; v += 5) x.fillRect(w - 16 - (v % 25 ? 8 : 16), y(v) - 1.5, v % 25 ? 8 : 16, 3);
      const q = y(d[d.length - 1]); x.fillStyle = "#ff6a13"; x.beginPath(); x.moveTo(w - 18, q); x.lineTo(W - 8, q - 17); x.lineTo(W - 8, q + 17); x.closePath(); x.fill(); x.strokeStyle = "#12234a"; x.lineWidth = 3; x.stroke();
    },
    spectrum(x, w, h, b) {
      const n = 24, sh = h / n;
      b.forEach((v, i) => { for (let k = 0; k < n; k++) { const f = k / n; x.fillStyle = f < v ? (f > .8 ? "#d7263d" : f > .58 ? "#f6b800" : "#1e9e58") : "rgba(18,35,74,.08)"; x.fillRect(i * w / 32 + 2, h - (k + 1) * sh + 3, w / 32 - 5, sh - 4); } });
    },
  };
})();
