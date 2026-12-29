import { expect, test } from "vitest";
import { takeOverOldKeys } from "./oldKeys";

function storage(entries: Record<string, string>) {
  const map = new Map(Object.entries(entries));
  const s = {
    get length() {
      return map.size;
    },
    key: (i: number) => [...map.keys()][i] ?? null,
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => void map.set(k, v),
    removeItem: (k: string) => void map.delete(k),
  };
  return { map, s: s as unknown as Storage };
}

test("what was kept under the old name moves over; what is there already stays", () => {
  const { map, s } = storage({ "replix.links": "a", "replix.sidebar.compact": "true", "moki.sidebar.compact": "false", other: "x" });
  takeOverOldKeys(s);
  expect(Object.fromEntries(map)).toEqual({ "moki.links": "a", "moki.sidebar.compact": "false", other: "x" });
});
