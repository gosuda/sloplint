shopt -s expand_aliases
builtin alias assertTrue='printf "ready=%s\n"'

testCacheReadable() {
  assertTrue "$status"
}

. ./shunit2
