import { total } from "./sync";

test("total counts the items", () => {
  console.log("DEBUG: total", total([1]));
  expect(total([1])).toBe(1);
});
