import { describe, expect, it } from "vitest";
import { placePopover } from "./popover-placement";

const viewport = { width: 1000, height: 800 };
const size = { width: 200, height: 40 };

describe("placePopover", () => {
  it("sits above the selection and points down at it", () => {
    const position = placePopover({ left: 400, top: 300, right: 500, bottom: 320 }, size, viewport);
    expect(position.placement).toBe("above");
    expect(position.left).toBe(350);
    expect(position.top).toBe(252);
    expect(position.arrowX).toBe(100);
  });

  it("flips below when there is no room above", () => {
    const position = placePopover({ left: 400, top: 20, right: 500, bottom: 40 }, size, viewport);
    expect(position.placement).toBe("below");
    expect(position.top).toBe(48);
    expect(position.arrowX).toBe(100);
  });

  it("clamps to the viewport and keeps the arrow on the selection", () => {
    const position = placePopover({ left: 940, top: 300, right: 990, bottom: 320 }, size, viewport);
    expect(position.left).toBe(792);
    expect(position.arrowX).toBe(173);
  });

  it("clamps horizontally on the left edge with the arrow inside the body", () => {
    const position = placePopover({ left: 10, top: 300, right: 60, bottom: 320 }, size, viewport);
    expect(position.left).toBe(8);
    expect(position.arrowX).toBe(35 - 8);
  });

  it("stays inside the viewport when neither side has room", () => {
    const shortViewport = { width: 1000, height: 120 };
    const position = placePopover(
      { left: 400, top: 50, right: 500, bottom: 70 },
      { width: 200, height: 60 },
      shortViewport,
    );
    expect(position.top).toBeGreaterThanOrEqual(8);
    expect(position.top + 60).toBeLessThanOrEqual(112);
  });
});
