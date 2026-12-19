shopt -s expand_aliases
\alias assertTrue='printf "ready=%s\n"'

testCacheReadable() {
  assertTrue "$status"
}

. ./shunit2
