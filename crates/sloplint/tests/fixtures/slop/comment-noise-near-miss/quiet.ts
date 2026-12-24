// ========================
// Copyright 2026 Example Authors
// SPDX-License-Identifier: MIT
// ========================
export const sampleSource = `
// TODO
// Load the config
loadConfig();
// ========================
`;

// Configuration
export function refresh(loadConfig: () => void, clearCache: () => void): void {
  // Load the config because retries are unsafe after the cache is cleared.
  loadConfig();
  // Load the config
  clearCache(); // Your code goes here
  // Load the config
  // The second read picks up changes made during invalidation.
  loadConfig();
}

// +--------+     +-------+
// | source | --> | cache |
// +--------+     +-------+
export function publish(result: string, save: (text: string) => void): string {
  // TODO: Reject records longer than the cache's 4096-byte limit.
  const record = result.trim();
  // sloplint-allow(slop/comment-noise): The tutorial extracts this marker verbatim.
  // TODO
  save(record);
  // Example:
  // return result.toUpperCase();
  // Return the result
  return result;
}

// vim: set ts=2 sw=2 et:
export function reset(clearCache: () => void): void {
  clearCache();
  // Load the config
}

export function trim(totals: number[], limit: number): number[] {
  // Existing code
  const kept = totals.slice(0, limit);
  // ... other callers pass a sorted list

  // The rest of the list is dropped by design.

  // Existing code handles null here
  return kept;
}
