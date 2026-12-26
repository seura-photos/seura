import { describe, expect, it } from "vitest";
import { gridLayout } from "./gridLayout";

describe("gridLayout (BRW-3, #73)", () => {
  it("keeps cells at the slider's size, and spreads what's left between them", () => {
    // 952 inside the margins: five 160 px cells with 12 px
    // gaps (848) fit, and the 104 left over widens the four gaps by 26 each.
    expect(gridLayout(952, 160)).toEqual({ columns: 5, cell: 160, columnGap: 38 });
  });

  it("changes the size with every move of the slider", () => {
    expect(gridLayout(952, 161).cell).toBe(161);
    expect(gridLayout(952, 168).cell).toBe(168);
  });

  it("gives a wider window more columns, not bigger cells", () => {
    const narrow = gridLayout(952, 160);
    const wide = gridLayout(1352, 160);
    expect(wide.cell).toBe(narrow.cell);
    expect(wide.columns).toBeGreaterThan(narrow.columns);
  });

  it("lines every row up with both edges", () => {
    for (const width of [652, 952, 1285, 1872]) {
      const { columns, cell, columnGap } = gridLayout(width, 176);
      expect(columns * cell + (columns - 1) * columnGap).toBeCloseTo(width);
    }
  });

  it("shrinks a cell only when the window is narrower than one", () => {
    expect(gridLayout(152, 256)).toEqual({ columns: 1, cell: 152, columnGap: 12 });
  });
});
