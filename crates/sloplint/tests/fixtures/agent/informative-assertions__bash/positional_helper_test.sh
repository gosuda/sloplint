assertReady() {
  assertTrue "$1"
}

testCacheReadable() {
  test -r "$HOME/.cache/index"
  assertReady "$?"
}

. ./shunit2
