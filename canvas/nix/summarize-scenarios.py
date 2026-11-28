"""Summarize the resolved plugin matrix; missing fixtures are advisory."""
import csv, sys
from collections import defaultdict, Counter
rows=list(csv.DictReader(open(sys.argv[1],encoding="utf-8"),delimiter="\t"))
totals=Counter(r["status"] for r in rows)
print("### Plugin input × construction/gesture scenario coverage")
print(f'{totals["pass"]} passed · {totals["missing"]} missing (advisory) · {totals["fail"]} failed')
if totals["missing"]:
    print(f'::warning::{totals["missing"]} plugin scenario cells missing; see plugin-scenario-matrix artifact', file=sys.stderr)
tools=defaultdict(list)
for row in rows: tools[row["tool"]].append(row)
for tool,cells in tools.items():
    devices=sorted({c["device"] for c in cells})
    methods=sorted({c["method"] for c in cells})
    by={(c["method"],c["device"]):c["status"] for c in cells}
    print(f"\n<details><summary>{tool} — {sum(c['status']=='pass' for c in cells)}/{len(cells)} covered</summary>\n")
    print("| Method / gesture | "+" | ".join(devices)+" |")
    print("|---|"+"---|"*len(devices))
    icons={"pass":"✅","missing":"⚠ missing","fail":"❌"}
    for m in methods:
        print("| "+m.replace("|","\\|")+" | "+" | ".join(icons.get(by.get((m,d)),"—") for d in devices)+" |")
    print("\n</details>")
