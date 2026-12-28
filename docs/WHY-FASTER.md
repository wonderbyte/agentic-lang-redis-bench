# Why Blood and Rattle came out faster than Redis

Short answer: mostly because my servers do less than Redis, and partly because of what the
languages give you for free. Be careful which part you credit.

## Part 1: doing less than Redis (the biggest factor)

The clearest evidence is rust-kv. It is ordinary Rust on `mio`, and it also beat Redis pipelined
(1.27× on GET, 2.04× on LRANGE of 100). So most of the lead is not special to Blood or Rattle.

What Redis does that these servers don't:

- An ACL check, a command table lookup, stats and slow-log timing on every command.
- Watch-list checks, dirty counters and other bookkeeping for every key it writes. This is the
  likely reason MSET of 10 keys was up to 2.4× faster in the small servers.
- Compact encodings: small lists are packed as listpacks, so LRANGE has to unpack each item. The
  small servers keep plain byte arrays and copy them straight into the reply. This is the likely
  reason for the 2× LRANGE results, and it is also why Redis uses about 25% less memory per key.

Those are real features. A server with all of them would give up some of this lead.

## Part 2: what the languages do

All three servers are compiled ahead of time to native code, with no garbage collector and no
reference counting on ordinary values. A value has one owner, and functions borrow it instead of
copying it. That is the same deal Rust gives you, and it is what lets a reply be written straight
from the map without a copy or a refcount bump.

### Blood

- **Zero-RC ownership.** Ownership is checked at compile time, with no garbage collector and no
  hidden reference counts. Only types made for sharing (`Shared`, `Channel`, `Sink`) count
  references.
- **Small strings stay inline.** A `str` is 24 bytes and stores up to 23 bytes without touching
  the heap. The benchmark's keys are 16 bytes (`key:000000012345`), so they never allocate.
- **Its own small-block allocator.** Each thread keeps free lists for blocks up to 4 KiB and
  16 KiB slabs for 32- and 64-byte blocks, so freeing and reusing small buffers is cheap.
- **LLVM backend.** Blood compiles through LLVM and targets AVX2 by default on x86-64.
  `requires` and `ensures` contracts also feed its bounds prover, so the optimizer can drop
  checks it can prove are not needed.
- **Effects in the signature.** Socket code says `needs { std.sys.Poll, std.sys.Net }` and the
  command code needs nothing. That doesn't make it faster, but it is why the command code could be
  tested with no network.
- **The catch:** `std.Map` hashes with no random seed. That is part of why it is fast, but anyone
  who picks the keys can make them collide. Blood's docs say to use `std.SecureMap` for keys from
  outside. blood-kv doesn't yet.

### Rattle

- **Its own compiler backend, not LLVM.** Rattle lowers code to MIR and then to x86-64 with its
  own generators. The O3 preset (used here) optimizes in rounds and specializes generic code, as
  Rust does.
- **A small static binary.** rattle-kv is a 219 KB static executable with Rattle's own runtime.
  It idled at 0.3 MB of memory, against 2.2 MB for blood-kv and 12.5 MB for Redis.
- **Raw system calls.** rattle-kv calls epoll directly from `std::os::linux`, with no event
  library in between. Part of its lead over rust-kv, which runs the same protocol code, is this
  loop and not the compiler. The test can't separate the two.
- **What proofs would add (not measured).** This build used the Rust dialect with `--unproved`,
  so bounds and overflow checks still run, as in Rust. In native Rattle each `a[i]` or `a + b`
  becomes a proof obligation instead of a run-time check, so a proved build could drop those
  checks. I haven't built or measured one.
- **The compiler is unofficial.** It is a community prebuilt of commit 3237c14 (SHA-256
  `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`), because building the
  official one needs 32 GB of memory and four to six hours on 12 cores.

## Where the languages didn't help

One request at a time, Redis and Valkey held their ground. Valkey was fastest at 157k GETs a
second, rattle-kv tied Redis, and blood-kv was 0.91× Redis. When system calls dominate, the
language barely matters.

## Sources

- Blood: `docs/blood-defaults.md` and `skills/blood/references/language.md` in
  https://github.com/anomalyco/blood (v0.0.25)
- Rattle: `rattle/README.md`, `rattle/docs/GUIDE.md` and `rattle/compiler/backend/README.md` in
  https://github.com/anthropics/rattle (commit 3237c1496)
- Redis 7.0.15 and Valkey 7.2.14 report `malloc=jemalloc-5.3.0`
