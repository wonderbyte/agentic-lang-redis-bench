# Pipeline-depth sweep

Run 4, 29 December 2026, after a reader asked where the gap starts: GET and SET at 1, 2, 4, 8 and 16
commands per trip, on all five servers. Medians of 4 rounds after a warm-up, 50 connections,
100,000 random keys, ~10 s per test. Raw data: `results/sweep.json`. Run with
`python3 scripts/bench.py results/sweep.json --rounds 4 --sweep`.

**Different machine.** This run landed on a different cloud host (Intel Xeon at 2.1 GHz, kernel
6.18.44) from run 3 (2.3 GHz). Redis was much faster here: 1.0M pipelined GETs a second against
745k in run 3, while the small servers gained less. So compare servers within this table, not
with run 3.

## GET, requests per second (ratio to Redis)

| Commands per trip | Redis | Valkey | blood-kv | rattle-kv | rust-kv |
|---|---|---|---|---|---|
| 1 | 179k | 185k (1.03×) | 172k (0.96×) | 171k (0.95×) | 187k (1.04×) |
| 2 | 286k | 278k (0.97×) | 235k (0.82×) | 253k (0.89×) | 217k (0.76×) |
| 4 | 464k | 445k (0.96×) | 428k (0.92×) | 478k (1.03×) | 372k (0.80×) |
| 8 | 748k | 686k (0.92×) | 718k (0.96×) | 757k (1.01×) | 611k (0.82×) |
| 16 | 1.00M | 992k (0.99×) | 1.12M (1.12×) | 1.34M (1.34×) | 906k (0.91×) |

## SET, requests per second (ratio to Redis)

| Commands per trip | Redis | Valkey | blood-kv | rattle-kv | rust-kv |
|---|---|---|---|---|---|
| 1 | 154k | 158k (1.03×) | 140k (0.91×) | 152k (0.99×) | 120k (0.78×) |
| 2 | 267k | 263k (0.99×) | 238k (0.89×) | 260k (0.97×) | 222k (0.83×) |
| 4 | 433k | 421k (0.97×) | 416k (0.96×) | 439k (1.01×) | 356k (0.82×) |
| 8 | 674k | 645k (0.96×) | 739k (1.10×) | 812k (1.20×) | 609k (0.90×) |
| 16 | 931k | 914k (0.98×) | 1.06M (1.13×) | 1.30M (1.39×) | 979k (1.05×) |

## What it shows

- **The crossover is later than a two-point model predicts.** From run 3's CPU numbers alone,
  Rattle's lead should clear the 20% noise line at about 4.6 commands per trip. Measured, Rattle
  tied Redis at 4 and 8 on GET and only pulled ahead at 16 (1.34×). On SET it reached 1.20× at 8.
- **Blood stays within noise of Redis** at every depth here, reaching 1.12× to 1.13× at 16.
- **rust-kv did worse on this host** than in run 3: 0.91× Redis on pipelined GET, against 1.27×
  before. So run 3's "plain Rust beat Redis by 1.27×" did not hold on this machine. rust-kv still
  trails rattle-kv at every depth, which fits the extra `read` per wake-up in mio's edge-triggered
  mode, but that cause is inferred, not profiled.
- **Below about 8 commands per trip, pick the server for its features.** Every server is within
  about 20% of Redis there, and Redis does far more.

Rounds varied by up to 49% (GET, one at a time) and 15% to 27% elsewhere, so treat gaps under 20% as
ties.
