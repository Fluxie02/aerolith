#!/usr/bin/env python3
"""Write looks/<name>/index.html for every look (fonts come from meta.json)."""
import json, pathlib
root = pathlib.Path(__file__).resolve().parent.parent
for d in sorted((root / "looks").iterdir()):
    if not (d / "meta.json").exists(): continue
    m = json.loads((d / "meta.json").read_text())
    links = "".join(f'<link rel="stylesheet" href="../../fonts/{f}.css">' for f in ["inter", "jetbrains-mono", *m.get("fonts", [])])
    libs = "".join(f'<script src="../../lib/{l}.js"></script>' for l in m.get("libs", []))
    (d / "index.html").write_text(f'<!DOCTYPE html><html lang="en" data-look="{d.name}"><head><meta charset="utf-8"><title>AEROLITH, {m["name"]}</title>{links}<link rel="stylesheet" href="../../core.css"><link rel="stylesheet" href="look.css"></head><body><main id="stage"></main><script src="../../icons.js"></script>{libs}<script src="look.js"></script><script src="../../core.js"></script></body></html>\n')
