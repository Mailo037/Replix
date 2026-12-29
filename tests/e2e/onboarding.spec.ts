import { expect, test } from "@playwright/test";
import { calls, fixture, mockTauri, settings } from "./tauri";

const lastSaved = async (page: import("@playwright/test").Page) => (await calls(page, "set_settings")).at(-1)?.args.settings;

test("the first start is one screen with everything set already", async ({ page }) => {
  await mockTauri(page, fixture({ settings: { ...settings, onboarded: false } }));
  await page.goto("/");

  const setup = page.getByRole("region", { name: "Set up Moki" });
  await expect(setup.getByRole("heading", { name: "Never miss the moment" })).toBeVisible();
  await expect(setup.locator("kbd")).toHaveText(["Alt", "C"]);
  // One click and it is done, without a choice made.
  await setup.getByRole("button", { name: "Open my library" }).click();
  await expect.poll(() => lastSaved(page)).toEqual({ ...settings, onboarded: true });
  await expect(setup).toHaveCount(0);
});

test("the choices of the first start are saved as they are made", async ({ page }) => {
  await mockTauri(page, fixture({ settings: { ...settings, onboarded: false } }));
  await page.goto("/");

  await page.getByRole("group", { name: "Record" }).getByRole("button", { name: "Whole screen" }).click();
  await expect.poll(() => lastSaved(page)).toMatchObject({ source: "screen" });
  await page.getByRole("switch", { name: "Record my voice" }).click();
  await expect.poll(() => lastSaved(page)).toMatchObject({ recordMic: false });
  // The band picks the clip length; its keys stay with it.
  await page.getByRole("slider", { name: "Clip length" }).press("ArrowRight");
  await expect.poll(() => lastSaved(page)).toMatchObject({ source: "screen", recordMic: false, bufferSeconds: 60, onboarded: false });
});

test("Enter finishes the first start", async ({ page }) => {
  await mockTauri(page, fixture({ settings: { ...settings, onboarded: false } }));
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Never miss the moment" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect.poll(() => lastSaved(page)).toMatchObject({ onboarded: true });
});
