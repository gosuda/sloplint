/** @jsxRuntime classic */
/** @jsx element */
import { expect, test } from "bun:test";

const element = (tag: string, props: null, child: string) => ({ tag, props, child });

test("wait for the view", () => {
  Bun.sleepSync(1);
  const view = <span>{(Bun?.["sleepSync"]?.(1 satisfies number), "ready")}</span>;
  expect(view.child).toBe("ready");
});
