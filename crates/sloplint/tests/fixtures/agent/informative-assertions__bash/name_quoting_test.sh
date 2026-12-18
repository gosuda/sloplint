testCacheReadable() {
  local status
  test -r "$HOME/.cache/index"
  status=$?
  \assertTrue "$status"
  "assertTrue" "$status"
  command assertTrue "$status"
}

. ./shunit2
