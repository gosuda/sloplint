import { expect, it } from "vitest";

it.skip("renders the user", () => <span>don't</span>); // waits for the user service

it.skip("renders the class year", () => <span>Class of '24</span>); // waits for the design service

expect(true).toBe(true);

it.skip("renders the fragment year", () => <>Class of '24</>); // waits for the design service
