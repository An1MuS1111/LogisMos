import { expect, test } from "vitest";
import { safeNext } from "./next";

const next = (value?: string) => safeNext(value, "https://hermes.example.com");

test("keeps paths on this site", () => {
  expect(next("/catalog?table=a#rows")).toBe("/catalog?table=a#rows");
});

test("never leaves this site", () => {
  for (const bad of [
    undefined,
    "",
    "catalog",
    "https://evil.example",
    "//evil.example",
    "/\\evil.example",
    "/\t/evil.example",
    "javascript:alert(1)",
  ]) {
    expect(next(bad), String(bad)).toBe("/");
  }
});
