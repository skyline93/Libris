import { describe, expect, it } from "vitest";
import { canonicalTarget } from "./canonicalOrigin";

describe("canonicalTarget", () => {
  it("builds the canonical URL for an alternate origin", () => {
    expect(
      canonicalTarget(
        "https://reader.tailnet.ts.net:8443",
        "https://libris.example.com",
        "/library?sort=recent",
      ),
    ).toBe("https://libris.example.com/library?sort=recent");
  });

  it("keeps the browser on the canonical origin", () => {
    expect(
      canonicalTarget("https://libris.example.com", "https://libris.example.com/", "/books/1"),
    ).toBeNull();
    expect(
      canonicalTarget("https://libris.example.com", "https://libris.example.com:443", "/"),
    ).toBe(null);
  });

  it("does nothing without a configured origin", () => {
    expect(canonicalTarget("https://reader.example", null, "/library")).toBeNull();
    expect(canonicalTarget("https://reader.example", "", "/library")).toBeNull();
    expect(canonicalTarget("https://reader.example", "not a url", "/library")).toBeNull();
  });

  it("accepts a path without a leading slash", () => {
    expect(canonicalTarget("https://a.example", "https://b.example", "library")).toBe(
      "https://b.example/library",
    );
  });
});
