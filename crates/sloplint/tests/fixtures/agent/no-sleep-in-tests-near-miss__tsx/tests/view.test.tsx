/** @jsxRuntime classic */
/** @jsx element */
import { expect, test } from "bun:test";

const element = (tag: string, props: null, child: number) => ({ tag, props, child });
const clock = { sleepSync: (ms: number) => 2 * ms };

function view({ Bun }: { Bun: typeof clock }) {
  const render = () => <span>{Bun?.["sleepSync"]?.(3)}</span>;
  return render();
}

test("a component prop is not the Bun runtime", async () => {
  await Bun.sleep(1);
  Bun["sleepSync"](+0);
  expect(view({ Bun: clock }).child).toBe(6);
});
