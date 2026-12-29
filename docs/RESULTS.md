# Results

Run 3, 28 December 2026. Medians of 4 rounds after a warm-up, on one cloud VM with 4 vCPUs
(Xeon, 2.3 GHz), Ubuntu 24.04, all over loopback. The server is pinned to CPU 0 and
`redis-benchmark --threads 2` to CPUs 1 and 2, with 50 connections and 100,000 random keys.
Rounds varied by up to 40% on this shared machine, so treat a gap under 20% as a tie.

Raw data: `results/run3.json`. Full tables: `results/results.md`.

## Scorecard against Redis

Ahead or behind means more than 20% from Redis. Anything closer is even.

| What | Redis 7.0 | blood-kv | rattle-kv | rust-kv |
|---|---|---|---|---|
| Pipelined GET (16 per trip) | 745k/s | 857k/s, even (1.15×) | 1.12M/s, ahead (1.51×) | 945k/s, ahead (1.27×) |
| One GET at a time | 143k/s | 130k/s, even (0.91×) | 144k/s, even (1.01×) | 118k/s, even (0.82×) |
| LRANGE of 100, pipelined | 182k/s | 357k/s, ahead (1.97×) | 329k/s, ahead (1.81×) | 370k/s, ahead (2.04×) |
| MSET of 10 keys, pipelined | 134k/s | 275k/s, ahead (2.06×) | 316k/s, ahead (2.36×) | 170k/s, ahead (1.27×) |
| p99 latency, pipelined GET | 1.54 ms | 1.79 ms, even | 1.23 ms, even | 1.14 ms, ahead |
| Memory per key (100 B values) | 209 B | 277 B, behind (+33%) | 276 B, behind (+32%) | 288 B, behind (+38%) |
| Idle memory | 12.5 MB | 2.2 MB | 0.3 MB | 2.3 MB |
| Safe with keys from strangers | Yes | No (`std.Map` has no seed) | Yes | Yes |
| Features | Full | About 30 commands, in memory only | Same | Same |

Valkey 7.2.14 was within a few percent of Redis everywhere except one GET at a time, where it was
the fastest server at 157k/s.

## Server CPU time per request (µs)

| Test | Redis | Valkey | blood-kv | rattle-kv | rust-kv |
|---|---|---|---|---|---|
| GET, one at a time | 6.86 | 6.27 | 7.56 | 6.86 | 8.31 |
| GET, 16 per trip | 1.33 | 1.26 | 1.16 | 0.88 | 1.05 |
| LRANGE 100, 16 per trip | 6.19 | 5.55 | 2.59 | 2.32 | 2.58 |
| MSET 10, 16 per trip | 7.43 | 6.56 | 3.60 | 3.16 | 5.88 |

## Pipeline-depth sweep

A later run at 1, 2, 4, 8 and 16 commands per trip, on a different host, is in
[`PIPELINE-SWEEP.md`](PIPELINE-SWEEP.md). There Rattle tied Redis up to 8 commands per trip and led only
at 16, and plain Rust no longer beat Redis.

## Caveats

- These are toy servers: about 30 commands, no persistence or replication.
- rattle-kv was built with an unofficial compiler, in the Rust dialect, without proofs.
- One shared VM, loopback only, one benchmark tool. A real network adds latency that hides most of
  these gaps.
- The explanations in `WHY-FASTER.md` and `ARCHITECTURE.md` come from CPU time and reading the
  code, not from a profiler.
