import { expect, test } from "bun:test";

test("keys assembled from immutable string pieces name the method", () => {
  const suffix = "Sync";
  const method = "sleep" + suffix;
  expect(Bun[method]).toBe(Bun.sleepSync);
  Bun["sleep" + "Sync"](1);
  Bun[method](1);
  Bun[`sleep${suffix}`](1);
  const { [method]: wait } = globalThis["B" + "un"];
  wait(1);
});
