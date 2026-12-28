#!/usr/bin/env python3
"""Builds the report page from page_template.html and the run summary. Usage: make_page.py OUT.html"""
import html, json, os, re, sys
base = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
summary = json.load(open(f"{base}/results/run3-summary.json"))
mem = json.load(open(f"{base}/results/memory3.json"))
src = open(f"{base}/blood-kv/main.blood").read()
code = re.search(r"pub fn cmd_get\(.*?\n}\n", src, re.S).group(0).rstrip()
def g(p, t, s):
    return next(x for x in summary if x["profile"] == p and x["test"] == t and x["server"] == s)
p16a, p16b, p16r = g("p16", "get", "rattle-kv")["rps"], g("p16", "get", "blood-kv")["rps"], g("p16", "get", "redis")["rps"]
p1a, p1b, p1r = g("p1", "get", "rattle-kv")["rps"], g("p1", "get", "blood-kv")["rps"], g("p1", "get", "redis")["rps"]
memo = {m["server"]: dict(server=m["server"], per=(m["rss_loaded_kb"] - m["rss_idle_kb"]) * 1024 / m["keys"], loaded=m["rss_loaded_kb"] / 1024) for m in mem}
kpi = [
    dict(c="r", big=f"{p16a/p16r:.2f}x Redis", text=f"Rattle’s GET rate with 16 commands pipelined: {p16a/1e6:.2f} million a second against Redis’s {p16r/1e6:.2f} million. One at a time it tied Redis, at {p1a/p1r:.2f}x"),
    dict(c="b", big=f"{p16b/p16r:.2f}x Redis", text=f"Blood’s pipelined GET rate. One at a time it was {p1b/p1r:.2f}x, so Redis stays ahead when every reply is waited for"),
    dict(c="", big=f"{memo['blood-kv']['per']:.0f} vs {memo['redis']['per']:.0f}", text="Bytes per key with 100-byte values, Blood and Rattle against Redis. Redis packs its data tighter"),
]
data = dict(summary=[{k: x[k] for k in ("profile", "test", "server", "rps", "p99", "cpu_us", "spread")} for x in summary], kpi=kpi, memory=list(memo.values()))
takes = """<div><h3>Pipelined, the toy servers do less per command</h3><p>With 16 commands per read, the cost is the work per command. My servers skip what Redis does for every command: stats, the eviction clock, keyspace events, client tracking. The plain Rust version gains too, so this shows Blood and Rattle in Rust’s class, not beating Redis at Redis’s job.</p></div>
<div><h3>Rattle beat Rust with the same code, mostly</h3><p>rattle-kv runs rust-kv’s protocol and store code unchanged, and both hash with seeded SipHash. But the event loops differ: Rattle calls epoll directly, Rust goes through mio. So the gap is part compiler and part event loop, and I can’t split it yet.</p></div>
<div><h3>One at a time, every wake-up counts</h3><p>Here each reply costs a round trip, and Blood spent more CPU per GET than Redis. Part of that is my code: blood-kv copies each key into a new string on every lookup. Memory goes the other way for Redis: its packed encodings cost about 209 bytes per key against 277, and reading 100 list items back out of them is why LRANGE is slower.</p></div>"""
page = open(f"{base}/scripts/page_template.html").read()
rep = {
    "__HEADLINE__": "Rattle beat Redis by about 1.5x on pipelined GETs and SETs. Blood came closer to a tie, and Redis held its ground one request at a time",
    "__LEDE__": "I built a small Redis-compatible server in Blood, the pre-alpha systems language from Anomaly, and in Rust, then compiled the Rust code with Rattle, Anthropic’s verified Rust dialect. All three ran against real Redis and Valkey under redis-benchmark on one machine. For two languages that went public this month, they held their own. These are still toy servers with none of Redis’s features, so read the gaps with that in mind.",
    "__ROUNDS__": "4",
    "__BLOOD_CODE__": html.escape(code, quote=False),
    "__TAKES__": takes,
    "__DATA__": json.dumps(data, separators=(",", ":")).replace("<", "\\u003c"),
}
for k, v in rep.items():
    page = page.replace(k, v)
open(sys.argv[1], "w").write(page)
print("ok", len(page))
