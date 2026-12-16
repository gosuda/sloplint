import { expect, test } from "bun:test";
import { clock } from "./manual";

test("hoisted methods and captured parameters use virtual time", () => {
  const run = () => Bun.sleepSync(2);
  function Bun() { return 5; }
  Bun.sleepSync = clock.sleepSync;
  expect(run()).toBe(4);
  expect(Bun()).toBe(5);
});

test("host lookalikes do not resolve to the global object", () => {
  const capture = (globalThis: { Bun: typeof clock }) =>
    () => globalThis.Bun.sleepSync(3);
  expect(capture({ Bun: clock })()).toBe(6);
  const host = { Bun: clock, sleepSync: clock.sleepSync };
  expect(host.Bun.sleepSync(1)).toBe(2);
  expect(host.sleepSync(2)).toBe(4);
});

test("the duration must be known to block", async () => {
  const zero: number = 0;
  Bun.sleepSync(zero);
  await Bun.sleep(1);
  expect(() => Bun.sleepSync((-2) as number)).toThrow();
});
