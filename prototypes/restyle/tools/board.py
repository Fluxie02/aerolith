#!/usr/bin/env python3
"""Write designs.js and thumbs/ for the review board from looks/*/meta.json and their shots."""
import json, pathlib
from PIL import Image
root = pathlib.Path(__file__).resolve().parent.parent
ORDER = ["night5", "night5b", "night5c", "day5", "night4", "night4b", "night4c", "night4d", "day4", "night3", "day3", "day", "night", "afterglow", "heat", "horizon", "anodised", "ferro", "livery", "lume", "tactile", "enamel", "prism"]
SCREENS = [("desktop", "Desktop", "The ring, the hatch, your workspaces and apps."), ("command", "Search", "Find and start anything."), ("windows", "Windows", "Every window on every workspace."), ("systems", "System", "What your PC is doing."), ("signal", "Sound", "Speakers, app volumes and music."),
  ("routines", "Routines", "Several steps with one key."), ("ai", "Assistant", "Ask, then approve each step."), ("settings", "Personalise", "Colour schemes with a live specimen."), ("lock", "Lock screen", "Time and unlock."), ("notices", "Notifications", "Messages over the desktop.")]
(root / "thumbs").mkdir(exist_ok=True); looks = []
for w in ORDER:
    d = root / "looks" / w
    if not (d / "meta.json").exists(): print("missing", w); continue
    m = json.loads((d / "meta.json").read_text()); shots = [s for s, _, _ in SCREENS if (d / "shots" / f"{s}.jpg").exists()]
    src = m.get("from") or (json.loads((root / "looks" / (m["base"] if isinstance(m["base"], str) else m["base"][-1]) / "meta.json").read_text()).get("from") if m.get("base") else None) or {}
    sheet = Image.new("RGB", (800, 4500)) # ten 800x450 pictures under each other, in SCREENS order
    for i, (s, _, _) in enumerate(SCREENS):
        if s in shots: sheet.paste(Image.open(d / "shots" / f"{s}.jpg").convert("RGB").resize((800, 450), Image.LANCZOS), (0, i * 450))
    sheet.save(root / "thumbs" / f"{w}.jpg", quality=82, optimize=True)
    looks.append({"id": w, "name": m["name"], "idea": m["idea"], "feel": m.get("feel", ""), "round": m.get("round", 1), "was": m.get("was", ""), "said": m.get("said", ""), "screens": {s: ({"from": src[s]} if s in src else {}) for s in shots}})
(root / "designs.js").write_text("window.DESIGNS=" + json.dumps({"screens": [dict(id=a, name=b, job=c) for a, b, c in SCREENS], "worlds": looks}, ensure_ascii=False, indent=1).replace("<", "\\u003c") + ";\n")
print(sum(len(m["screens"]) for m in looks), "designs in", len(looks), "looks")
