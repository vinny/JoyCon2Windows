import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  Bluetooth,
  Coffee,
  ExternalLink,
  Gamepad2,
  Power,
  RefreshCw,
  Settings,
  Usb,
} from "lucide-react";
import { ControllerBay } from "./components/ControllerBay";
import { SettingsDrawer } from "./components/SettingsDrawer";
import {
  getAutostartEnabled,
  loadPreferences,
  savePreferences,
  setAutostartEnabled,
} from "./lib/store";
import type { AppStatus, ButtonLayout, TransportMode } from "./types";

const KOFI_URL = "https://ko-fi.com/J3J51IS0BE";

const INITIAL_STATUS: AppStatus = {
  left: { connected: false, battery_percent: null, is_charging: false, address: null },
  right: { connected: false, battery_percent: null, is_charging: false, address: null },
  layout: "xbox",
  transport_mode: "ble_native",
  nominal_hz: 70,
  deadzone_percent: 8,
  inactivity_minutes: 15,
  minimize_to_tray: true,
  vigem_installed: true,
  vigem_download_url: "https://github.com/nefarius/ViGEmBus/releases/latest",
  scanning: false,
  last_error: null,
};

export function App() {
  const [status, setStatus] = useState<AppStatus>(INITIAL_STATUS);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [autostart, setAutostart] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    const bootstrap = async () => {
      const [prefs, auto] = await Promise.all([loadPreferences(), getAutostartEnabled()]);
      setAutostart(auto);

      try {
        await invoke("set_button_layout", { layout: prefs.layout });
        await invoke("set_deadzone", { deadzonePercent: prefs.deadzone_percent });
        await invoke("set_inactivity_timeout", { minutes: prefs.inactivity_minutes });
        await invoke("set_minimize_to_tray", { enabled: prefs.minimize_to_tray });
        if (prefs.transport_mode !== "ble_native") {
          await invoke("set_transport_mode", { mode: prefs.transport_mode });
        }
        const initial = await invoke<AppStatus>("get_status");
        setStatus(initial);
      } catch {
        // Fallback when running Vite standalone outside Tauri
      }

      try {
        unlisten = await listen<AppStatus>("joycon-status-update", (event) => {
          setStatus(event.payload);
        });
      } catch {
        // Ignore outside Tauri runtime
      }
    };

    void bootstrap();
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handleScan = async () => {
    try {
      const updated = await invoke<AppStatus>("scan_and_connect");
      setStatus(updated);
    } catch (err) {
      setStatus((prev) => ({ ...prev, scanning: false, last_error: String(err) }));
    }
  };

  const handleLayoutChange = async (layout: ButtonLayout) => {
    try {
      const updated = await invoke<AppStatus>("set_button_layout", { layout });
      setStatus(updated);
      await savePreferences({ layout });
    } catch {
      setStatus((prev) => ({ ...prev, layout }));
    }
  };

  const handleDeadzoneChange = async (deadzone_percent: number) => {
    setStatus((prev) => ({ ...prev, deadzone_percent }));
    try {
      await invoke("set_deadzone", { deadzonePercent: deadzone_percent });
      await savePreferences({ deadzone_percent });
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleInactivityChange = async (inactivity_minutes: number) => {
    setStatus((prev) => ({ ...prev, inactivity_minutes }));
    try {
      await invoke("set_inactivity_timeout", { minutes: inactivity_minutes });
      await savePreferences({ inactivity_minutes });
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleMinimizeToTrayChange = async (minimize_to_tray: boolean) => {
    setStatus((prev) => ({ ...prev, minimize_to_tray }));
    try {
      await invoke("set_minimize_to_tray", { enabled: minimize_to_tray });
      await savePreferences({ minimize_to_tray });
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleTransportChange = async (transport_mode: TransportMode) => {
    try {
      const updated = await invoke<AppStatus>("set_transport_mode", { mode: transport_mode });
      setStatus(updated);
      await savePreferences({ transport_mode });
    } catch (err) {
      setStatus((prev) => ({ ...prev, last_error: String(err) }));
    }
  };

  const handleToggleAutostart = async (enabled: boolean) => {
    const result = await setAutostartEnabled(enabled);
    setAutostart(result);
  };

  const handleSleep = async () => {
    try {
      const updated = await invoke<AppStatus>("sleep_controllers");
      setStatus(updated);
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleRecheckVigem = async () => {
    try {
      const updated = await invoke<AppStatus>("recheck_vigem");
      setStatus(updated);
    } catch {
      // Ignore outside Tauri
    }
  };

  const anyConnected = status.left.connected || status.right.connected;
  const bothConnected = status.left.connected && status.right.connected;
  const TransportIcon = status.transport_mode === "ble_native" ? Bluetooth : Usb;

  return (
    <div className="flex h-full flex-col bg-[#111214] text-[#edeef0]">
      {/* Top hardware bar */}
      <header className="flex items-center justify-between border-b border-[#22252c] px-5 py-3.5">
        <div className="flex items-center gap-2.5">
          <Gamepad2 className="h-4.5 w-4.5 text-[#edeef0]" />
          <h1 className="font-display text-base font-semibold tracking-tight text-[#edeef0]">
            JoyCon2Windows
          </h1>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            className="inline-flex items-center gap-2 rounded-md border border-[#272b33] bg-[#17191d] px-2.5 py-1 font-mono-tech text-[11px] text-[#9298a4] transition-colors hover:border-[#343944] hover:text-[#edeef0]"
            title="Change transport mode"
          >
            <TransportIcon className="h-3.5 w-3.5 text-[#22d3ee]" />
            <span>
              {status.transport_mode === "ble_native" ? "BLE Native" : "WinUSB Direct"} · ~
              {status.nominal_hz} Hz
            </span>
          </button>

          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            className="rounded-md border border-[#272b33] bg-[#17191d] p-1.5 text-[#9298a4] transition-colors hover:border-[#343944] hover:text-[#edeef0]"
            aria-label="Open settings"
          >
            <Settings className="h-4 w-4" />
          </button>
        </div>
      </header>

      {/* Missing ViGEmBus driver warning */}
      {!status.vigem_installed && (
        <div className="flex items-center justify-between gap-3 border-b border-[#f59e0b]/30 bg-[#f59e0b]/10 px-5 py-2.5 text-xs text-[#fcd34d]">
          <div className="flex items-center gap-2">
            <AlertTriangle className="h-4 w-4 shrink-0 text-[#f59e0b]" />
            <span>
              ViGEmBus driver not detected. Install it to enable virtual Xbox 360 emulation.
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => void openUrl(status.vigem_download_url)}
              className="inline-flex items-center gap-1 rounded border border-[#f59e0b]/40 bg-[#f59e0b]/15 px-2.5 py-1 font-medium text-[#fef3c7] hover:bg-[#f59e0b]/25"
            >
              <span>Download</span>
              <ExternalLink className="h-3 w-3" />
            </button>
            <button
              type="button"
              onClick={() => void handleRecheckVigem()}
              className="rounded border border-[#f59e0b]/30 px-2 py-1 text-[#fde68a] hover:bg-[#f59e0b]/15"
            >
              Recheck
            </button>
          </div>
        </div>
      )}

      {/* Main controller dock */}
      <main className="flex flex-1 flex-col justify-center gap-4 px-5 py-5">
        <div className="flex items-stretch gap-3">
          <ControllerBay side="left" status={status.left} />

          {/* Central XInput bridge spine */}
          <div className="flex w-16 flex-col items-center justify-center gap-2 rounded-lg border border-[#22252c] bg-[#14161a] px-1 py-4">
            <div
              className={`h-2 w-2 rounded-full ${
                bothConnected
                  ? "bg-[#34d399]"
                  : anyConnected
                    ? "bg-[#f59e0b]"
                    : "bg-[#2f343f]"
              }`}
            />
            <span className="font-mono-tech text-[10px] font-medium tracking-wider text-[#6e7482]">
              XINPUT
            </span>
            <span className="font-mono-tech text-[10px] text-[#555b66]">360</span>
          </div>

          <ControllerBay side="right" status={status.right} />
        </div>

        {/* Scan button & status feedback */}
        <div className="flex items-center justify-between gap-4">
          <p className="min-h-[18px] truncate text-xs text-[#8e94a0]">
            {status.last_error ? (
              <span className="text-[#f59e0b]">{status.last_error}</span>
            ) : bothConnected ? (
              "Both Joy-Con 2 controllers merged into virtual Xbox 360 slot."
            ) : anyConnected ? (
              "One Joy-Con 2 active. Scan again to attach the second side."
            ) : (
              "Ready to scan for Joy-Con 2 (L) and (R) over BLE."
            )}
          </p>

          <button
            type="button"
            disabled={status.scanning}
            onClick={() => void handleScan()}
            className="inline-flex shrink-0 items-center gap-2 rounded-md border border-[#343944] bg-[#edeef0] px-4 py-2 text-xs font-semibold text-[#111214] transition-colors hover:bg-white disabled:cursor-not-allowed disabled:opacity-60"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${status.scanning ? "animate-spin" : ""}`} />
            <span>{status.scanning ? "Scanning..." : "Scan Controllers"}</span>
          </button>
        </div>
      </main>

      {/* Bottom quick-action bar */}
      <footer className="flex items-center justify-between border-t border-[#22252c] bg-[#14161a] px-5 py-3">
        {/* Physical segmented layout switch */}
        <div className="flex items-center gap-3">
          <span className="font-mono-tech text-[11px] uppercase tracking-wider text-[#6e7482]">
            Layout
          </span>
          <div className="inline-flex rounded-md border border-[#272b33] bg-[#111214] p-0.5">
            <button
              type="button"
              onClick={() => void handleLayoutChange("xbox")}
              className={`rounded px-3 py-1 text-xs font-medium transition-colors ${
                status.layout === "xbox"
                  ? "bg-[#242830] text-[#edeef0]"
                  : "text-[#767c89] hover:text-[#c7cbd4]"
              }`}
            >
              Xbox (A↔B, X↔Y)
            </button>
            <button
              type="button"
              onClick={() => void handleLayoutChange("nintendo")}
              className={`rounded px-3 py-1 text-xs font-medium transition-colors ${
                status.layout === "nintendo"
                  ? "bg-[#242830] text-[#edeef0]"
                  : "text-[#767c89] hover:text-[#c7cbd4]"
              }`}
            >
              Nintendo
            </button>
          </div>
        </div>

        {/* Support + Sleep controls */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void openUrl(KOFI_URL)}
            className="inline-flex items-center gap-1.5 rounded-md border border-[#272b33] bg-[#17191d] px-3 py-1.5 text-xs font-medium text-[#c7cbd4] transition-colors hover:border-[#fb7185]/60 hover:text-[#edeef0]"
            title="Support on Ko-fi"
          >
            <Coffee className="h-3.5 w-3.5 text-[#fb7185]" />
            <span>Support on Ko-fi</span>
          </button>

          <button
            type="button"
            disabled={!anyConnected}
            onClick={() => void handleSleep()}
            className="inline-flex items-center gap-1.5 rounded-md border border-[#272b33] bg-[#17191d] px-3 py-1.5 text-xs font-medium text-[#c7cbd4] transition-colors hover:border-[#343944] hover:text-[#edeef0] disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Power className="h-3.5 w-3.5" />
            <span>Sleep Controllers</span>
          </button>
        </div>
      </footer>

      <SettingsDrawer
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        status={status}
        autostart={autostart}
        onToggleAutostart={(next) => void handleToggleAutostart(next)}
        onToggleMinimizeToTray={(next) => void handleMinimizeToTrayChange(next)}
        onChangeTransport={(mode) => void handleTransportChange(mode)}
        onChangeDeadzone={(val) => void handleDeadzoneChange(val)}
        onChangeInactivity={(mins) => void handleInactivityChange(mins)}
      />
    </div>
  );
}

export default App;
