import { expect, test } from "bun:test";
import runtime, { sleepSync as pause } from "bun";

test("a local clock does not hide the runtime in another block", () => {
  {
    const Bun = { sleepSync: ms => ms };
    expect(Bun.sleepSync(2)).toBe(2);
  }
  Bun.sleepSync(1);
  Bun?.["sleepSync"]?.(0x1);
  (runtime.sleepSync)(+1);
  pause(1e0);
});

test("a captured sleep keeps its original receiver", () => {
  const { sleepSync } = Bun;
  const wait = Bun => {
    expect(Bun.sleepSync(3)).toBe(6);
    sleepSync(1);
  };
  wait({ sleepSync: ms => ms * 2 });
});
