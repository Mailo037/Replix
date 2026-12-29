import { expect, test } from "@playwright/test";
import { calls, fixture, items, mockTauri } from "./tauri";

test("the clips filter excludes screenshots and sessions", async ({ page }) => {
  await mockTauri(page, fixture({ items: [items[0], { ...items[1], kind: "screenshot" }, { ...items[2], kind: "session" }] }));
  await page.goto("/");
  const nav = page.getByRole("navigation");
  await nav.getByRole("button", { name: /Clips\s*1/ }).click();
  await expect(page.getByRole("button", { name: "Open Last-lap overtake" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Open Triple|Open Drift/ })).toHaveCount(0);
  await nav.getByRole("button", { name: /Library\s*3/ }).click();
  await expect(page.getByRole("button", { name: "Open Drift into the tunnel" })).toBeVisible();
});

test("clearing an empty search returns focus to the search box", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  const search = page.getByRole("searchbox");
  await search.fill("missing-title");
  await page.locator(".empty").getByRole("button", { name: "Clear search" }).click();
  await expect(search).toHaveValue("");
  await expect(search).toBeFocused();
});

test("settings navigation moves keyboard focus and returns to the library", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const nav = page.getByRole("navigation", { name: "Settings" });
  const hotkeys = nav.getByRole("button", { name: "Hotkeys" });
  await hotkeys.click();
  const heading = page.getByRole("heading", { name: "Hotkeys" });
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport();
  await expect(hotkeys).toHaveAttribute("aria-current", "page");
  // The two bars stand in front of the open page and of no other.
  await expect(hotkeys.locator(".bars.on")).toHaveCount(1);
  await expect(nav.locator(".bars.on")).toHaveCount(1);
  await nav.getByRole("button", { name: "Library" }).click();
  await expect(page.getByRole("searchbox")).toBeVisible();
});

test("compact navigation keeps filters accessible and remembers the layout", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  const nav = page.getByRole("navigation");
  const games = nav.getByRole("button", { name: "Games" });
  await games.click();
  await expect(nav.getByRole("button", { name: /Hollow Peak/ })).toHaveCount(0);
  await games.click();
  await expect(nav.getByRole("button", { name: /Hollow Peak/ })).toBeVisible();
  // A shut group that holds the open page carries its bars.
  await nav.getByRole("button", { name: /Hollow Peak/ }).click();
  await expect(games.locator(".bars.on")).toHaveCount(0);
  await games.click();
  await expect(games.locator(".bars.on")).toHaveCount(1);
  await games.click();
  await nav.getByRole("button", { name: /Library/ }).click();

  await page.getByRole("button", { name: "Collapse sidebar" }).click();
  await expect(nav).toHaveCSS("width", "60px");
  await games.press("Enter");
  await expect(nav.getByRole("button", { name: /Neon Rally/ })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(games).toBeFocused();
  await games.click();
  await nav.getByRole("button", { name: /Hollow Peak/ }).click();
  await expect(page.getByRole("heading", { name: "Hollow Peak" })).toBeVisible();
  await nav.getByRole("button", { name: "Tags" }).click();
  await nav.getByRole("button", { name: /funny/ }).click();
  await expect(page.getByRole("heading", { name: "#funny" })).toBeVisible();

  await page.reload();
  await expect(nav).toHaveCSS("width", "60px");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(nav).toHaveCSS("width", "60px");
  await nav.getByRole("button", { name: "Hotkeys" }).click();
  await expect(page.getByRole("heading", { name: "Hotkeys" })).toBeFocused();
  await page.getByRole("button", { name: "Expand sidebar" }).click();
  await expect(nav).toHaveCSS("width", "220px");
});

test("the page holds on to its window only where something would be lost", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  const keeps = async () => (await calls(page, "keep_page")).at(-1)?.args.keep;
  await expect(page.getByRole("searchbox")).toBeVisible();
  await expect.poll(keeps).toBe(false);
  await page.getByRole("button", { name: "Open Last-lap overtake" }).click();
  await expect.poll(keeps).toBe(true);
  await page.getByRole("button", { name: "Back" }).first().click();
  await expect.poll(keeps).toBe(false);
});

test("coming back from a clip or the settings, the library is where it was left", async ({ page }) => {
  const now = Date.now();
  const many = Array.from({ length: 120 }, (_, i) => ({ ...items[0], id: `c${i}`, title: `Clip number ${i}`, created: now - i * 1000, path: `/x/${i}.mp4` }));
  await mockTauri(page, fixture({ items: many }));
  await page.goto("/");
  const body = page.locator(".library .body");
  await expect(page.getByRole("button", { name: "Open Clip number 0", exact: true })).toBeVisible();
  await body.evaluate((el) => (el.scrollTop = 1500));
  const settings = page.getByRole("button", { name: "Settings" });
  await settings.click();
  await expect(page.getByRole("heading", { name: "Recording" }).first()).toBeVisible();
  // Behind the settings it is out of reach, also for its keys.
  await expect(page.getByRole("searchbox")).toBeHidden();
  await page.keyboard.press("Control+a");
  await settings.click();
  await expect(page.getByRole("searchbox")).toBeVisible();
  await expect(page.getByText("selected")).toHaveCount(0);
  expect(await body.evaluate((el) => el.scrollTop)).toBe(1500);
  const open = page.getByRole("button", { name: /^Open Clip number/ });
  const inView = await open.evaluateAll((all) => all.findIndex((el) => el.getBoundingClientRect().top > 100));
  const title = await open.nth(inView).getAttribute("aria-label");
  await open.nth(inView).click();
  await page.getByRole("button", { name: "Back to clips" }).click();
  await expect(page.getByRole("button", { name: title!, exact: true })).toBeInViewport();
  expect(await body.evaluate((el) => el.scrollTop)).toBe(1500);
});
