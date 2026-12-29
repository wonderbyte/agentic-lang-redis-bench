# agentic-lang-redis-bench: Redis-compatible servers in Blood and Rattle, measured against Redis

A build-in-public experiment. I wrote the same small Redis-style key-value server in
[Blood](https://github.com/anomalyco/blood) (Anomaly's new systems language, pre-alpha) and in
Rust, then compiled the Rust with [Rattle](https://github.com/anthropics/rattle) (Anthropic's
verified Rust dialect, research preview). All three ran against real Redis 7.0 and Valkey 7.2
under `redis-benchmark` on one machine.

None of these servers is meant for production. They exist to see how two brand-new languages do
on a throughput-heavy job.

## Results at a glance

GET requests per second, median of 4 rounds. Gaps under about 20% are noise on this machine.
rattle-kv was built with an unofficial Rattle compiler and no proofs; see [Caveats](#caveats).

| Server | 16 commands per trip | One command at a time | Memory per key |
|---|---|---|---|
| **rattle-kv** (Rattle) | **1.12M** (1.51× Redis) | 144k (1.01×) | 276 B |
| rust-kv (Rust, mio) | 945k (1.27×) | 118k (0.82×) | 288 B |
| **blood-kv** (Blood) | **857k** (1.15×) | 130k (0.91×) | 277 B |
| Valkey 7.2 | 791k (1.06×) | 157k (1.10×) | 209 B |
| Redis 7.0 | 745k | 143k | 209 B |

- **Pipelined, the new languages lead.** Rattle was 1.51× Redis on GET and 1.57× on SET.
- **One at a time, it's a tie.** System calls dominate, so the language barely matters.
- **Big replies and many keys:** LRANGE of 100 items was 1.8× to 2× Redis in all three small
  servers, and MSET of 10 keys was up to 2.36× (Rattle).
- **Redis packs memory tighter:** about 209 bytes per key against 276 to 288.

**Why?** Mostly because these servers do less than Redis: plain Rust also beat it by 1.27× in this run,
though not in a later run on another host (see [`docs/PIPELINE-SWEEP.md`](docs/PIPELINE-SWEEP.md)).
The languages add the rest: no garbage collector or reference counts, Blood's inline small
strings and per-thread allocator, and Rattle's own x86-64 backend with raw epoll calls. See
[`docs/WHY-FASTER.md`](docs/WHY-FASTER.md).

## What's here

| Folder | What it is |
|---|---|
| `blood-kv/` | The Blood server (`main.blood`, about 1,160 lines including 7 tests). Blood 0.0.25. |
| `rattle-kv/` | The same server in Rattle's Rust dialect: rust-kv's protocol and store code, with an epoll loop on `std::os::linux`. |
| `rust-kv/` | The same server in Rust (about 700 lines), using `mio`. The control. |
| `scripts/build-rattle.sh` | Builds rattle-kv with a Rattle compiler and no Bazel. |
| `scripts/conformance.sh` | Sends 60 commands to a server and to real Redis and compares every reply. |
| `scripts/bench.py` | The benchmark harness. |
| `scripts/summarize.py` | Turns raw results into median tables. |
| `results/` | Raw JSON from each run and the summary tables. |
| `docs/` | Results, architecture and why the new languages ran faster. |
| `scripts/make_page.py`, `scripts/page_template.html` | Builds the HTML report from the results. |

## Read more

- [`docs/RESULTS.md`](docs/RESULTS.md): the scorecard, CPU time per request and the caveats.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): the four steps every server runs, why
  pipelining changes the winner, and what differs inside each server.
- [`docs/PIPELINE-SWEEP.md`](docs/PIPELINE-SWEEP.md): GET and SET at 1, 2, 4, 8 and 16 commands
  per trip, to see where the gap starts.
- [`docs/WHY-FASTER.md`](docs/WHY-FASTER.md): how much of the lead is the servers doing less than
  Redis, and what Blood and Rattle themselves contribute.

## The servers

All three servers copy Redis's own design: one thread, non-blocking sockets, one epoll queue, a
buffer in and a buffer out per client, and one hash map for all keys. That keeps the comparison
about the language and its standard library, not about the architecture.

- **Protocol:** RESP2 arrays and inline commands, pipelining, keep-alive.
- **Commands:** PING ECHO GET SET (EX PX NX XX) DEL EXISTS INCR DECR INCRBY DECRBY APPEND STRLEN
  MSET MGET EXPIRE PEXPIRE TTL PTTL PERSIST LPUSH RPUSH LPOP RPOP LLEN LRANGE DBSIZE FLUSHALL
  FLUSHDB SELECT, plus the CONFIG, COMMAND, CLIENT and INFO replies that `redis-benchmark` and
  `redis-cli` ask for.
- **Limits:** 64 MB of unparsed input and 256 MB of unsent replies per client, 512 MB per value,
  1M arguments per command. A client over a limit is disconnected.
- **Not there:** persistence, auth, RESP3, hashes, sets, sorted sets, active expiry (keys expire
  when they are next touched), and binary-safe keys in the Blood version (keys must be UTF-8;
  values are binary-safe).

The Blood event loop is adapted from Blood's own example,
`skills/blood/examples/kqueue_server.blood`. The protocol parser, store and commands are new.

## Correctness

`scripts/conformance.sh` runs 60 commands, including error cases, against each server and real
Redis 7.0.15, plus checks for expiry, inline pipelined commands and a 1 MB value. All three servers
match Redis on all of them (error wording aside). `blood test` runs 7 unit tests for the parser
and commands.

## How to run it

```sh
git clone https://github.com/wonderbyte/agentic-lang-redis-bench && cd agentic-lang-redis-bench
# Blood 0.0.25: https://github.com/anomalyco/blood/releases
cd blood-kv && blood test && blood build -o ../bin/blood-kv
cd ../rust-kv && cargo build --release && cp target/release/rust-kv ../bin/
# Rattle: put a compiler at <rattle checkout>/rattle/build/rattle, then
scripts/build-rattle.sh /path/to/anthropics-rattle $PWD/bin/rattle-kv -O3
PORT=6390 ../bin/blood-kv &
redis-cli -p 6390 set hello world
scripts/conformance.sh 6390          # needs a real Redis on 6379
BENCH_BIN=$PWD/bin python3 scripts/bench.py results/run.json --rounds 5
python3 scripts/summarize.py results/run.json results/memory.json
```

## Benchmark method

- One machine: 4 vCPU Intel Xeon at 2.3 GHz, 16 GB, Ubuntu 24.04, Linux 6.18, a cloud VM.
- Server pinned to CPU 0; `redis-benchmark` pinned to CPUs 1-2 with 2 threads.
- Each round starts every server fresh, in a rotating order. Round 0 is a warm-up and is
  dropped. Four measured rounds; tables show the median and the spread.
- Three load shapes: one request at a time on 50 connections (latency-bound), 16 requests
  pipelined per connection (throughput-bound), and 1 KB values. 100,000 random keys.
- Server CPU time comes from `/proc`, so "CPU per request" counts only the server's own work.
- Memory: 1,000,000 keys with 100-byte values loaded into each server, then RSS read.

### Caveats

- Everything runs over loopback on one machine, so the network is free and client and server
  share caches. Real deployments look different.
- `redis-benchmark` is one tool with one traffic shape. `memtier_benchmark` wasn't available.
- These servers do far less than Redis: no persistence, no replication, no active expiry, no
  eviction, fewer types. Redis pays for features they don't have.
- Redis and Valkey here are Ubuntu's packages (7.0.15 and 7.2.14, jemalloc), not tuned builds.
- **Blood's `Map` is unseeded.** Blood's own docs say `std.Map` isn't safe against hash-flooding
  for keys an attacker picks and point to `std.SecureMap`. blood-kv uses `Map`, so it isn't safe
  on untrusted input. Redis, rust-kv and rattle-kv use seeded SipHash.
- **Blood already ships a Redis package.** `pkg/redis` in the Blood repo is a RESP2/RESP3 codec and
  client. blood-kv doesn't use it; its parser is written from scratch.
- **Rattle's compiler is an unofficial prebuilt.** Anthropic ships source only, and the bootstrap
  needs about 4 to 6 hours on 12 cores and 32 GB. The binary used here comes from
  `irhamuba/rattle-prebuilt` (release `v0.0.0-3237c1496`), SHA-256
  `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`. The compiler in
  `blackomw/rattle-prebuilt`'s kit has the same hash. Rattle's bootstrap is meant to be
  reproducible, but this hash was not checked against a build from source.
- **rattle-kv is built with `--unproved -O3`,** so no theorem covers it. This measures Rattle's
  optimizing backend, not its proofs.

## Results

`results/results.md` has every table, from `results/run3.json` (all five servers, four rounds).
The scorecard and CPU time per request are in [`docs/RESULTS.md`](docs/RESULTS.md).
One request at a time, Valkey was fastest and Rattle tied Redis. Rounds varied by up to 40% on this shared VM, so treat
gaps under about 20% as ties. `run1.json` and `run2.json` are earlier runs without Rattle.

## License

MIT, see [`LICENSE`](LICENSE). The event loop in `blood-kv/main.blood` is adapted from
`skills/blood/examples/kqueue_server.blood` in [anomalyco/blood](https://github.com/anomalyco/blood),
which is MIT licensed, Copyright (c) 2026 Anomaly. Rattle's sources are Apache 2.0 and Blood's are MIT.
