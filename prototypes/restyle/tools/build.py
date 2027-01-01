#!/usr/bin/env python3
"""Write looks/<name>/index.html for every look (fonts come from meta.json)."""
import json, pathlib
root = pathlib.Path(__file__).resolve().parent.parent
for d in sorted((root / "looks").iterdir()):
    if not (d / "meta.json").exists(): continue
    m = json.loads((d / "meta.json").read_text())
    links = "".join(f'<link rel="stylesheet" href="../../fonts/{f}.css">' for f in ["inter", "jetbrains-mono", *m.get("fonts", [])])
    libs = "".join(f'<script src="../../lib/{l}.js"></script>' for l in m.get("libs", []))
    bases = [m["base"]] if isinstance(m.get("base"), str) else m.get("base", [])   # a variant loads its base looks first and only adds to them
    dirs = [(f"../{b}/", d.parent / b) for b in bases] + [("", d)]
    sheets = "".join(f'<link rel="stylesheet" href="{u}look.css">' for u, p in dirs if (p / "look.css").exists())
    scripts = "".join(f'<script src="{u}look.js"></script>' for u, p in dirs if (p / "look.js").exists())
    (d / "index.html").write_text(f'<!DOCTYPE html><html lang="en" data-look="{d.name}"><head><meta charset="utf-8"><title>AEROLITH, {m["name"]}</title>{links}<link rel="stylesheet" href="../../core.css">{sheets}</head><body><main id="stage"></main><script src="../../icons.js"></script>{libs}{scripts}<script src="../../core.js"></script></body></html>\n')
