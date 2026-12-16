testLockReleased() {
  assertFalse "${status}"
}

if [[ -f ./shunit2 ]]; then
  . ./shunit2
fi
