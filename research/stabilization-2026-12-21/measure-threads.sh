#!/usr/bin/env bash
set -euo pipefail
bin=${1:?Usage: bash measure-threads.sh /path/to/sloplint}
[[ $bin = /* ]] || bin="$PWD/$bin"
[[ -x $bin && -d /proc/self ]] || exit 2
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
mkdir proj
export XDG_CACHE_HOME=$tmp/cache
cd proj
: > sloplint.toml
for i in $(seq 100); do printf 'pub fn handle() {}\n' > "m$i.rs"; done
for config in uncached cached; do
 args=()
 if [[ $config == uncached ]]; then args+=(--no-cache); fi
 for threads in 1 4 8; do
   RAYON_NUM_THREADS=$threads "$bin" check --rule grep/generic-name --jobs 1 --format json "${args[@]}" >"$tmp/${config}-$threads" &
   pid=$!
   high=0
   while [[ -f /proc/$pid/status ]]; do
      n=$(awk '/Threads:/{print $2}' /proc/$pid/status 2>/dev/null || true)
      if (( n > high )); then high=$n; fi
   done
   wait "$pid"
   cmp "$tmp/uncached-1" "$tmp/${config}-$threads"
   printf '%s, --jobs 1, RAYON_NUM_THREADS=%d, peak sampled threads=%d\n' "$config" "$threads" "$high"
 done
done
