#!/usr/bin/env python3
"""Turns bench.py's JSON into median tables (Markdown) and a compact JSON summary.

Round 0 is the warm-up and is dropped. For each server, profile and test it reports the median
throughput over the remaining rounds, the spread (min to max, as a share of the median), median
p50 and p99 latency, and median server CPU time per request.

Usage: summarize.py RUN.json [MEMORY.json] > results.md
"""
import json
import statistics
import sys
from collections import defaultdict

ORDER = ["redis", "valkey", "blood-kv", "rattle-kv", "rust-kv"]
PROFILES = {
    "p1": "One request at a time per connection (50 connections, 3-byte values)",
    "p16": "16 requests pipelined per connection (50 connections, 3-byte values)",
    "p1_1k": "One request at a time, 1 KB values",
}


def main():
    rows = json.load(open(sys.argv[1]))
    rows = [r for r in rows if r["round"] > 0]
    groups = defaultdict(list)
    for r in rows:
        groups[(r["profile"], r["test"], r["server"])].append(r)
    summary = []
    for (prof, test, server), rs in groups.items():
        rps = [r["rps"] for r in rs]
        med = statistics.median(rps)
        summary.append(dict(
            profile=prof, test=test, server=server, rounds=len(rs),
            rps=med, spread=(max(rps) - min(rps)) / med if med else 0,
            p50=statistics.median(r["p50_latency_ms"] for r in rs),
            p99=statistics.median(r["p99_latency_ms"] for r in rs),
            cpu_us=statistics.median(r["cpu_us_per_req"] for r in rs),
            rss_mb=statistics.median(r["rss_kb"] for r in rs) / 1024,
        ))
    servers = [s for s in ORDER if any(x["server"] == s for x in summary)]
    out = []
    for prof, title in PROFILES.items():
        tests = sorted({x["test"] for x in summary if x["profile"] == prof}, key=lambda t: [r["test"] for r in rows].index(t))
        if not tests:
            continue
        out.append(f"### {title}\n")
        out.append("Median requests per second (spread across rounds in brackets). Relative to Redis in the last columns.\n")
        out.append("| Test | " + " | ".join(servers) + " | " + " | ".join(f"{s} / redis" for s in servers if s != "redis") + " |")
        out.append("|" + "---|" * (1 + len(servers) + len(servers) - 1))
        for t in tests:
            cells, rel = [], []
            base = next((x["rps"] for x in summary if x["profile"] == prof and x["test"] == t and x["server"] == "redis"), None)
            for s in servers:
                x = next((x for x in summary if x["profile"] == prof and x["test"] == t and x["server"] == s), None)
                cells.append(f"{x['rps']:,.0f} ({x['spread']*100:.0f}%)" if x else "-")
                if s != "redis":
                    rel.append(f"{x['rps']/base:.2f}x" if x and base else "-")
            out.append(f"| {t} | " + " | ".join(cells) + " | " + " | ".join(rel) + " |")
        out.append("")
        out.append("p99 latency in ms, and server CPU time per request in microseconds:\n")
        out.append("| Test | " + " | ".join(f"{s} p99" for s in servers) + " | " + " | ".join(f"{s} CPU" for s in servers) + " |")
        out.append("|" + "---|" * (1 + 2 * len(servers)))
        for t in tests:
            p99s, cpus = [], []
            for s in servers:
                x = next((x for x in summary if x["profile"] == prof and x["test"] == t and x["server"] == s), None)
                p99s.append(f"{x['p99']:.3f}" if x else "-")
                cpus.append(f"{x['cpu_us']:.2f}" if x else "-")
            out.append(f"| {t} | " + " | ".join(p99s) + " | " + " | ".join(cpus) + " |")
        out.append("")
    if len(sys.argv) > 2:
        mem = json.load(open(sys.argv[2]))
        out.append("### Memory with 1,000,000 keys of 100-byte values\n")
        out.append("| Server | Keys | RSS idle (MB) | RSS loaded (MB) | Bytes per key |")
        out.append("|---|---|---|---|---|")
        for m in sorted(mem, key=lambda m: ORDER.index(m["server"])):
            per = (m["rss_loaded_kb"] - m["rss_idle_kb"]) * 1024 / max(m["keys"], 1)
            out.append(f"| {m['server']} | {m['keys']:,} | {m['rss_idle_kb']/1024:.1f} | {m['rss_loaded_kb']/1024:.1f} | {per:.0f} |")
        out.append("")
    print("\n".join(out))
    json.dump(summary, open(sys.argv[1].replace(".json", "-summary.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
