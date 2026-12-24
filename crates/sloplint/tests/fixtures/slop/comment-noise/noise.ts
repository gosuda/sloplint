// ----------------------------------------
export function start(loadConfig: () => void, ready: boolean, error: Error): void {
  // Load the config
  loadConfig();
  // Check if ready
  if (ready) {
    return;
  }
  // Throw the error
  throw error;
}

// ======== Batch processing ========
type Batch = { total: number; next: Batch | null };

export function sumBatches(head: Batch | null): number {
  let node: Batch | null;
  // Set node to head
  node = head;
  let result = 0;
  // While node
  while (node) {
    // TODO
    result += node.total;
    node = node.next;
  }
  // Return the result
  return result;
}

// ========================
// Output formatting
// ========================
export function formatTotal(total: number): string {
  // Your code goes here
  return total.toFixed(2);
}

export function mergeTotals(left: number[], right: number[]): number[] {
  const merged = left.concat(right);
  // ... rest of the code remains the same
  return merged;
}

export function sortTotals(totals: number[]): number[] {
  // Existing code unchanged
  return totals;
}

export class Ledger {
  // ... other methods ...
}
