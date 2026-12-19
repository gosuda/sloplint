sig Node {}
pred step[n: Node] {
  // Step 1: n exists
  some n
  // Step 2: n has no loop
  no n & n
}
