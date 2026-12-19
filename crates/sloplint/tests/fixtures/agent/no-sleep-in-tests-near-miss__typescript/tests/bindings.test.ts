import { expect, test } from "bun:test";
import { clock } from "./manual";

test("typed var declarations without values still shadow the runtime", () => {
  var Bun: typeof clock;
  var Bun = clock;
  var Bun: typeof clock;
  expect(Bun.sleepSync(2)).toBe(4);
  expect(Bun[`sleep${"Sync"}` as const](3)).toBe(6);
});
