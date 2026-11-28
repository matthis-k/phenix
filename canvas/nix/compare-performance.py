"""Advisory comparisons of matching, versioned benchmark workload keys."""
import csv
import sys
from pathlib import Path

before, after, env_before, env_after, run = sys.argv[1:]
def metadata(path):
    data = {}
    for line in Path(path).read_text().splitlines():
        for key in ("schema", "arch", "cpu", "runner", "suite"):
            if line.startswith(key + "="):
                data[key] = line.split("=", 1)[1]
    return data

def load(path):
    with open(path, encoding="utf-8") as f:
        reader = csv.DictReader(f, delimiter="\t")
        fields = reader.fieldnames or []
        keys = [k for k in fields if k not in {"iterations", "p50_ms", "p95_ms", "max_ms"}]
        return {tuple(row[k] for k in keys): row for row in reader}

a, b = metadata(env_before), metadata(env_after)
print(f"\n### Comparison against CI run {run}")
if a != b or not all(a.get(k) for k in ("schema", "arch", "cpu")):
    print("Runner fingerprint or benchmark schema differs; timing deltas are informational only.")
else:
    print("Matching CPU model and benchmark schema. Shared-runner noise still applies.")
old, new = load(before), load(after)
matched = old.keys() & new.keys()
changes = []
for key in matched:
    p, q = float(old[key]["p95_ms"]), float(new[key]["p95_ms"])
    if p > 0:
        changes.append((q-p, (q/p-1)*100, key, p, q))
print(f"{len(matched)} matching workloads, {len(new.keys()-old.keys())} new, {len(old.keys()-new.keys())} removed.")
print("Largest absolute p95 changes (not a pass/fail gate).")
print("| Workload | Reference p95 ms | Current p95 ms | Delta |")
print("|---|---:|---:|---:|")
for _, pct, key, p, q in sorted(changes, key=lambda x: abs(x[0]), reverse=True)[:20]:
    label = " / ".join(key).replace("|","\\|")
    print(f"| {label} | {p:.4f} | {q:.4f} | {pct:+.1f}% |")
