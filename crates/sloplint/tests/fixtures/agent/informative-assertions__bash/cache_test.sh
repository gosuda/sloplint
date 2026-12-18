setUp() {
  test -d "$HOME/.cache"
  ready=$?
}

testCacheReadable() {
  local status
  test -r "$HOME/.cache/index"
  status=$?
  assertTrue "$status"
  if [ "$ready" -eq 0 ]; then
    assertTrue "${ready}"
  fi
}

. ./shunit2
