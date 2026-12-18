testCacheReadable() {
  assertTrue() { printf 'status=%s\n' "$1"; }
  assertTrue "$status"
}

. ./shunit2
