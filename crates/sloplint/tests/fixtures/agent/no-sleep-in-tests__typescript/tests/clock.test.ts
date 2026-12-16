import { expect, test } from "bun:test";
import * as runtime from "bun";

class Clock {
  Bun = { sleepSync: (ms: number) => ms + 1 };

  tick(): number {
    Bun.sleepSync(1 as number);
    return this.Bun.sleepSync(2);
  }
}

test("an instance field is not a lexical shadow", () => {
  const ms: number = 0b1;
  const wait = runtime.sleepSync;
  wait(ms);
  (Bun as typeof runtime)?.sleepSync?.(1_0);
  expect(new Clock().tick()).toBe(3);
});
