import { describe, expect, it } from "vitest";
import { mapRectToViewport, unionRects } from "./viewport-rect";

describe("mapRectToViewport", () => {
  it("adds the iframe offset for an unscaled iframe", () => {
    const mapped = mapRectToViewport(
      { left: 10, top: 20, right: 60, bottom: 40 },
      {
        frame: { left: 100, top: 50, right: 500, bottom: 450 },
        layoutWidth: 400,
        layoutHeight: 400,
        borderLeft: 0,
        borderTop: 0,
      },
    );
    expect(mapped).toEqual({ left: 110, top: 70, right: 160, bottom: 90 });
  });

  it("scales the rect for a transformed fixed-layout iframe", () => {
    const mapped = mapRectToViewport(
      { left: 200, top: 100, right: 400, bottom: 300 },
      {
        frame: { left: 50, top: 100, right: 650, bottom: 900 },
        layoutWidth: 1200,
        layoutHeight: 1600,
        borderLeft: 0,
        borderTop: 0,
      },
    );
    expect(mapped).toEqual({ left: 150, top: 150, right: 250, bottom: 250 });
  });

  it("offsets rects inside the iframe border", () => {
    const mapped = mapRectToViewport(
      { left: 0, top: 0, right: 100, bottom: 100 },
      {
        frame: { left: 10, top: 20, right: 310, bottom: 320 },
        layoutWidth: 300,
        layoutHeight: 300,
        borderLeft: 5,
        borderTop: 5,
      },
    );
    expect(mapped).toEqual({ left: 15, top: 25, right: 115, bottom: 125 });
  });
});

describe("unionRects", () => {
  it("covers every line rectangle", () => {
    expect(
      unionRects([
        { left: 10, top: 20, right: 110, bottom: 40 },
        { left: 10, top: 40, right: 60, bottom: 60 },
      ]),
    ).toEqual({ left: 10, top: 20, right: 110, bottom: 60 });
  });
});
