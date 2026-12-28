import { describe, expect, it, test } from "vitest";
import { find } from "../src/users";

describe("find", () => {
  it("returns the user", () => {
    expect(find("a")).toBe("a");
  });

  it.skip("returns nothing for a missing user", () => {
    expect(find("")).toBeUndefined();
  });

  xit("trims the id", () => {
    expect(find(" a ")).toBe("a");
  });
});

describe.skip("remove", () => {
  it("removes the user", () => {
    expect(find("a")).toBe("a");
  });
});

test.fixme("wide layout", () => {
  expect(find("a")).toBe("a");
});

it.skip("reads https://example.com/users", () => {
  expect(find("a")).toBe("a");
});

it.skip("times out while waiting for the index", () => {
  expect(find("a")).toBe("a");
}, 1000);

function checkUser(): void {
  expect(find("a")).toBe("a");
}

it.skip("returns the user through a named callback", checkUser);

it.skip("punctuation", () => expect(/[/*]/.test("a/b")).toBe(true));

const missingUserTitle = "uses a variable title";
it.skip(missingUserTitle, () => {
  expect(find("a")).toBe("a");
});

it.skip("documented before the next skip", () => expect(find("a")).toBe("a")); // waits for the audit service

it.skip("uses no reason after a documented skip", () => {
  expect(find("a")).toBe("a");
});

it.skip("uses a multiline timed callback", () => {
  // This assertion is not the reason for the skip.
  expect(find("a")).toBe("a");
}, 1000);

it.skip("returns a single-quoted URL", () => { return 'https://example.com/users'; });

it.skip("returns a multiline URL", () => `
  https://example.com/users`);

it.skip("returns a digit-prefixed path", () => { return '2024/users.json'; });

it.skip("returns a two-digit glob", () => { return '24.json'; });

it.skip("returns a documented two-digit file", () => { return '24.json'; }); // waits for the audit service
