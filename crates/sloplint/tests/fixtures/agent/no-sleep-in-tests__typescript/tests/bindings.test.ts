import { expect, test } from "bun:test";

test("typed var redeclarations and constant keys keep the runtime method", () => {
  var pause: typeof Bun.sleepSync;
  var pause = Bun.sleepSync;
  expect(pause).toBe(Bun.sleepSync);
  pause(1);
  const suffix = "Sync" as const;
  Bun[`sleep${suffix}` as const](1);
});
