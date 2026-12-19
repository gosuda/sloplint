import { expect, test } from "bun:test";

test("the built-in loader and an immutable key name the same method", () => {
  const key = "sleepSync";
  const runtime = require("bun");
  const { ["sleepSync"]: wait } = runtime;
  runtime[key](0o1);
  wait(1);
  expect(runtime[key]).toBe(Bun.sleepSync);
});

test("default arguments cannot see var declarations in the body", () => {
  function tick(value = Bun.sleepSync(1)) {
    var Bun = { sleepSync: ms => ms };
    return [value, Bun.sleepSync(4)];
  }
  expect(tick()).toEqual([undefined, 4]);
});
