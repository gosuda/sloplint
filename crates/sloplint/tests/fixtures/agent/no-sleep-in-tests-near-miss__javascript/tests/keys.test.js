import { expect, test } from "bun:test";

const clock = { sleepSync: ms => ms + 1 };

test("mutable, captured or local pieces do not name the runtime method", async () => {
  let suffix = "Sync";
  const wait = () => Bun["sleep" + suffix](1);
  suffix = "";
  await wait();
  const capture = suffix => () => Bun[`sleep${suffix}`](1);
  await capture("")();
  const local = Bun => Bun["sleep" + "Sync"](2);
  expect(local(clock)).toBe(3);
  Bun["sleep" + "Sync"](0);
});
