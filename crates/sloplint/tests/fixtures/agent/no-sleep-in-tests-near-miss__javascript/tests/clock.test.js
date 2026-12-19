import { expect, test } from "bun:test";

const clock = { sleepSync: ms => ms + 1 };

test("captured parameters and destructured locals belong to the fake", () => {
  function capture({ runtime: Bun }) {
    return () => Bun?.sleepSync?.(3);
  }
  expect(capture({ runtime: clock })()).toBe(4);
  for (const Bun of [clock]) expect(Bun["sleepSync"](4)).toBe(5);
  try {
    throw clock;
  } catch (Bun) {
    expect(Bun.sleepSync(2)).toBe(3);
  }
});

test("the var binding is hoisted out of a nested block", () => {
  const wait = () => Bun.sleepSync(2);
  if (clock) {
    var Bun = clock;
  }
  expect(wait()).toBe(3);
});

test("a captured mutable alias can be reassigned", () => {
  let timer = Bun;
  const wait = () => timer.sleepSync(3);
  timer = clock;
  expect(wait()).toBe(4);
});

test("only whole positive milliseconds block", async () => {
  Bun.sleepSync(0);
  Bun.sleepSync(-0x0);
  Bun.sleepSync(.75);
  expect(() => Bun.sleepSync(-1)).toThrow();
  await Bun.sleep(1);
  const sleepSync = clock.sleepSync;
  expect(sleepSync(2)).toBe(3);
});
