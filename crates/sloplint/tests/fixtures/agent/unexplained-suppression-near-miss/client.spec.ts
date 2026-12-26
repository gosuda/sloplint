import { parse } from "./client";

it("rejects a number", () => {
  // @ts-expect-error
  expect(() => parse(1)).toThrow();
});
