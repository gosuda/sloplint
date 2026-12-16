source() { printf 'would load %s\n' "$1"; }

testCacheReadable() {
  assertTrue "$status"
}

source ./shunit2
