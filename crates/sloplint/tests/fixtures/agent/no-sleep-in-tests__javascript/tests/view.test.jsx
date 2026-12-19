/** @jsxRuntime classic */
/** @jsx element */
import { expect, test } from "bun:test";

const element = (tag, props, child) => ({ tag, props, child });

test("the view waits for the runtime", () => {
  const view = <span>{(globalThis.Bun[`sleepSync`](1), "ready")}</span>;
  expect(view.child).toBe("ready");
});
