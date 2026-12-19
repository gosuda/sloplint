sig Node {}
pred ordered[n: Node] {
  // The check runs in this order:
  // 1. n exists
  // 2. n has no loop
  some n
  no n & n
}
