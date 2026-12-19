// Step 1: comments outside a function body
// Step 2: are not steps of that body

export function plan(): number[] {
  // The pipeline runs in this order:
  // 1. Parse the input
  // 2. Validate it
  const steps = [1, 2];
  // Steps 1 and 2 above share one buffer.
  return steps; // 3) trailing comments do not count
}

export function single(): number {
  // Step 1: a lone step is not a sequence
  return 1;
}

export function allowed(): number {
  // sloplint-allow(slop/step-comment): kept to match the runbook
  // Step 1: load
  const a = 1;
  // Step 2: check
  const b = a + 1;
  // Step 3: save
  return b;
}
