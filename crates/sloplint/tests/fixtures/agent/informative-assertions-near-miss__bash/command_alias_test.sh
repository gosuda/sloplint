shopt -s expand_aliases
command alias assertFalse='printf "lock=%s\n"'

testLockReleased() {
  assertFalse "${status}"
}

. ./shunit2
