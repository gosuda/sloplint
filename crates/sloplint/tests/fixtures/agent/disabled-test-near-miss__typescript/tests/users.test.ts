import { describe, expect, it, test } from "vitest";
import { find } from "../src/users";

describe("find", () => {
  // The lookup service is down until the migration lands.
  it.skip("returns nothing for a missing user", () => {
    expect(find("")).toBeUndefined();
  });

  it.skip("trims the id", () => { // waits for the new parser
    expect(find(" a ")).toBe("a");
  });

  it.todo("rejects an empty id");

  it.skip("skipped, the lookup service is not deployed", () => {});

  it.skip(
    "skipped, the report service is not deployed",
    () => {},
  );
});

test("wide layout", ({ browserName }) => {
  test.skip(browserName === "firefox", "Firefox has no wide layout");
  expect(find("a")).toBe("a");
});

test("narrow layout", () => {
  test.skip("the narrow layout is not built yet");
  expect(find("a")).toBe("a");
});

test("remote lookup", () => {
  if (!process.env.LOOKUP_URL) {
    test.skip();
  }
  expect(find("a")).toBe("a");
});

test.skip(({ browserName }) => browserName === "webkit", "WebKit has no lookup");

it.skip(
  // waits for the report service deployment
  "renders the report",
  () => {
    expect(find("a")).toBe("a");
  },
);

it.skip("uses a documented timeout", () => {
  expect(find("a")).toBe("a");
}, 1000); // waits for the audit service

it.skip("uses a documented timeout comment", () => {
  expect(find("a")).toBe("a");
}, 1000 /* waits for the audit service */);

it.skip("returns a digit-prefixed glob", () => { return '2024/*.json'; }); // waits for the audit service
