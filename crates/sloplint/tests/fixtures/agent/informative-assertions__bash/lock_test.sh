testLockReleased() {
  local status
  [[ -e "$HOME/.cache/lock" ]]
  status=$?
  assertFalse "${status}"
}

source '/usr/share/shunit2/shunit2'
# vim: set filetype=sh:
