#!/usr/bin/env bash
# Builds rattle-kv with a Rattle compiler, from the standard library's source, with no proofs.
# Usage: build-rattle.sh RATTLE_REPO_FOLDER OUTPUT [extra rattle options, e.g. -O3]
set -euo pipefail
repo=$1; out=$2; shift 2
here=$(cd "$(dirname "$0")/.." && pwd)
L=$repo/rattle/library
cd "$repo/rattle"
build/rattle build --unproved "$@" --crate-name rattle_kv --output "$out" \
  --library-crates core,os,access,heap,global,alloc,std \
  core=$L/core/src/lib.rt os=$L/os/src/lib.rt,core access=$L/access/src/lib.rt,core,os \
  heap=$L/heap/src/lib.rt,core,access,os global=$L/global/src/lib.rt,core alloc=$L/alloc/src/lib.rt,core,global \
  std=$L/std/src/lib.rt,core,access,alloc,global,heap,os \
  rattle_kv=$here/rattle-kv/src/main.rs,core,std
