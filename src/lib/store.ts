import { load } from "@tauri-apps/plugin-store";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import type { PersistedPrefs } from "../types";

const STORE_FILE = "preferences.json";

const DEFAULT_PREFS: PersistedPrefs = {
  layout: "xbox",
  transport_mode: "ble_native",
  deadzone_percent: 8,
  inactivity_minutes: 15,
  minimize_to_tray: true,
  rumble_enabled: true,
  trusted_addresses: [],
};

export async function loadPreferences(): Promise<PersistedPrefs> {
  try {
    const store = await load(STORE_FILE);
    const saved = await store.get<Partial<PersistedPrefs>>("prefs");
    return { ...DEFAULT_PREFS, ...(saved ?? {}) };
  } catch {
    return DEFAULT_PREFS;
  }
}

export async function savePreferences(prefs: Partial<PersistedPrefs>): Promise<void> {
  try {
    const store = await load(STORE_FILE);
    const current = (await store.get<Partial<PersistedPrefs>>("prefs")) ?? {};
    await store.set("prefs", { ...DEFAULT_PREFS, ...current, ...prefs });
    await store.save();
  } catch {
    // Ignore store errors when running outside Tauri webview during preview
  }
}

export async function getAutostartEnabled(): Promise<boolean> {
  try {
    return await isEnabled();
  } catch {
    return false;
  }
}

export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  try {
    if (enabled) {
      await enable();
    } else {
      await disable();
    }
    return await isEnabled();
  } catch {
    return false;
  }
}
