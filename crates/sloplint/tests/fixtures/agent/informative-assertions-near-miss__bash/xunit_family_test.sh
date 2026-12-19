testCacheCount() {
  local want got index
  want=3
  got=$(wc -l < "$HOME/.cache/index")
  assertEquals "$want" "$got"
  assertNotEquals "$want" "$got"
  assertSame "$want" "$got"
  assertNotSame "$want" "$got"
  index=$(cat "$HOME/.cache/index")
  assertNull "$index"
  assertNotNull "$index"
  assertTrue "[ \"$want\" = \"$got\" ]"
  assertEquals 'cache count' "$want" "$got"
  assertNull 'index must be empty' "$index"
}

. ./shunit2
