#!/usr/bin/env bash
# Sends the same commands to each server and compares every reply with real Redis.
# Usage: conformance.sh PORT_UNDER_TEST [REFERENCE_PORT]
set -u
port=$1
ref=${2:-6379}
cmds=(
  "FLUSHALL" "PING" "PING hello" "ECHO hi" "SET a 1" "GET a" "INCR a" "INCRBY a 10" "DECR a" "DECRBY a 3"
  "GET missing" "SET s hello" "INCR s" "APPEND s _world" "STRLEN s" "GET s"
  "LPUSH l x y z" "RPUSH l w" "LRANGE l 0 -1" "LRANGE l 1 2" "LRANGE l -2 -1" "LRANGE l 5 10" "LRANGE l -100 100"
  "LLEN l" "LPOP l" "RPOP l" "GET l" "INCR l" "SET l v" "LPUSH s x"
  "MSET k1 v1 k2 v2" "MGET k1 k2 missing l" "EXISTS k1 missing k2" "DEL k1 missing" "EXISTS k1"
  "SET e v PX 100000" "PERSIST e" "TTL e" "EXPIRE e 100" "TTL e" "TTL missing" "EXPIRE missing 10"
  "SET nx 1 NX" "SET nx 2 NX" "GET nx" "SET xx 1 XX" "GET xx" "SET nx 3 XX" "GET nx" "SET bad v EX 0"
  "SET bad v FOO" "DBSIZE" "GET" "SET onlykey" "LPOP missing" "LLEN missing" "LRANGE missing 0 -1"
  "INCR big" "INCRBY big notanumber" "SELECT 0"
)
fail=0
for c in "${cmds[@]}"; do
  want=$(redis-cli -p "$ref" $c 2>&1)
  got=$(redis-cli -p "$port" $c 2>&1)
  if [ "$want" != "$got" ]; then
    # Error wording may differ; count it as a match when both are errors.
    if [[ "$want" == ERR* || "$want" == WRONGTYPE* ]] && [[ "$got" == ERR* || "$got" == WRONGTYPE* ]]; then
      continue
    fi
    echo "MISMATCH: $c"; echo "  redis: $want"; echo "  this:  $got"; fail=$((fail+1))
  fi
done
# Expiry actually expires.
redis-cli -p "$port" SET gone v PX 50 >/dev/null; sleep 0.2
[ -z "$(redis-cli -p "$port" GET gone)" ] || { echo "MISMATCH: key did not expire"; fail=$((fail+1)); }
# Inline commands and pipelining in one packet.
got=$(printf 'PING\r\nSET  i  2\r\nGET i\r\nINCR i\r\n' | nc -q1 127.0.0.1 "$port" | tr -d '\r' | tr '\n' ' ')
[ "$got" == "+PONG +OK \$1 2 :3 " ] || { echo "MISMATCH: inline/pipelined: $got"; fail=$((fail+1)); }
# A 1 MB value round-trips.
head -c 1000000 /dev/zero | tr '\0' 'x' > /tmp/big.txt
redis-cli -p "$port" -x SET bigval < /tmp/big.txt >/dev/null
[ "$(redis-cli -p "$port" STRLEN bigval)" == "1000001" ] || [ "$(redis-cli -p "$port" STRLEN bigval)" == "1000000" ] || { echo "MISMATCH: big value"; fail=$((fail+1)); }
echo "checked ${#cmds[@]} commands + 3 extra checks on port $port: $fail mismatches"
exit $fail
