const { find } = require("../src/users");

xdescribe("find", () => {
  it("returns the user", () => {
    expect(find("a")).toBe("a");
  });
});

test.skip("returns nothing for a missing user", () => {
  expect(find("")).toBeUndefined();
});

xtest("trims the id", () => {
  expect(find(" a ")).toBe("a");
});

describe.skip("remove", function () {
  it("removes the user", function () {
    expect(find("a")).toBe("a");
  });
});

it.skip("keeps the id", () => expect(find("a")).toBe("a"));

it.skip("times out while waiting for the index", () => {
  expect(find("a")).toBe("a");
}, 1000);

function checkIndex() {
  expect(find("a")).toBe("a");
}

it.skip("reads the index through a named callback", checkIndex);
