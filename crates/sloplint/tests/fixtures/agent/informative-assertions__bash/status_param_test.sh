testCacheReadable() {
  test -r "$HOME/.cache/index"
  assertTrue "$?"
  [[ -e "$HOME/.cache/lock" ]]
  assertFalse "${?}"
  test -d "$HOME/.cache"
  assertTrue $?
}

. ./shunit2
