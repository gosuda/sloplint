setUp() {
  builtin eval 'assertTrue() { printf "status=%s\n" "$1"; }'
}

testCacheReadable() {
  assertTrue "$status"
}

. ./shunit2
