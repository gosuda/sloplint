import { expect, test } from "bun:test";

const clock = { sleepSync: ms => ms + 1 };

test("the method belongs to a named class expression", () => {
  const Manual = class Bun {
    static sleepSync = clock.sleepSync;
    static tick() { return Bun.sleepSync(1); }
  };
  expect(Manual.tick()).toBe(2);
});

test("a local loader does not identify a runtime import", () => {
  const read = require => require("bun").sleepSync(1);
  expect(read(() => clock)).toBe(2);
  const { Bun = clock } = {};
  expect(Bun.sleepSync(3)).toBe(4);
});

test("a changing key can select a nonblocking method", async () => {
  let method = "sleepSync";
  const wait = () => Bun[method](1);
  method = "sleep";
  await wait();
  expect(Bun[method]).toBe(Bun.sleep);
});
