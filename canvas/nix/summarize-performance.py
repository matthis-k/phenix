"""Summarize release-mode plugin timing; preserve raw per-case rows."""
import csv, sys, statistics
from collections import defaultdict
with open(sys.argv[1], encoding="utf-8") as f:
    rows=list(csv.DictReader(f, delimiter="\t"))
by=defaultdict(list)
for r in rows:
    if r["stage"]=="workflow_total":
        by[r["tool"]].append(r)
print("### Plugin performance (release-mode CPU milliseconds)")
print("Median of case medians and slowest case p95; full per-stage TSV in artifact.")
print("| Tool | Cases | Median p50 | Worst p95 | Slowest method/device |")
print("|---|---:|---:|---:|---|")
for tool,cases in sorted(by.items()):
    worst=max(cases,key=lambda r:float(r["p95_ms"]))
    print(f"| {tool} | {len(cases)} | {statistics.median(float(r['p50_ms']) for r in cases):.3f} | {float(worst['p95_ms']):.3f} | {worst['method']}/{worst['device']} |")
print(f"\n{len(rows)} timing rows. Results are references, not hard time gates on shared runners.")
