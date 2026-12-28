# How the servers are built

All four servers in the test (Redis, blood-kv, rattle-kv, rust-kv) use the same design: one
thread, non-blocking sockets, one epoll queue, a buffer in and a buffer out per client, and one
hash map for every key. Each request goes through four steps.

| Step | What happens | System call |
|---|---|---|
| 1. Wait | One epoll call reports every socket that is ready | `epoll_wait` |
| 2. Read and parse | Bytes are read into the client's inbox and whole RESP commands are split out | `read` |
| 3. Run | Each command reads or writes the hash map | none |
| 4. Reply | Replies are added to the client's outbox, which is flushed in one write | `write` |

## Why sending 16 commands at a time changes the result

When a client sends one command and waits, every command pays for three system calls. Redis spent
6.9 µs of its own CPU time per GET that way, and most of that is the system calls, which cost
about the same whatever language made them. So one at a time, every server lands within about 20%
of Redis.

When a client sends 16 commands per trip, those three calls are shared 16 ways. Redis then spent
1.3 µs per GET, and the work done per command decides the order: rattle-kv needed 0.88 µs,
rust-kv 1.05 µs and blood-kv 1.16 µs.

This is read from the server's CPU time (from `/proc`), not from a profiler.

## What differs at each step

| Step | Redis 7.0 | blood-kv | rattle-kv | rust-kv |
|---|---|---|---|---|
| Wait | Its own `ae` loop on epoll, level-triggered | `std.sys.Poll` on epoll, level-triggered | Raw epoll syscalls from `std::os::linux`, level-triggered | `mio`, edge-triggered, so each wake-up reads until `EAGAIN`: one extra `read` per request |
| Read and parse | Full RESP parser, then a command table lookup, an ACL check and stats on every command | A small RESP2 parser that borrows slices of the inbox, then a `match` on the name | Same code as rust-kv | A small RESP2 parser; the command name is upper-cased on the stack |
| Run | A dict with seeded SipHash that rehashes in small steps; small lists packed as listpacks | `std.Map` with no hash seed; keys up to 23 bytes stored inline; the key is copied on each lookup | `HashMap` with seeded SipHash; lists as `VecDeque` | Same as rattle-kv |
| Reply | A reply buffer plus a list of overflow blocks | One growing outbox per client; values are written straight from the map without a copy | One outbox per client, flushed with a raw `write` | One outbox per client, through `mio` |
| Memory | jemalloc 5.3, compact encodings for small values | Blood's runtime: per-thread free lists and 16 KiB slabs | Rattle's own library allocator | glibc malloc |

## Known costs in my code

- **blood-kv copies the key on every lookup** (`key_of`), and removes and re-inserts each
  connection in the connections map on every event. These are the likely reason it needs about
  0.7 µs more CPU per GET than rattle-kv one at a time. Both are fixable.
- **rust-kv pays for `mio`'s edge-triggered mode.** The extra `read` that returns `EAGAIN` is the
  likely reason it trails rattle-kv, which runs the same protocol code, at 8.3 µs against 6.9 µs
  of CPU per GET one at a time.
