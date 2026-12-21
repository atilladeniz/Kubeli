import { formatTimeAgo } from "../utils";

const ago = (time: string) => `${time} ago`;
const MINUTE = 60_000;

describe("formatTimeAgo", () => {
  it("wraps spans", () => {
    expect(formatTimeAgo(Date.now() - 5 * MINUTE, "just now", ago)).toBe("5m ago");
  });

  it("leaves 'just now' alone", () => {
    expect(formatTimeAgo(Date.now(), "just now", ago)).toBe("just now");
  });

  it("leaves dates alone", () => {
    expect(formatTimeAgo(Date.now() - 8 * 24 * 60 * MINUTE, "just now", ago)).not.toContain("ago");
  });
});
