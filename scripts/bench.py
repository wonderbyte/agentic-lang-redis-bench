#!/usr/bin/env python3
"""Benchmarks Redis-compatible servers with redis-benchmark, the same way for each.

For each round, servers run in a rotating order. Each server starts fresh, pinned to CPU 0;
redis-benchmark runs pinned to the other CPUs. Round 0 is a warm-up and is not reported.
For each test we keep throughput and latency from redis-benchmark's CSV, plus the server's CPU
time (from /proc) and resident memory. In --threads mode redis-benchmark measures elapsed time in
250 ms steps, so each test runs for about 10 seconds to keep that error near 2%; the wall-clock
rate seen from outside (`wall_rps`) is kept as a cross-check. Results go to a JSON file; summarize.py makes the tables.

Usage: bench.py OUT.json [--rounds N] [--quick]
"""
import argparse
import csv
import io
import json
import os
import subprocess
import sys
import time

BIN = os.environ.get("BENCH_BIN", "/home/claude/bin")
SERVERS = {
    "redis": ["redis-server", "--port", "{port}", "--save", "", "--appendonly", "no", "--daemonize", "no", "--protected-mode", "no"],
    "valkey": ["valkey-server", "--port", "{port}", "--save", "", "--appendonly", "no", "--daemonize", "no", "--protected-mode", "no"],
    "blood-kv": [f"{BIN}/blood-kv"],
    "rust-kv": [f"{BIN}/rust-kv"],
}
if os.path.exists(f"{BIN}/rattle-kv"):
    SERVERS["rattle-kv"] = [f"{BIN}/rattle-kv"]

TESTS = ["ping_mbulk", "set", "get", "incr", "lpush", "lpop", "lrange_100", "mset"]
SERVER_CPU = "0"
CLIENT_CPUS = "1-2"


def cpu_seconds(pid):
    with open(f"/proc/{pid}/stat") as f:
        parts = f.read().rsplit(")", 1)[1].split()
    ticks = os.sysconf("SC_CLK_TCK")
    return (int(parts[11]) + int(parts[12])) / ticks


def rss_kb(pid):
    with open(f"/proc/{pid}/status") as f:
        for line in f:
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    return 0


def wait_port(port, timeout=10):
    end = time.time() + timeout
    while time.time() < end:
        r = subprocess.run(["redis-cli", "-p", str(port), "PING"], capture_output=True, text=True)
        if r.stdout.strip() == "PONG":
            return True
        time.sleep(0.05)
    return False


def start(name, port):
    cmd = [a.replace("{port}", str(port)) for a in SERVERS[name]]
    env = dict(os.environ, PORT=str(port))
    p = subprocess.Popen(["taskset", "-c", SERVER_CPU] + cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not wait_port(port):
        p.kill()
        raise RuntimeError(f"{name} did not start")
    return p


def bench(port, test, n, pipeline, conns, threads, keyspace, size):
    cmd = ["taskset", "-c", CLIENT_CPUS, "redis-benchmark", "-p", str(port), "--csv", "-q",
           "-n", str(n), "-c", str(conns), "-P", str(pipeline), "-r", str(keyspace), "-d", str(size), "-t", test]
    if threads > 1:
        cmd += ["--threads", str(threads)]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    rows = list(csv.DictReader(io.StringIO(r.stdout)))
    # LRANGE first runs an LPUSH fill; keep the row for the test itself.
    rows = [x for x in rows if not x["test"].startswith("LPUSH (needed")]
    if not rows:
        raise RuntimeError(f"no output for {test}: {r.stderr[-300:]}")
    row = rows[-1]
    return {k: float(v) for k, v in row.items() if k != "test"}


def run(args):
    profiles = [
        # name, pipeline, requests, connections, client threads, value size
        ("p1", 1, 200_000 if args.quick else 2_000_000, 50, 2, 3),
        ("p16", 16, 500_000 if args.quick else 15_000_000, 50, 2, 3),
        ("p1_1k", 1, 200_000 if args.quick else 1_500_000, 50, 2, 1024),
    ]
    if getattr(args, "sweep", False):
        # Pipeline-depth sweep: GET and SET only, ~10 s per test.
        sizes = {1: 1_500_000, 2: 2_500_000, 4: 4_000_000, 8: 7_000_000, 16: 12_000_000}
        profiles = [(f"p{d}", d, (n // 10 if args.quick else n), 50, 2, 3) for d, n in sizes.items()]
    results = []
    names = list(SERVERS)
    port = 7000
    for rnd in range(args.rounds + 1):
        order = names[rnd % len(names):] + names[: rnd % len(names)]
        for name in order:
            port += 1
            p = start(name, port)
            pid = p.pid
            # taskset execs the server, so the pid is the server's.
            try:
                for prof, pipe, n, conns, threads, size in profiles:
                    tests = ["get", "set"] if getattr(args, "sweep", False) else (TESTS if size == 3 else ["set", "get"])
                    for t in tests:
                        # LRANGE_100 and MSET move ~10x more data per request; run fewer.
                        n_t = n // 4 if t in ("lrange_100", "mset") else n
                        if rnd == 0:
                            n_t //= 10  # the warm-up round is short
                        c0 = cpu_seconds(pid)
                        t0 = time.time()
                        row = bench(port, t, n_t, pipe, conns, threads, 100_000, size)
                        wall = time.time() - t0
                        cpu = cpu_seconds(pid) - c0
                        rec = dict(round=rnd, server=name, profile=prof, test=t, n=n_t, cpu_s=cpu, wall_s=wall, wall_rps=n_t / wall,
                                   cpu_us_per_req=cpu * 1e6 / n_t, rss_kb=rss_kb(pid), **row)
                        results.append(rec)
                        print(f"r{rnd} {name:9} {prof:6} {t:11} {row['rps']:>12.0f} rps  p99 {row['p99_latency_ms']:.3f} ms  cpu {rec['cpu_us_per_req']:.2f} us/req", flush=True)
            finally:
                p.terminate()
                p.wait(timeout=10)
        with open(args.out, "w") as f:
            json.dump(results, f, indent=1)
    return results


def memory(args):
    """Loads the same 1M keys of 100-byte values into each server and reads its RSS."""
    out = []
    port = 7600
    for name in SERVERS:
        port += 1
        p = start(name, port)
        base = rss_kb(p.pid)
        bench(port, "set", 3_000_000, 16, 50, 3, 1_000_000, 100)
        keys = subprocess.run(["redis-cli", "-p", str(port), "DBSIZE"], capture_output=True, text=True).stdout.strip()
        time.sleep(0.5)
        out.append(dict(server=name, keys=int(keys), rss_idle_kb=base, rss_loaded_kb=rss_kb(p.pid)))
        print(out[-1], flush=True)
        p.terminate()
        p.wait(timeout=10)
    return out


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--rounds", type=int, default=5)
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--memory-only", action="store_true")
    ap.add_argument("--sweep", action="store_true", help="pipeline-depth sweep 1/2/4/8/16, GET and SET")
    a = ap.parse_args()
    if a.memory_only:
        mem = memory(a)
        with open(a.out, "w") as f:
            json.dump(mem, f, indent=1)
        sys.exit(0)
    run(a)
