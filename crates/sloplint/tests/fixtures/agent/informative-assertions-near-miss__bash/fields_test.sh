testCacheReadable() {
  local status
  test -r "$HOME/.cache/index"
  status=$?
  assertTrue $status
  assertTrue 'cache index must be readable' $1
  assertTrue "$0"
  assertTrue "$10"
  assertFalse "$#"
}

. ./shunit2
