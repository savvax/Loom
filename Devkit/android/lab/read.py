import json
import sys
from pathlib import Path

if len(sys.argv) == 1:
    raise SystemExit("usage: python3 -B read.py result.json [other.json ...]")

failed = False
print("scene   Hz    shown miss   first   main p50/p90/p99     layout record prepare submit swift GPU     layouts records uploads(B) draws passes allocs placements points")
for path in sys.argv[1:]:
    doc = json.loads(Path(path).read_text())
    if doc.get("done") is not True:
        raise SystemExit(f"{path} incomplete")
    print(path, doc["variant"])
    for name, runs in doc["scenes"].items():
        if len(runs) != 3:
            raise SystemExit(f"{name} expected three repeats")
        for run in runs:
            ms, counts = run["ms"], run["counts"]

            def fmt(n):
                return f"{n:6.2f}" if n is not None else "     -"

            def duration(key, percentile="p50"):
                return fmt((ms[key] or {}).get(percentile))

            print(f"{name:6} {run['refresh_hz']:5.1f} {run['presented']:5} {run['missed']:4}",
                  fmt(run["first_frame_ms"]), *(duration("main", p) for p in ["p50", "p90", "p99"]),
                  *(duration(k) for k in ["layout", "record", "prepare", "submit", "swift", "gpu"]),
                  *(counts[k] for k in ["layouts", "records", "uploads_bytes", "draws", "passes", "allocations"]),
                  counts.get("placements", "-"), round(run["scroll_points"]), run["error"] or "")
            failed |= bool(run["error"])

if failed:
    raise SystemExit("A scene failed. Exclude it from timing comparisons.")
