### One request at a time per connection (50 connections, 3-byte values)

Median requests per second (spread across rounds in brackets). Relative to Redis in the last columns.

| Test | redis | valkey | blood-kv | rust-kv | valkey / redis | blood-kv / redis | rust-kv / redis |
|---|---|---|---|---|---|---|---|
| ping_mbulk | 239,904 (0%) | 239,904 (0%) | 299,850 (11%) | 266,548 (10%) | 1.00x | 1.25x | 1.11x |
| set | 199,933 (9%) | 199,933 (0%) | 160,000 (7%) | 149,963 (6%) | 1.00x | 0.80x | 0.75x |
| get | 218,103 (0%) | 218,103 (0%) | 159,915 (6%) | 159,957 (6%) | 1.00x | 0.73x | 0.73x |
| incr | 218,103 (8%) | 218,103 (8%) | 149,963 (7%) | 149,963 (11%) | 1.00x | 0.69x | 0.69x |
| lpush | 240,000 (0%) | 239,904 (3%) | 200,000 (9%) | 171,380 (14%) | 1.00x | 0.83x | 0.71x |
| lpop | 239,904 (9%) | 239,904 (9%) | 200,000 (23%) | 184,559 (22%) | 1.00x | 0.83x | 0.77x |
| lrange_100 | 119,904 (0%) | 119,904 (0%) | 200,000 (14%) | 200,000 (0%) | 1.00x | 1.67x | 1.67x |
| mset | 99,933 (20%) | 99,933 (14%) | 100,000 (20%) | 85,665 (13%) | 1.00x | 1.00x | 0.86x |

p99 latency in ms, and server CPU time per request in microseconds:

| Test | redis p99 | valkey p99 | blood-kv p99 | rust-kv p99 | redis CPU | valkey CPU | blood-kv CPU | rust-kv CPU |
|---|---|---|---|---|---|---|---|---|
| ping_mbulk | 0.343 | 0.391 | 0.335 | 0.487 | 3.77 | 3.87 | 3.17 | 3.63 |
| set | 0.383 | 0.399 | 0.607 | 0.479 | 4.53 | 4.65 | 5.92 | 6.42 |
| get | 0.375 | 0.367 | 0.607 | 0.487 | 4.48 | 4.47 | 6.12 | 6.18 |
| incr | 0.375 | 0.383 | 0.639 | 0.471 | 4.45 | 4.50 | 6.28 | 6.47 |
| lpush | 0.343 | 0.335 | 0.503 | 0.519 | 4.02 | 3.98 | 4.60 | 5.78 |
| lpop | 0.351 | 0.359 | 0.535 | 0.503 | 4.08 | 4.10 | 4.90 | 5.02 |
| lrange_100 | 0.479 | 0.495 | 0.207 | 0.175 | 11.53 | 11.53 | 9.00 | 10.13 |
| mset | 0.663 | 0.679 | 0.743 | 0.735 | 8.67 | 9.07 | 8.87 | 10.60 |

### 16 requests pipelined per connection (50 connections, 3-byte values)

Median requests per second (spread across rounds in brackets). Relative to Redis in the last columns.

| Test | redis | valkey | blood-kv | rust-kv | valkey / redis | blood-kv / redis | rust-kv / redis |
|---|---|---|---|---|---|---|---|
| ping_mbulk | 2,284,409 (0%) | 2,284,409 (0%) | 3,996,004 (20%) | 4,000,000 (20%) | 1.00x | 1.75x | 1.75x |
| set | 1,142,204 (8%) | 999,500 (13%) | 1,230,391 (32%) | 1,142,531 (7%) | 0.88x | 1.08x | 1.00x |
| get | 1,230,012 (22%) | 1,065,814 (19%) | 1,332,889 (23%) | 1,230,391 (8%) | 0.87x | 1.08x | 1.00x |
| incr | 1,230,012 (25%) | 1,142,204 (7%) | 940,955 (13%) | 1,142,204 (7%) | 0.93x | 0.76x | 0.93x |
| lpush | 1,776,988 (10%) | 1,598,721 (0%) | 1,776,988 (23%) | 1,776,988 (12%) | 0.90x | 1.00x | 1.00x |
| lpop | 1,598,721 (0%) | 1,454,017 (10%) | 1,999,001 (20%) | 2,000,000 (0%) | 0.91x | 1.25x | 1.25x |
| lrange_100 | 234,742 (0%) | 234,797 (0%) | 443,656 (0%) | 443,656 (13%) | 1.00x | 1.89x | 1.89x |
| mset | 266,241 (13%) | 266,241 (15%) | 444,247 (13%) | 333,000 (14%) | 1.00x | 1.67x | 1.25x |

p99 latency in ms, and server CPU time per request in microseconds:

| Test | redis p99 | valkey p99 | blood-kv p99 | rust-kv p99 | redis CPU | valkey CPU | blood-kv CPU | rust-kv CPU |
|---|---|---|---|---|---|---|---|---|
| ping_mbulk | 0.439 | 0.471 | 0.151 | 0.167 | 0.39 | 0.40 | 0.22 | 0.22 |
| set | 0.887 | 1.031 | 1.031 | 0.871 | 0.87 | 0.96 | 0.77 | 0.86 |
| get | 0.887 | 0.943 | 0.999 | 0.759 | 0.79 | 0.90 | 0.74 | 0.75 |
| incr | 0.815 | 0.935 | 1.383 | 0.847 | 0.79 | 0.87 | 1.00 | 0.86 |
| lpush | 0.631 | 0.623 | 0.943 | 0.551 | 0.56 | 0.57 | 0.51 | 0.52 |
| lpop | 0.639 | 0.679 | 0.855 | 0.551 | 0.61 | 0.63 | 0.49 | 0.46 |
| lrange_100 | 3.623 | 3.775 | 1.311 | 1.191 | 4.70 | 4.65 | 1.87 | 1.93 |
| mset | 3.759 | 3.631 | 3.103 | 3.399 | 3.57 | 3.53 | 2.02 | 2.99 |

### One request at a time, 1 KB values

Median requests per second (spread across rounds in brackets). Relative to Redis in the last columns.

| Test | redis | valkey | blood-kv | rust-kv | valkey / redis | blood-kv / redis | rust-kv / redis |
|---|---|---|---|---|---|---|---|
| set | 177,620 (0%) | 177,699 (0%) | 145,402 (8%) | 133,289 (0%) | 1.00x | 0.82x | 0.75x |
| get | 177,462 (0%) | 199,900 (11%) | 145,455 (10%) | 133,333 (9%) | 1.13x | 0.82x | 0.75x |

p99 latency in ms, and server CPU time per request in microseconds:

| Test | redis p99 | valkey p99 | blood-kv p99 | rust-kv p99 | redis CPU | valkey CPU | blood-kv CPU | rust-kv CPU |
|---|---|---|---|---|---|---|---|---|
| set | 0.471 | 0.471 | 0.647 | 0.479 | 5.42 | 5.37 | 6.80 | 6.93 |
| get | 0.439 | 0.415 | 0.607 | 0.463 | 5.20 | 4.97 | 6.25 | 6.93 |

