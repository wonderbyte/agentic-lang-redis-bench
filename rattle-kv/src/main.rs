//! rattle-kv: the same server again, in Rattle's Rust dialect (a `.rs` crate root).
//! The protocol and store code is rust-kv's, unchanged. The I/O is new: mio isn't available, so
//! the event loop calls Linux directly through `std::os::linux` (socket, accept4, epoll, read,
//! write), level-triggered like blood-kv. Built with `rattle build --unproved -O3`, so no proof
//! covers this binary. Not a production server.

use std::collections::{HashMap, VecDeque};
use std::os::linux;

const MAX_INBOX: usize = 64 << 20;
const MAX_BULK: i64 = 512 << 20;
const MAX_ARGS: i64 = 1 << 20;
const MAX_OUTBOX: usize = 256 << 20;

const LISTENER: u64 = u64::MAX;
const EPOLLIN: u32 = 1;
const EPOLLOUT: u32 = 4;
const EPOLLERR: u32 = 8;
const EPOLLHUP: u32 = 16;
const EAGAIN: isize = -11;
const EINTR: isize = -4;
const BATCH: usize = 256;

enum Val {
    Text(Vec<u8>),
    List(VecDeque<Vec<u8>>),
}

struct Entry {
    val: Val,
    deadline: u64, // ms, 0 = none
}

type Data = HashMap<Vec<u8>, Entry>;

enum Parse {
    Got(usize),
    Need,
    Bad(&'static str),
}

fn parse_int(b: &[u8]) -> Option<i64> {
    let (neg, digits) = match b.first() {
        Some(b'-') => (true, &b[1..]),
        _ => (false, b),
    };
    if digits.is_empty() || digits.len() > 18 {
        return None;
    }
    let mut acc: i64 = 0;
    for &c in digits {
        if !c.is_ascii_digit() {
            return None;
        }
        acc = acc * 10 + (c - b'0') as i64;
    }
    Some(if neg { -acc } else { acc })
}

fn find_nl(buf: &[u8], from: usize) -> Option<usize> {
    buf[from..].iter().position(|&c| c == b'\n').map(|i| i + from)
}

fn parse(buf: &[u8], at: usize, args: &mut Vec<(usize, usize)>) -> Parse {
    args.clear();
    let n = buf.len();
    if at >= n {
        return Parse::Need;
    }
    if buf[at] != b'*' {
        return parse_inline(buf, at, args);
    }
    let Some(nl) = find_nl(buf, at) else {
        return if n - at > 65536 { Parse::Bad("Protocol error: too big mbulk count string") } else { Parse::Need };
    };
    if nl == at || buf[nl - 1] != b'\r' {
        return Parse::Bad("Protocol error: expected CRLF");
    }
    let Some(count) = parse_int(&buf[at + 1..nl - 1]) else {
        return Parse::Bad("Protocol error: invalid multibulk length");
    };
    if count <= 0 {
        return Parse::Got(nl + 1);
    }
    if count > MAX_ARGS {
        return Parse::Bad("Protocol error: invalid multibulk length");
    }
    let mut pos = nl + 1;
    for _ in 0..count {
        if pos >= n {
            return Parse::Need;
        }
        if buf[pos] != b'$' {
            return Parse::Bad("Protocol error: expected '$'");
        }
        let Some(hl) = find_nl(buf, pos) else { return Parse::Need };
        if buf[hl - 1] != b'\r' {
            return Parse::Bad("Protocol error: expected CRLF");
        }
        let len = match parse_int(&buf[pos + 1..hl - 1]) {
            Some(l) if (0..=MAX_BULK).contains(&l) => l as usize,
            _ => return Parse::Bad("Protocol error: invalid bulk length"),
        };
        let body = hl + 1;
        let end = body + len;
        if end + 2 > n {
            return Parse::Need;
        }
        if buf[end] != b'\r' || buf[end + 1] != b'\n' {
            return Parse::Bad("Protocol error: expected CRLF after bulk");
        }
        args.push((body, len));
        pos = end + 2;
    }
    Parse::Got(pos)
}

fn parse_inline(buf: &[u8], at: usize, args: &mut Vec<(usize, usize)>) -> Parse {
    let Some(nl) = find_nl(buf, at) else {
        return if buf.len() - at > 65536 { Parse::Bad("Protocol error: too big inline request") } else { Parse::Need };
    };
    let stop = if nl > at && buf[nl - 1] == b'\r' { nl - 1 } else { nl };
    let mut word = None;
    for i in at..stop {
        let space = buf[i] == b' ' || buf[i] == b'\t';
        match (space, word) {
            (true, Some(w)) => {
                args.push((w, i - w));
                word = None;
            }
            (false, None) => word = Some(i),
            _ => {}
        }
    }
    if let Some(w) = word {
        args.push((w, stop - w));
    }
    Parse::Got(nl + 1)
}

/// Appends the decimal digits of `n` without allocating.
fn put_num(out: &mut Vec<u8>, n: i64) {
    let mut tmp = [0u8; 20];
    let mut i = tmp.len();
    let neg = n < 0;
    let mut v = n.unsigned_abs();
    loop {
        i -= 1;
        tmp[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if neg {
        out.push(b'-');
    }
    out.extend_from_slice(&tmp[i..]);
}

fn put_bulk(out: &mut Vec<u8>, b: &[u8]) {
    out.push(b'$');
    put_num(out, b.len() as i64);
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(b);
    out.extend_from_slice(b"\r\n");
}
fn put_int(out: &mut Vec<u8>, n: i64) {
    out.push(b':');
    put_num(out, n);
    out.extend_from_slice(b"\r\n");
}
fn put_arr(out: &mut Vec<u8>, n: usize) {
    out.push(b'*');
    put_num(out, n as i64);
    out.extend_from_slice(b"\r\n");
}
fn put_err(out: &mut Vec<u8>, s: &str) {
    out.push(b'-');
    out.extend_from_slice(s.as_bytes());
    out.extend_from_slice(b"\r\n");
}
const NIL: &[u8] = b"$-1\r\n";
const OK: &[u8] = b"+OK\r\n";
const WRONGTYPE: &str = "WRONGTYPE Operation against a key holding the wrong kind of value";
const NOTINT: &str = "ERR value is not an integer or out of range";

fn arity(out: &mut Vec<u8>, name: &str) {
    put_err(out, &format!("ERR wrong number of arguments for '{name}' command"));
}

fn is_live(data: &mut Data, key: &[u8], now: u64) -> bool {
    match data.get(key) {
        None => false,
        Some(e) if e.deadline != 0 && e.deadline <= now => {
            data.remove(key);
            false
        }
        Some(_) => true,
    }
}

fn exec(data: &mut Data, args: &[(usize, usize)], buf: &[u8], out: &mut Vec<u8>, now: u64) -> bool {
    if args.is_empty() {
        return true;
    }
    let a = |i: usize| &buf[args[i].0..args[i].0 + args[i].1];
    let argc = args.len();
    // Upper-case the command name on the stack: no allocation per command.
    let mut name = [0u8; 16];
    let raw = a(0);
    let cmd: &[u8] = if raw.len() <= 16 {
        for (d, s) in name.iter_mut().zip(raw) {
            *d = s.to_ascii_uppercase();
        }
        &name[..raw.len()]
    } else {
        raw
    };
    match cmd {
        b"GET" | b"MGET" => {
            let soft = cmd == b"MGET";
            if (!soft && argc != 2) || argc < 2 {
                arity(out, "get");
                return true;
            }
            if soft {
                put_arr(out, argc - 1);
            }
            for i in 1..argc {
                let k = a(i);
                if !is_live(data, k, now) {
                    out.extend_from_slice(NIL);
                    continue;
                }
                match &data[k].val {
                    Val::Text(b) => put_bulk(out, b),
                    Val::List(_) if soft => out.extend_from_slice(NIL),
                    Val::List(_) => put_err(out, WRONGTYPE),
                }
            }
        }
        b"SET" => {
            if argc < 3 {
                arity(out, "set");
                return true;
            }
            let (mut deadline, mut nx, mut xx, mut ok) = (0u64, false, false, true);
            let mut i = 3;
            while i < argc && ok {
                let o = a(i).to_ascii_uppercase();
                let o = o.as_slice();
                match o {
                    b"NX" => {
                        nx = true;
                        i += 1;
                    }
                    b"XX" => {
                        xx = true;
                        i += 1;
                    }
                    b"EX" | b"PX" if i + 1 < argc => {
                        match parse_int(a(i + 1)) {
                            Some(v) if v > 0 => {
                                deadline = now + if o == b"EX" { v as u64 * 1000 } else { v as u64 };
                            }
                            _ => ok = false,
                        }
                        i += 2;
                    }
                    _ => ok = false,
                }
            }
            if !ok {
                put_err(out, "ERR syntax error");
                return true;
            }
            if nx || xx {
                let exists = is_live(data, a(1), now);
                if (nx && exists) || (xx && !exists) {
                    out.extend_from_slice(NIL);
                    return true;
                }
            }
            data.insert(a(1).to_vec(), Entry { val: Val::Text(a(2).to_vec()), deadline });
            out.extend_from_slice(OK);
        }
        b"PING" => {
            if argc == 1 {
                out.extend_from_slice(b"+PONG\r\n")
            } else {
                put_bulk(out, a(1))
            }
        }
        b"INCR" | b"DECR" | b"INCRBY" | b"DECRBY" => {
            let want = if cmd.len() == 4 { 2 } else { 3 };
            if argc != want {
                arity(out, "incr");
                return true;
            }
            let mut by = if want == 3 {
                match parse_int(a(2)) {
                    Some(v) => v,
                    None => {
                        put_err(out, NOTINT);
                        return true;
                    }
                }
            } else {
                1
            };
            if cmd.starts_with(b"DECR") {
                by = -by;
            }
            let k = a(1);
            is_live(data, k, now);
            let (n, deadline) = match data.get(k) {
                None => (0, 0),
                Some(Entry { val: Val::Text(b), deadline }) => match parse_int(b) {
                    Some(n) => (n, *deadline),
                    None => {
                        put_err(out, NOTINT);
                        return true;
                    }
                },
                Some(_) => {
                    put_err(out, WRONGTYPE);
                    return true;
                }
            };
            let next = n + by;
            let mut digits = Vec::with_capacity(20);
            put_num(&mut digits, next);
            match data.get_mut(k) {
                Some(e) => *e = Entry { val: Val::Text(digits), deadline },
                None => {
                    data.insert(k.to_vec(), Entry { val: Val::Text(digits), deadline });
                }
            }
            put_int(out, next);
        }
        b"LPUSH" | b"RPUSH" => {
            if argc < 3 {
                arity(out, "push");
                return true;
            }
            let k = a(1);
            is_live(data, k, now);
            let e = data.entry(k.to_vec()).or_insert_with(|| Entry { val: Val::List(VecDeque::new()), deadline: 0 });
            let Val::List(l) = &mut e.val else {
                put_err(out, WRONGTYPE);
                return true;
            };
            for i in 2..argc {
                if cmd[0] == b'L' {
                    l.push_front(a(i).to_vec())
                } else {
                    l.push_back(a(i).to_vec())
                }
            }
            put_int(out, l.len() as i64);
        }
        b"LPOP" | b"RPOP" => {
            if argc != 2 {
                arity(out, "pop");
                return true;
            }
            let k = a(1);
            if !is_live(data, k, now) {
                out.extend_from_slice(NIL);
                return true;
            }
            let e = data.get_mut(k).unwrap();
            let Val::List(l) = &mut e.val else {
                put_err(out, WRONGTYPE);
                return true;
            };
            let got = if cmd[0] == b'L' { l.pop_front() } else { l.pop_back() };
            match got {
                Some(item) => put_bulk(out, &item),
                None => out.extend_from_slice(NIL),
            }
            if l.is_empty() {
                data.remove(k);
            }
        }
        b"LLEN" => {
            if argc != 2 {
                arity(out, "llen");
                return true;
            }
            let k = a(1);
            if !is_live(data, k, now) {
                put_int(out, 0);
                return true;
            }
            match &data[k].val {
                Val::List(l) => put_int(out, l.len() as i64),
                _ => put_err(out, WRONGTYPE),
            }
        }
        b"LRANGE" => {
            if argc != 4 {
                arity(out, "lrange");
                return true;
            }
            let (Some(start), Some(stop)) = (parse_int(a(2)), parse_int(a(3))) else {
                put_err(out, NOTINT);
                return true;
            };
            let k = a(1);
            if !is_live(data, k, now) {
                put_arr(out, 0);
                return true;
            }
            let Val::List(l) = &data[k].val else {
                put_err(out, WRONGTYPE);
                return true;
            };
            let len = l.len() as i64;
            let s = if start < 0 { len + start } else { start }.max(0);
            let e = if stop < 0 { len + stop } else { stop }.min(len - 1);
            if s > e || s >= len {
                put_arr(out, 0);
            } else {
                put_arr(out, (e - s + 1) as usize);
                for item in l.range(s as usize..=e as usize) {
                    put_bulk(out, item);
                }
            }
        }
        b"MSET" => {
            if argc < 3 || argc % 2 == 0 {
                arity(out, "mset");
                return true;
            }
            for i in (1..argc).step_by(2) {
                data.insert(a(i).to_vec(), Entry { val: Val::Text(a(i + 1).to_vec()), deadline: 0 });
            }
            out.extend_from_slice(OK);
        }
        b"DEL" | b"UNLINK" | b"EXISTS" => {
            if argc < 2 {
                arity(out, "del");
                return true;
            }
            let del = cmd != b"EXISTS";
            let mut n = 0;
            for i in 1..argc {
                if is_live(data, a(i), now) {
                    n += 1;
                    if del {
                        data.remove(a(i));
                    }
                }
            }
            put_int(out, n);
        }
        b"EXPIRE" | b"PEXPIRE" => {
            if argc != 3 {
                arity(out, "expire");
                return true;
            }
            let Some(t) = parse_int(a(2)) else {
                put_err(out, NOTINT);
                return true;
            };
            let ms = if cmd == b"EXPIRE" { t * 1000 } else { t };
            let k = a(1);
            if !is_live(data, k, now) {
                put_int(out, 0);
                return true;
            }
            if ms <= 0 {
                data.remove(k);
            } else {
                data.get_mut(k).unwrap().deadline = now + ms as u64;
            }
            put_int(out, 1);
        }
        b"TTL" | b"PTTL" => {
            if argc != 2 {
                arity(out, "ttl");
                return true;
            }
            let k = a(1);
            if !is_live(data, k, now) {
                put_int(out, -2);
                return true;
            }
            let d = data[k].deadline;
            if d == 0 {
                put_int(out, -1)
            } else {
                let left = (d - now) as i64;
                put_int(out, if cmd == b"TTL" { (left + 500) / 1000 } else { left });
            }
        }
        b"PERSIST" => {
            if argc != 2 {
                arity(out, "persist");
                return true;
            }
            let k = a(1);
            if !is_live(data, k, now) {
                put_int(out, 0);
                return true;
            }
            let e = data.get_mut(k).unwrap();
            let had = e.deadline != 0;
            e.deadline = 0;
            put_int(out, had as i64);
        }
        b"APPEND" => {
            if argc != 3 {
                arity(out, "append");
                return true;
            }
            let k = a(1);
            is_live(data, k, now);
            let e = data.entry(k.to_vec()).or_insert_with(|| Entry { val: Val::Text(Vec::new()), deadline: 0 });
            let Val::Text(b) = &mut e.val else {
                put_err(out, WRONGTYPE);
                return true;
            };
            b.extend_from_slice(a(2));
            put_int(out, b.len() as i64);
        }
        b"STRLEN" => {
            if argc != 2 {
                arity(out, "strlen");
                return true;
            }
            let k = a(1);
            if !is_live(data, k, now) {
                put_int(out, 0);
                return true;
            }
            match &data[k].val {
                Val::Text(b) => put_int(out, b.len() as i64),
                _ => put_err(out, WRONGTYPE),
            }
        }
        b"ECHO" => {
            if argc != 2 {
                arity(out, "echo")
            } else {
                put_bulk(out, a(1))
            }
        }
        b"DBSIZE" => put_int(out, data.len() as i64),
        b"FLUSHALL" | b"FLUSHDB" => {
            data.clear();
            out.extend_from_slice(OK);
        }
        b"SELECT" | b"CLIENT" => out.extend_from_slice(OK),
        b"CONFIG" => {
            if argc >= 3 {
                put_arr(out, 2);
                put_bulk(out, a(2));
                put_bulk(out, b"");
            } else {
                put_arr(out, 0);
            }
        }
        b"COMMAND" => put_arr(out, 0),
        b"HELLO" => put_err(out, "NOPROTO this server speaks RESP2 only"),
        b"INFO" => put_bulk(out, b"# Server\r\nredis_version:7.0.0\r\nserver_name:rust-kv\r\n"),
        b"QUIT" => {
            out.extend_from_slice(OK);
            return false;
        }
        _ => {
            let name: String = a(0).iter().take(64).map(|&b| if (b' '..=b'~').contains(&b) { b as char } else { '?' }).collect();
            put_err(out, &format!("ERR unknown command '{name}'"));
        }
    }
    true
}

fn take(data: &mut Data, args: &mut Vec<(usize, usize)>, c: &mut Conn, now: u64) {
    let mut at = 0;
    while !c.closing {
        match parse(&c.inbox, at, args) {
            Parse::Need => break,
            Parse::Bad(msg) => {
                put_err(&mut c.outbox, &format!("ERR {msg}"));
                c.closing = true;
            }
            Parse::Got(next) => {
                if !exec(data, args, &c.inbox, &mut c.outbox, now) {
                    c.closing = true;
                }
                at = next;
            }
        }
    }
    if c.closing {
        at = c.inbox.len();
    }
    c.inbox.drain(..at);
}


struct Conn {
    fd: u32,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    closing: bool,
    writable: bool,
}

fn event(events: u32, token: u64) -> [u8; 12] {
    let mut e = [0u8; 12];
    e[..4].copy_from_slice(&events.to_le_bytes());
    e[4..].copy_from_slice(&token.to_le_bytes());
    e
}

fn now_ms() -> u64 {
    let mut ts = [0u8; 16];
    linux::clock_gettime(1, &mut ts);
    let mut s = [0u8; 8];
    let mut ns = [0u8; 8];
    s.copy_from_slice(&ts[..8]);
    ns.copy_from_slice(&ts[8..]);
    u64::from_le_bytes(s) * 1000 + u64::from_le_bytes(ns) / 1_000_000
}

fn close(fd: u32) {
    unsafe {
        linux::close(fd);
    }
}

/// Writes what it can. Returns whether the client stays open.
fn flush(ep: u32, c: &mut Conn) -> bool {
    let mut at = 0;
    while at < c.outbox.len() {
        let n = linux::write(c.fd, &c.outbox[at..]);
        if n > 0 {
            at += n as usize;
        } else if n == EAGAIN {
            break;
        } else if n == EINTR {
            continue;
        } else {
            return false;
        }
    }
    c.outbox.drain(..at);
    if c.outbox.is_empty() && c.closing {
        return false;
    }
    if c.outbox.len() > MAX_OUTBOX {
        return false;
    }
    let want = !c.outbox.is_empty();
    if want != c.writable {
        c.writable = want;
        let ev = event(if want { EPOLLOUT } else { EPOLLIN }, c.fd as u64);
        if linux::epoll_ctl_mod(ep, 3, c.fd, Some(&ev)) < 0 {
            return false;
        }
    }
    true
}

fn on_readable(ep: u32, c: &mut Conn, data: &mut Data, args: &mut Vec<(usize, usize)>, chunk: &mut [u8], now: u64) -> bool {
    let n = linux::read(c.fd, chunk);
    if n == 0 {
        return false;
    }
    if n == EAGAIN || n == EINTR {
        return true;
    }
    if n < 0 {
        return false;
    }
    c.inbox.extend_from_slice(&chunk[..n as usize]);
    take(data, args, c, now);
    c.inbox.len() <= MAX_INBOX && flush(ep, c)
}

fn main() {
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(6392);
    let ls = linux::socket(2, 1 | 0x800 | 0x80000, 0);
    if ls < 0 {
        eprintln!("rattle-kv: socket failed: {ls}");
        return;
    }
    let ls = ls as u32;
    let one = 1u32.to_le_bytes();
    linux::setsockopt_reuseaddr(ls, 1, 2, Some(&one), 4);
    let p = port.to_be_bytes();
    let addr = [2u8, 0, p[0], p[1], 127, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    if linux::bind(ls, Some(&addr), 16) != 0 || linux::listen(ls, 511) != 0 {
        eprintln!("rattle-kv: cannot listen on port {port}");
        return;
    }
    let ep = linux::epoll_create1(0x80000);
    if ep < 0 {
        eprintln!("rattle-kv: epoll_create1 failed");
        return;
    }
    let ep = ep as u32;
    linux::epoll_ctl_add(ep, 1, ls, Some(&event(EPOLLIN, LISTENER)));
    eprintln!("rattle-kv: listening on 127.0.0.1:{port}");
    let mut conns: HashMap<u32, Conn> = HashMap::new();
    let mut data: Data = HashMap::with_capacity(1024);
    let mut args = Vec::with_capacity(16);
    let mut chunk = vec![0u8; 65536];
    let mut events = vec![0u8; BATCH * 12];
    loop {
        let got = linux::epoll_wait(ep, &mut events, BATCH as u32, u32::MAX);
        if got < 0 {
            if got == EINTR {
                continue;
            }
            eprintln!("rattle-kv: epoll_wait failed: {got}");
            return;
        }
        let now = now_ms();
        for i in 0..got as usize {
            let e = &events[i * 12..i * 12 + 12];
            let mut f = [0u8; 4];
            let mut t = [0u8; 8];
            f.copy_from_slice(&e[..4]);
            t.copy_from_slice(&e[4..]);
            let flags = u32::from_le_bytes(f);
            let token = u64::from_le_bytes(t);
            if token == LISTENER {
                loop {
                    let fd = linux::accept4_no_address(ls, 0, 0, 0x800 | 0x80000);
                    if fd < 0 {
                        break;
                    }
                    let fd = fd as u32;
                    linux::setsockopt_nodelay(fd, 6, 1, Some(&one), 4);
                    if linux::epoll_ctl_add(ep, 1, fd, Some(&event(EPOLLIN, fd as u64))) == 0 {
                        conns.insert(fd, Conn { fd, inbox: Vec::with_capacity(16384), outbox: Vec::with_capacity(16384), closing: false, writable: false });
                    } else {
                        close(fd);
                    }
                }
                continue;
            }
            let fd = token as u32;
            let Some(c) = conns.get_mut(&fd) else { continue };
            let open = if c.writable {
                flush(ep, c)
            } else if flags & EPOLLIN != 0 {
                on_readable(ep, c, &mut data, &mut args, &mut chunk, now)
            } else {
                flags & (EPOLLERR | EPOLLHUP) == 0
            };
            if !open {
                conns.remove(&fd);
                linux::epoll_ctl_del(ep, 2, fd);
                close(fd);
            }
        }
    }
}
