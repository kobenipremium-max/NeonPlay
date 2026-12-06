import { strict as assert } from "node:assert";
import { test } from "node:test";

const SETTINGS = "pb.settings";
const LITE = "pb.lite";
const previousMobile = {
  mobilePerfV2: true, sensVer: 2, neonUiV1: true, neonUiV100: true,
  renderScale: "100", normalMap: true, specularMap: true, sensitivity: .63,
};

test("mobile upgrades the standard preset, with opt-out and custom settings preserved", async (t) => {
  const prior = new Map(["window", "navigator", "location", "localStorage"]
    .map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]));
  t.after(() => {
    for (const [name, descriptor] of prior) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor);
      else Reflect.deleteProperty(globalThis, name);
    }
  });
  async function boot(label: string, mobile: boolean, seed: Record<string, string> = {}, query = "") {
    const values = new Map(Object.entries(seed));
    const globals = {
      window: { matchMedia: () => ({ matches: mobile }) },
      navigator: { userAgent: mobile ? "Android Mobile" : "Desktop", maxTouchPoints: mobile ? 5 : 0 },
      location: { search: query },
      localStorage: {
        getItem: (key: string) => values.get(key) ?? null,
        setItem: (key: string, value: string) => { values.set(key, value); },
      },
    };
    for (const [name, value] of Object.entries(globals)) {
      Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
    }
    const settings = await import(new URL(`./settings.ts?${label}`, import.meta.url).href) as typeof import("./settings.ts");
    return { settings, values };
  }

  const fresh = await boot("fresh", true);
  assert.equal(fresh.settings.isLiteMode(), true);
  assert.equal(fresh.settings.getSettings().renderScale, "70");

  const upkeep = await boot("stock", true, { [SETTINGS]: JSON.stringify(previousMobile) });
  assert.equal(upkeep.settings.isLiteMode(), true);
  assert.equal(upkeep.settings.getSettings().sensitivity, .63);
  upkeep.settings.setLiteMode(false);
  assert.equal(upkeep.settings.getSettings().renderScale, "100");
  assert.equal(upkeep.values.get(LITE), "0");
  const reloaded = await boot("opt-out", true, Object.fromEntries(upkeep.values));
  assert.equal(reloaded.settings.isLiteMode(), false);

  const custom = await boot("custom", true, { [SETTINGS]: JSON.stringify({ ...previousMobile, renderScale: "native" }) });
  assert.equal(custom.settings.isLiteMode(), false);
  assert.equal(custom.settings.getSettings().renderScale, "native");
  assert.equal(custom.settings.getSettings().sensitivity, .63);

  const urlOptOut = await boot("url-opt-out", true, {}, "?lite=0");
  assert.equal(urlOptOut.settings.getSettings().renderScale, "100");
  assert.equal(urlOptOut.values.get(LITE), "0");

  const desktop = await boot("desktop", false);
  assert.equal(desktop.settings.isLiteMode(), false);
  assert.equal(desktop.settings.getSettings().renderScale, "100");
});

test("supports 3 graphics presets: lite, standard, and hd", async (t) => {
  const prior = new Map(["window", "navigator", "location", "localStorage"]
    .map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]));
  t.after(() => {
    for (const [name, descriptor] of prior) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor);
      else Reflect.deleteProperty(globalThis, name);
    }
  });
  async function boot(label: string, mobile: boolean, seed: Record<string, string> = {}, query = "") {
    const values = new Map(Object.entries(seed));
    const globals = {
      window: { matchMedia: () => ({ matches: mobile }) },
      navigator: { userAgent: mobile ? "Android Mobile" : "Desktop", maxTouchPoints: mobile ? 5 : 0 },
      location: { search: query },
      localStorage: {
        getItem: (key: string) => values.get(key) ?? null,
        setItem: (key: string, value: string) => { values.set(key, value); },
      },
    };
    for (const [name, value] of Object.entries(globals)) {
      Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
    }
    const settings = await import(new URL(`./settings.ts?${label}`, import.meta.url).href) as typeof import("./settings.ts");
    return { settings, values };
  }

  const mob = await boot("presets-mob", true);
  assert.equal(mob.settings.getGraphicsPreset(), "lite");
  assert.equal(mob.settings.cycleGraphicsPreset(), "standard");
  assert.equal(mob.settings.getGraphicsPreset(), "standard");
  assert.equal(mob.settings.cycleGraphicsPreset(), "hd");
  assert.equal(mob.settings.getGraphicsPreset(), "hd");
  assert.equal(mob.settings.isHdMode(), true);
  assert.equal(mob.settings.isLiteMode(), false);
  const hd = mob.settings.getSettings();
  assert.equal(hd.renderScale, "native");
  assert.equal(hd.dynamicRes, false);
  assert.equal(hd.antialias, true);
  assert.equal(hd.lowTextures, false);
  assert.equal(hd.normalMap, true);
  assert.equal(hd.specularMap, true);
  assert.equal(hd.reflection, true);
  assert.equal(hd.rimLight, true);
  assert.equal(hd.ibl, true);
  assert.equal(hd.anisotropic, true);
  assert.equal(mob.settings.pixelRatioFor({ renderScale: "native" }, 3), 2.0);

  const persisted = await boot("presets-mob-reload", true, Object.fromEntries(mob.values));
  assert.equal(persisted.settings.getGraphicsPreset(), "hd");
  assert.equal(persisted.settings.isHdMode(), true);
  assert.equal(persisted.settings.cycleGraphicsPreset(), "lite");
  assert.equal(persisted.settings.getGraphicsPreset(), "lite");

  const desk = await boot("presets-desk", false);
  assert.equal(desk.settings.getGraphicsPreset(), "standard");
  assert.equal(desk.settings.pixelRatioFor({ renderScale: "native" }, 3), 3);
  desk.settings.setGraphicsPreset("hd");
  assert.equal(desk.settings.isHdMode(), true);
  assert.equal(desk.settings.getSettings().renderScale, "native");
});
