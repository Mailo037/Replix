import { expect, test, type Page } from "@playwright/test";
import { calls, fixture, mockTauri, settings } from "./tauri";

// The recording menu in the title bar: what to record is a list of three, and screens and apps
// show their choices in a submenu beside it.

async function openMenu(page: Page) {
  await page.goto("/");
  await page.getByRole("button", { name: /^Recording: / }).click();
}

const lastSettings = async (page: Page) => (await calls(page, "set_settings")).at(-1)?.args.settings;

test("a display is picked from the submenu, each shown with a picture", async ({ page }) => {
  await mockTauri(
    page,
    fixture({
      monitors: [
        { index: 0, width: 2560, height: 1440, primary: true },
        { index: 1, width: 1920, height: 1080, primary: false },
      ],
    }),
  );
  await openMenu(page);
  await page.getByRole("button", { name: /Whole screen/ }).click();

  const menu = page.getByRole("menu", { name: "Whole screen" });
  await expect(menu.getByRole("menuitemradio")).toHaveCount(2);
  await expect(menu.locator("img")).toHaveCount(2);
  expect((await calls(page, "monitor_preview")).map((c) => c.args.index).sort()).toEqual([0, 1]);

  await menu.getByRole("menuitemradio", { name: /Display 2/ }).click();
  await expect.poll(() => lastSettings(page)).toMatchObject({ source: "screen", monitor: 1 });
  await expect(menu).toHaveCount(0);
  await expect(page.getByRole("button", { name: /Whole screen/ })).toContainText("Display 2");
});

test("an app is picked from the submenu", async ({ page }) => {
  await mockTauri(
    page,
    fixture({
      apps: [
        { exe: "Discord.exe", path: "C:/Apps/Discord.exe", name: "Discord", title: "#general" },
        { exe: "Spotify.exe", path: "C:/Apps/Spotify.exe", name: "Spotify", title: "Spotify" },
      ],
    }),
  );
  await openMenu(page);
  await page.getByRole("button", { name: /One app/ }).click();

  const menu = page.getByRole("menu", { name: "One app" });
  await expect(menu.getByRole("menuitemradio")).toHaveCount(2);
  // A window title that only repeats the app's name is not shown twice.
  await expect(menu.getByRole("menuitemradio", { name: "Spotify" })).toHaveText("Spotify");

  await menu.getByRole("menuitemradio", { name: /Discord/ }).click();
  await expect.poll(() => lastSettings(page)).toMatchObject({ source: "app", appExe: "Discord.exe" });
  await expect(page.getByRole("button", { name: /One app/ })).toContainText("Discord");
});

test("long window titles are cut, and the list never scrolls sideways", async ({ page }) => {
  const title = "A window title that goes on and on, far past the edge of any menu there is";
  await mockTauri(
    page,
    fixture({ apps: Array.from({ length: 14 }, (_, i) => ({ exe: `app${i}.exe`, path: `C:/Apps/app${i}.exe`, name: `App ${i}`, title })) }),
  );
  await openMenu(page);
  await page.getByRole("button", { name: /One app/ }).click();
  const menu = page.getByRole("menu", { name: "One app" });
  await expect(menu.getByRole("menuitemradio")).toHaveCount(14);
  const list = menu.locator(".app-list");
  for (const box of [menu, list]) expect(await box.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  await list.hover();
  await page.mouse.wheel(200, 0);
  expect(await list.evaluate((el) => el.scrollLeft)).toBe(0);
});

test("the app picked before is marked, whatever the case of its name", async ({ page }) => {
  await mockTauri(
    page,
    fixture({
      settings: { ...settings, source: "app", appExe: "discord.exe" },
      apps: [{ exe: "Discord.exe", path: "C:/Apps/Discord.exe", name: "Discord", title: "#general" }],
    }),
  );
  await openMenu(page);
  await page.getByRole("button", { name: /One app/ }).click();
  await expect(page.getByRole("menuitemradio", { name: /Discord/ })).toHaveAttribute("aria-checked", "true");
});

test("the submenus work from the keyboard", async ({ page }) => {
  await mockTauri(page);
  await openMenu(page);
  const row = page.getByRole("button", { name: /Whole screen/ });
  await row.focus();
  // The submenu opens to the right of its row.
  await page.keyboard.press("ArrowRight");
  const item = page.getByRole("menu", { name: "Whole screen" }).getByRole("menuitemradio").first();
  await expect(item).toBeFocused();

  // Escape closes the submenu first and goes back to its row, then the menu.
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(row).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(row).toHaveCount(0);
});

test("games are picked straight from the list", async ({ page }) => {
  await mockTauri(page, fixture({ settings: { ...settings, source: "screen" } }));
  await openMenu(page);
  await page.getByRole("dialog", { name: "Recording" }).getByRole("button", { name: /Games/ }).click();
  await expect.poll(() => lastSettings(page)).toMatchObject({ source: "game" });
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("the band shows what is really being kept", async ({ page }) => {
  await mockTauri(page);
  await openMenu(page);
  const menu = page.getByRole("dialog", { name: "Recording" });
  const band = menu.locator(".band");
  const tall = band.locator(".tall");
  const say = (state: string, clipSeconds: number | null) =>
    page.evaluate((status) => window.__emit("status", { target: null, sessionSince: null, encoder: null, error: null, ...status }), { state, clipSeconds });

  // Nothing runs yet: what a clip would hold is only outlined.
  await expect(band).toHaveClass(/soon/);
  const half = await tall.count();
  await menu.getByRole("button", { name: "1 min" }).click();
  await expect.poll(() => tall.count()).toBeGreaterThan(half);

  // What is being recorded has a length of its own, and the words say the same.
  await say("recording", 15);
  await expect(band).toHaveClass(/now/);
  await expect(menu).toContainText("Keeping the last 15 s");
  expect(await tall.count()).toBeLessThan(half);

  // A length no button offers is not written on the band while the sentence says it.
  await say("recording", 600);
  await expect(menu).toContainText("Keeping the last 10 min");
  await expect(band).not.toContainText("min");

  await say("off", null);
  await expect(menu).toContainText("Turn recording on to keep clips");
  await expect(tall).toHaveCount(0);
});

test("the clip length is picked on the band", async ({ page }) => {
  await mockTauri(page);
  await openMenu(page);
  const menu = page.getByRole("dialog", { name: "Recording" });
  const band = menu.getByRole("slider", { name: "Clip length" });
  const tall = band.locator(".tall");
  await expect(band).toHaveAttribute("aria-valuetext", "30 s");
  // Come in, so the bars are where they are going to stay.
  await menu.evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
  const box = (await band.boundingBox())!;
  const at = (bar: number) => ({ x: bar * 8 + 2, y: box.height / 2 });

  // A click on a bar keeps as much as reaches there: 1 min is 15 of the 34 bars.
  await band.click({ position: at(19) });
  await expect.poll(() => lastSettings(page)).toMatchObject({ bufferSeconds: 60 });
  await expect(tall).toHaveCount(15);
  await expect(menu.getByRole("button", { name: "1 min" })).toHaveAttribute("aria-pressed", "true");

  // A drag shows every length on the way and saves the last one, once.
  const saved = (await calls(page, "set_settings")).length;
  await page.mouse.move(box.x + at(19).x, box.y + 15);
  await page.mouse.down();
  await page.mouse.move(box.x + at(13).x, box.y + 15, { steps: 3 });
  await expect(band).toHaveAttribute("aria-valuetext", "2 min");
  await expect(menu).toContainText("Clip length: 2 min");
  await page.mouse.move(box.x - 20, box.y + 15, { steps: 3 });
  await expect(tall).toHaveCount(34);
  expect(await calls(page, "set_settings")).toHaveLength(saved);
  await page.mouse.up();
  await expect.poll(() => lastSettings(page)).toMatchObject({ bufferSeconds: 600 });
  expect(await calls(page, "set_settings")).toHaveLength(saved + 1);

  await band.press("Home");
  await expect.poll(() => lastSettings(page)).toMatchObject({ bufferSeconds: 15 });
  await band.press("ArrowRight");
  await expect.poll(() => lastSettings(page)).toMatchObject({ bufferSeconds: 30 });
});

test("a game with a clip length of its own gets the picked one", async ({ page }) => {
  const own = { exe: "rally.exe", name: "Neon Rally", ignore: false, bufferSeconds: 15, fps: null, quality: null, recordMic: null };
  await mockTauri(page, fixture({ settings: { ...settings, profiles: [own] } }));
  await openMenu(page);
  await page.evaluate(() =>
    window.__emit("status", { state: "recording", target: "Neon Rally", sessionSince: null, encoder: null, error: null, clipSeconds: 15 }),
  );
  const band = page.getByRole("slider", { name: "Clip length" });
  await expect(band).toHaveAttribute("aria-valuetext", "15 s");
  await band.press("End");
  await expect.poll(() => lastSettings(page)).toMatchObject({ bufferSeconds: 30, profiles: [{ exe: "rally.exe", bufferSeconds: 600 }] });
});

test("a long microphone name fits its select, and the list shows it whole", async ({ page }) => {
  const long = "Headset Microphone (Oculus Virtual Audio Device)";
  await mockTauri(
    page,
    fixture({
      settings: { ...settings, micDevice: "oculus" },
      mics: [
        { id: "usb", name: "USB Headset", default: true },
        { id: "oculus", name: long, default: false },
      ],
    }),
  );
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation").getByRole("button", { name: "Audio" }).click();
  const select = page.getByRole("button", { name: `Microphone: ${long}` });
  await expect(select).toBeVisible();
  const cut = await select.locator(".current").evaluate((el) => el.scrollWidth > el.clientWidth + 1);
  expect(cut).toBe(false);

  await select.click();
  const option = page.getByRole("option", { name: long });
  await expect(option).toBeVisible();
  // The list stays within the window, under the right edge of its button.
  const [list, button] = [await page.getByRole("listbox", { name: "Microphone" }).boundingBox(), await select.boundingBox()];
  expect(list && button && Math.abs(list.x + list.width - (button.x + button.width))).toBeLessThan(2);
});
