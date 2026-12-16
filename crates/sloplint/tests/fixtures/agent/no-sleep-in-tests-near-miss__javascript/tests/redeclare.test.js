import { expect, test } from "bun:test";
import runtime from "bun";

const clock = { sleepSync: ms => ms + 1 };

test("a var declaration without a value still shadows the runtime", () => {
  var Bun;
  expect(() => Bun.sleepSync(1)).toThrow(TypeError);
});

test("a second initializer or a loop binding can select the fake", () => {
  var timer = runtime;
  const wait = () => timer.sleepSync(2);
  var timer = clock;
  expect(wait()).toBe(3);
  var pause = runtime.sleepSync;
  for (var pause of [clock.sleepSync]) {}
  expect(pause(2)).toBe(3);
});
