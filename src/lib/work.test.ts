import { expect, test } from "vitest";
import { work } from "./work.svelte";

test("the page is busy until its last task ends, also one that fails", async () => {
  let finish = () => {};
  let fail = (_: Error) => {};
  const first = work.during(new Promise<void>((resolve) => (finish = resolve)));
  const second = work.during(new Promise<void>((_, reject) => (fail = reject)));
  expect(work.busy).toBe(true);
  finish();
  await first;
  expect(work.busy).toBe(true);
  fail(new Error("no"));
  await expect(second).rejects.toThrow("no");
  expect(work.busy).toBe(false);
});

test("a hotkey being picked keeps the page", () => {
  work.hotkeysPaused = true;
  expect(work.busy).toBe(true);
  work.hotkeysPaused = false;
  expect(work.busy).toBe(false);
});
