assertTrue "$status"

testCacheReadable() {
  local status
  test -r "$HOME/.cache/index"
  status=$?
  assertTrue 'cache index must be readable' "$status"
  assertFalse "lock must be absent" "${status}"
  assertTrue '[ -r "$HOME/.cache/index" ]'
  assertFalse "${status:-1}"
  assertTrue "$@"
  [ -r "$HOME/.cache/index" ]
  [[ -e "$HOME/.cache/lock" ]]
}

. ./shunit2
