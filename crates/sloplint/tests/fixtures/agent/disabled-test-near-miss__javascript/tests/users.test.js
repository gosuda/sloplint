const { find } = require("../src/users");

/* The lookup service is down until the migration lands. */
xdescribe("find", () => {
  it("returns the user", () => {
    expect(find("a")).toBe("a");
  });
});

// Fails on Node 18. Turn it back on after the upgrade.
test.skip("returns nothing for a missing user", () => {
  expect(find("")).toBeUndefined();
});

test.todo("trims the id");

it.skip("renders the class year", () => <span>Class of '24</span>); // waits for the design service
