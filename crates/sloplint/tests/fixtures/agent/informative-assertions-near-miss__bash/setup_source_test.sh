setUp() {
  . ./fake_asserts.sh
}

testCacheReadable() {
  assertTrue "$status"
}

. ./shunit2
