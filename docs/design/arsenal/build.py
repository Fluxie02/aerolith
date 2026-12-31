#!/usr/bin/env python3
"""Merge raw/*.json into arsenal.json and ARSENAL.md, re-checking entries.

Checks: npm package exists (and its licence), GitHub repository exists (through
repository search), and otherwise that the URL answers. Results are cached in checks.json.
"""
import concurrent.futures as cf, json, pathlib, subprocess, time, urllib.parse
here = pathlib.Path(__file__).parent
cache_f = here / "checks.json"
cache = json.loads(cache_f.read_text()) if cache_f.exists() else {}
TITLES = {"qml-components": "QML and Qt Quick", "shells-and-rices": "Desktop shells and experiments", "web-components": "Web components",
  "motion": "Motion", "shaders-generative": "Shaders and generative art", "typefaces": "Typefaces", "icons-illustration": "Icons and illustration",
  "colour-tokens": "Colour and tokens", "dataviz-instruments": "Data and instruments", "patterns-textures": "Patterns and textures",
  "precedents": "Interfaces outside the desktop", "delight-sound-copy": "Delight, sound and copy"}

def sh(*a):
    return subprocess.run(a, capture_output=True, text=True, timeout=60).stdout

rows, seen = [], {}
for f in sorted((here / "raw").glob("*.json"), key=lambda p: list(TITLES).index(p.stem)):
    for e in json.loads(f.read_text()):
        key = (e.get("github") or e.get("npm") or e["url"]).lower().rstrip("/")
        if key in seen:
            seen[key].setdefault("also", []).append(TITLES[f.stem]); continue
        e["category"] = f.stem; seen[key] = e; rows.append(e)

def npm(p):
    out = sh("curl", "-s", "-m", "15", "https://registry.npmjs.org/" + p.replace("/", "%2F") + "/latest")
    try: d = json.loads(out)
    except ValueError: return None
    return {"ok": "version" in d, "license": d.get("license") if isinstance(d.get("license"), str) else None}

def url(u):
    code = sh("curl", "-sL", "-o", "/dev/null", "-m", "15", "-A", "Mozilla/5.0", "-w", "%{http_code}", u)
    return {"code": code}

todo_n = sorted({e["npm"] for e in rows if e.get("npm")} - {k[4:] for k in cache if k.startswith("npm:")})
todo_u = sorted({e["url"] for e in rows if "github.com" not in e["url"]} - {k[4:] for k in cache if k.startswith("url:")})
with cf.ThreadPoolExecutor(16) as ex:
    for p, r in zip(todo_n, ex.map(npm, todo_n)):
        if r: cache["npm:" + p] = r
    for u, r in zip(todo_u, ex.map(url, todo_u)): cache["url:" + u] = r
repos = sorted({e["github"].lower() for e in rows if e.get("github")} - {k[3:] for k in cache if k.startswith("gh:")})
for i in range(0, len(repos), 12):
    part = repos[i:i + 12]
    r = subprocess.run(["gh", "api", "-X", "GET", "search/repositories", "-f", "q=" + " ".join("repo:" + p for p in part) + " fork:true", "-f", "per_page=50"], capture_output=True, text=True)
    if r.returncode:
        print("gh search:", r.stderr.strip()[:160]); break
    got = {x["full_name"].lower(): x for x in json.loads(r.stdout)["items"]}
    for p in part:
        x = got.get(p); cache["gh:" + p] = {"ok": bool(x), "license": ((x or {}).get("license") or {}).get("spdx_id"), "stars": (x or {}).get("stargazers_count"), "pushed": ((x or {}).get("pushed_at") or "")[:10], "archived": (x or {}).get("archived")}
    time.sleep(2.2)
cache_f.write_text(json.dumps(cache, indent=0, sort_keys=True) + "\n")

for e in rows:
    n, g, u = cache.get("npm:" + str(e.get("npm"))), cache.get("gh:" + str(e.get("github")).lower()), cache.get("url:" + e["url"])
    good = bool((n and n["ok"]) or (g and g["ok"]) or (u and u["code"].startswith("2")))
    bad = [w for w, c in (("npm package not found", n and not n["ok"]), ("repository not found or renamed", g and not g["ok"]), ("link broken", u and u["code"] in ("404", "410", "000"))) if c]
    e["verified"], e["problems"] = good, bad
    lic = (g or {}).get("license")
    e["license_seen"] = (lic if lic and lic != "NOASSERTION" else None) or (n or {}).get("license")
    if g and g["ok"]: e["stars"], e["pushed"], e["archived"] = g["stars"], g["pushed"], g["archived"]
(here / "arsenal.json").write_text("[\n" + ",\n".join(json.dumps(e, ensure_ascii=False) for e in rows) + "\n]\n")

esc = lambda s: str(s).replace("|", "/").replace("\n", " ")
ok = sum(e["verified"] for e in rows)
FIT = {"qml-native": "drops into QML", "portable": "ports to QML", "mockup": "mockups only", "reference": "learn from, do not copy"}
md = [f"# The arsenal: {len(rows)} design libraries and references\n",
  f"Collected by twelve scouts, then re-checked by `build.py`: {ok} answered at npm, GitHub or their own site; the rest are marked **?**.",
  "Licences marked * come from the scout and were not seen by the checker. Check a licence again before shipping anything.\n",
  "**Life** is how much an entry could add to the shell, 1 to 5. **Fit**: " + "; ".join(f"`{k}` {v}" for k, v in FIT.items()) + ".\n",
  "## Start here\n", "Verified, drops into or ports to QML, life 5:\n"]
for e in rows:
    if e["verified"] and e["life"] == 5 and e["fit"] in ("qml-native", "portable") and not e["problems"]: md.append(f"- [{esc(e['name'])}]({e['url']}): {esc(e['use'])}")
for k, t in TITLES.items():
    part = sorted((e for e in rows if e["category"] == k), key=lambda e: (-e["life"], e["name"].lower()))
    if not part: continue
    md += [f"\n## {t} ({len(part)})\n", "| Name | What | Use in AEROLITH | Fit | Licence | Life |", "|---|---|---|---|---|---|"]
    for e in part:
        lic = e["license_seen"] or (esc(e["license"]) + "*")
        md.append(f"| {'' if e['verified'] else '**?** '}[{esc(e['name'])}]({e['url']}){' (archived)' if e.get('archived') else ''} | {esc(e['what'])} | {esc(e['use'])} | {e['fit']} | {lic} | {e['life']} |")
(here / "ARSENAL.md").write_text("\n".join(md) + "\n")
print(len(rows), "entries,", ok, "verified")
for e in rows:
    if e["problems"] or not e["verified"]: print("-", e["category"], e["name"], e["url"], e.get("npm"), e["problems"], (cache.get("url:" + e["url"]) or {}).get("code"))
