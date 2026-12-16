import { expect, test } from "bun:test";

test("a replaced method is not a wall clock", () => {
  const original = Bun.sleepSync;
  try {
    Bun["sleepSync"] = ms => ms * 2;
    expect(Bun.sleepSync(3)).toBe(6);
  } finally {
    Bun.sleepSync = original;
  }
});
