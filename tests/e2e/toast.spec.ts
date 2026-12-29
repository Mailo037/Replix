import { expect, test } from "@playwright/test";
import { calls, mockTauri } from "./tauri";

test("the corner window only opens with content and closes even without animations", async ({ page }) => {
  await mockTauri(page);
  await page.clock.install();
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/#toast");
  await expect(page.locator(".stage")).toBeAttached();
  // The note the window was made for is sent once the page says it listens.
  await expect.poll(async () => (await calls(page, "toast_loaded")).length).toBe(1);
  const note = { title: "Saved", detail: "Clip", position: "topLeft", theme: "plum", accent: "#c5f26b", scale: 1 };
  await page.evaluate((note) => window.__emit("toast", { ...note, title: "" }), note);
  const visibility = async () => (await calls(page, "set_toast_visible")).map((call) => call.args.visible);
  expect(await visibility()).toEqual([]);
  await page.evaluate((note) => window.__emit("toast", note), note);
  const button = page.getByRole("button");
  await expect(button).toBeVisible();
  expect(await visibility()).toEqual([true]);
  await button.hover();
  await page.clock.fastForward(4100);
  expect(await visibility()).toEqual([true]);
  await page.mouse.move(0, 0);
  await page.clock.fastForward(4100);
  await expect(button).toBeHidden();
  expect(await visibility()).toEqual([true, false]);
  await page.evaluate((note) => window.__emit("toast", note), note);
  await button.click();
  await expect(button).toBeHidden();
  expect(await visibility()).toEqual([true, false, true, false]);
});
