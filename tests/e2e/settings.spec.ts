import { expect, test } from "@playwright/test";
import { calls, fixture, mockTauri } from "./tauri";

/** Opens the settings with the page claiming it can (or cannot) play HEVC. */
async function openSettings(page: import("@playwright/test").Page, hevcPlays: boolean, codecs: ("h264" | "hevc")[]) {
  await page.addInitScript((plays: boolean) => {
    const original = HTMLMediaElement.prototype.canPlayType;
    HTMLMediaElement.prototype.canPlayType = function (type: string) {
      if (type.includes("hvc1")) return plays ? "probably" : "";
      return original.call(this, type);
    };
  }, hevcPlays);
  await mockTauri(page, fixture({ codecs }));
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
}

test("offers HEVC where it can be recorded and played", async ({ page }) => {
  await openSettings(page, true, ["h264", "hevc"]);
  const format = page.getByRole("group", { name: "Video format" });
  await expect(format).toBeVisible();
  await format.getByRole("button", { name: "HEVC" }).click();
  await expect.poll(async () => (await calls(page, "set_settings")).at(-1)?.args.settings).toMatchObject({ codec: "hevc" });
  await expect(page.getByText("Exports are still H.264")).toBeVisible();
});

test("does not offer HEVC the editor could not play", async ({ page }) => {
  await openSettings(page, false, ["h264", "hevc"]);
  await expect(page.getByRole("heading", { name: "Recording" })).toBeVisible();
  await expect(page.getByRole("group", { name: "Video format" })).toHaveCount(0);
});

test("does not offer HEVC without an encoder for it", async ({ page }) => {
  await openSettings(page, true, ["h264"]);
  await expect(page.getByRole("heading", { name: "Recording" })).toBeVisible();
  await expect(page.getByRole("group", { name: "Video format" })).toHaveCount(0);
});

test("one app asks which app at once, and records it once picked", async ({ page }) => {
  await mockTauri(
    page,
    fixture({
      apps: [
        { exe: "Discord.exe", path: "C:/Apps/Discord.exe", name: "Discord", title: "#general" },
        { exe: "Spotify.exe", path: "C:/Apps/Spotify.exe", name: "Spotify", title: "Spotify" },
      ],
    }),
  );
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("group", { name: "Record" }).getByRole("button", { name: "One app" }).click();

  const list = page.getByRole("listbox", { name: "App to record" });
  await expect(list).toBeVisible();
  // Nothing changes until an app is picked.
  expect(await calls(page, "set_settings")).toHaveLength(0);
  // A window title that only repeats the name is left out.
  await expect(list.getByRole("option", { name: "Spotify" })).toHaveText("Spotify");
  await list.getByRole("option", { name: /Discord/ }).click();
  await expect.poll(async () => (await calls(page, "set_settings")).at(-1)?.args.settings).toMatchObject({ source: "app", appExe: "Discord.exe" });
  await expect(page.getByRole("button", { name: "App to record: Discord" })).toBeVisible();
});

test("turning the sound on plays it once", async ({ page }) => {
  await mockTauri(page, fixture({ settings: { ...fixture().settings, saveSound: false } }));
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation").getByRole("button", { name: "General" }).click();
  await page.getByRole("switch", { name: "Sound" }).click();
  await expect.poll(async () => (await calls(page, "set_settings")).at(-1)?.args.settings).toMatchObject({ saveSound: true });
  await expect.poll(async () => (await calls(page, "preview_sound")).length).toBe(1);
});

test("the list follows the scrolling and jumps to a section", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mockTauri(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  const nav = page.getByRole("navigation", { name: "Settings" });
  const open = nav.locator('[aria-current="location"]');
  await expect(open).toHaveText("Recording");

  const body = page.locator(".set-page");
  const seen = new Set<string>();
  const end = await body.evaluate((el) => el.scrollHeight - el.clientHeight);
  for (let top = 0; top <= end + 40; top += 40) {
    await body.evaluate((el, y) => {
      el.scrollTop = y;
      return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    }, top);
    seen.add(await open.innerText());
  }
  // Every section gets its turn, in order, the short ones at the end too.
  expect([...seen]).toEqual(["Recording", "Microphone", "Track volume", "Games & apps", "Privacy", "Hotkeys", "Storage", "Appearance", "General"]);

  // Picking one brings its heading to the top.
  await nav.getByRole("button", { name: "Hotkeys" }).click();
  await expect(open).toHaveText("Hotkeys");
  await expect
    .poll(() => page.getByRole("heading", { name: "Hotkeys" }).evaluate((h) => Math.round(h.getBoundingClientRect().top - h.closest(".set-page")!.getBoundingClientRect().top)))
    .toBe(12);
  await expect(open).toHaveText("Hotkeys");

  // One that was picked stays marked, also where the page ends before it reaches the top.
  await nav.getByRole("button", { name: "Appearance" }).click();
  await expect(page.getByRole("heading", { name: "Appearance" })).toBeFocused();
  await expect(open).toHaveText("Appearance");
  await nav.getByRole("button", { name: "Recording" }).click();
  await expect.poll(() => body.evaluate((el) => el.scrollTop)).toBe(0);
  await expect(open).toHaveText("Recording");
});

test("nothing runs over the edge in a small or a wide window", async ({ page }) => {
  await mockTauri(page, fixture({ settings: { ...fixture().settings, source: "screen" } }));
  // German, whose words are longer.
  await page.addInitScript(() => {
    const internals = (window as any).__TAURI_INTERNALS__;
    const invoke = internals.invoke;
    internals.invoke = (cmd: string, args: unknown) => (cmd === "ui_language" ? Promise.resolve("de") : invoke(cmd, args));
  });
  await page.goto("/");
  await page.locator(".gear").click();
  const body = page.locator(".set-page");
  await expect(page.getByRole("heading", { name: "Einstellungen" })).toBeVisible();
  for (const [width, columns] of [[920, 1], [1280, 2], [1720, 2]]) {
    await page.setViewportSize({ width, height: 700 });
    await expect.poll(() => body.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
    const across = await body.locator(".set").first().evaluate((el) => getComputedStyle(el).gridTemplateColumns.split(" ").length);
    expect(across).toBe(columns);
    // Every choice ends at the edge of its row's words, also one that had to go below them.
    const off = await body.locator(".segmented").evaluateAll((all) =>
      all.map((el) => {
        const row = el.closest(".set-row")!;
        return Math.round(row.getBoundingClientRect().right - parseFloat(getComputedStyle(row).paddingRight) - el.getBoundingClientRect().right);
      }),
    );
    expect(off.filter((d) => d !== 0)).toEqual([]);
  }
});
