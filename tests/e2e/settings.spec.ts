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
  const format = page.getByRole("button", { name: /^Video format:/ });
  await expect(format).toBeVisible();
  await expect(format).toHaveText("H.264 (default)");
  await format.click();
  await page.getByRole("option", { name: "HEVC" }).click();
  await expect.poll(async () => (await calls(page, "set_settings")).at(-1)?.args.settings).toMatchObject({ codec: "hevc" });
  await expect(page.getByText("Exports are still H.264")).toBeVisible();
});

test("does not offer HEVC the editor could not play", async ({ page }) => {
  await openSettings(page, false, ["h264", "hevc"]);
  await expect(page.getByRole("heading", { name: "Recording" })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Video format:/ })).toHaveCount(0);
});

test("does not offer HEVC without an encoder for it", async ({ page }) => {
  await openSettings(page, true, ["h264"]);
  await expect(page.getByRole("heading", { name: "Recording" })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Video format:/ })).toHaveCount(0);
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
  await page.getByRole("button", { name: "Record: Games (default)" }).click();
  await page.getByRole("option", { name: "One app" }).click();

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

test("the rail opens one section at a time", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const nav = page.getByRole("navigation", { name: "Settings" });
  const open = nav.locator('[aria-current="page"]');
  await expect(open).toHaveText("Recording");

  for (const [section, panels] of [
    ["Audio", ["Microphone", "Track volume"]],
    ["Games & apps", ["Games & apps", "Privacy"]],
    ["Hotkeys", ["Hotkeys"]],
    ["Storage", ["Storage"]],
    ["General", ["General", "Notifications", "Appearance"]],
    ["Recording", ["Recording", "Video"]],
  ] as const) {
    await nav.getByRole("button", { name: section }).click();
    await expect(open).toHaveText(section);
    await expect(page.locator(".panel h2")).toHaveText([...panels]);
    await expect(page.locator(".panel h2").first()).toBeFocused();
  }
});

test("nothing runs over the edge in a small or a wide window", async ({ page }) => {
  const own = { exe: "rally.exe", name: "Neon Rally", ignore: false, bufferSeconds: 60, fps: null, quality: null, recordMic: null };
  await mockTauri(page, fixture({ settings: { ...fixture().settings, source: "screen", profiles: [own] } }));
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
  const rail = page.getByRole("navigation").locator(".side-group button");
  for (let section = 0; section < 6; section++) {
    await rail.nth(section).click();
    await expect(page.locator(".panels")).toHaveCount(1);
    if (await page.locator(".head").count()) await page.locator(".head").first().click();
    for (const width of [920, 1280, 1920]) {
      await page.setViewportSize({ width, height: 700 });
      await expect.poll(() => body.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      // The panels stand below one another, and never grow past what the eye bridges.
      const boxes = await page.locator(".panel").evaluateAll((all) => all.map((el) => [el.getBoundingClientRect().left, el.clientWidth, el.scrollWidth]));
      expect(new Set(boxes.map((b) => b[0])).size).toBe(1);
      // They stand in the middle, one alone too.
      const middle = await page.locator(".panels").evaluate((el) => {
        const all = [...el.querySelectorAll(".panel")].map((p) => p.getBoundingClientRect());
        const page = el.getBoundingClientRect();
        return Math.min(...all.map((r) => r.left)) - page.left - (page.right - Math.max(...all.map((r) => r.right)));
      });
      expect(Math.abs(middle)).toBeLessThanOrEqual(1);
      for (const [, wide, content] of boxes) {
        expect(wide).toBeLessThanOrEqual(720);
        expect(content).toBeLessThanOrEqual(wide);
      }
      // Every choice ends at the edge of its row's words, also one that had to go below them.
      const off = await body.locator(".pick").evaluateAll((all) =>
        all.map((el) => {
          const row = el.closest(".set-row")!;
          return Math.round(row.getBoundingClientRect().right - parseFloat(getComputedStyle(row).paddingRight) - el.getBoundingClientRect().right);
        }),
      );
      expect(off.filter((d) => d !== 0)).toEqual([]);
      // Every choice is read whole on its button.
      const cut = await body.locator(".select .current").evaluateAll((all) => all.filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => el.textContent));
      expect(cut).toEqual([]);
    }
  }
});
