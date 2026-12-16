import { expect, test } from "bun:test";
import { clock as Bun } from "./manual";
import { sleepSync as wait } from "bun";

test("only runtime imports identify a blocking sleep", () => {
  const read = (wait: (ms: number) => number) => () => wait(2);
  expect(read(Bun.sleepSync)()).toBe(4);
  expect(Bun.sleepSync(2)).toBe(4);
  wait(-0 as number);
});
