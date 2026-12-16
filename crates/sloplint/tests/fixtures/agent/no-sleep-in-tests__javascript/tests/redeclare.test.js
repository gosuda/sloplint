import { expect, test } from "bun:test";
import runtime from "bun";

test("a var redeclaration without a value keeps the alias", () => {
  var pause;
  var pause = Bun.sleepSync;
  var pause;
  expect(pause).toBe(runtime.sleepSync);
  pause(1);
  var timer = runtime;
  var timer;
  timer.sleepSync(1);
});
