import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  Bluetooth,
  Coffee,
  ExternalLink,
  Power,
  RefreshCw,
  Settings,
  ShieldCheck,
  Usb,
} from "lucide-react";
import appIcon from "./assets/app-icon.png";
import { SettingsDrawer } from "./components/SettingsDrawer";
import { SwitchGripDock } from "./components/SwitchGripDock";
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
  rumble_enabled: true,
  vigem_installed: true,
  vigem_download_url: "https://github.com/nefarius/ViGEmBus/releases/latest",
  scanning: false,
  last_error: null,
  trusted_addresses: [],
  pending_devices: [],
};

export function App() {
  const [status, setStatus] = useState<AppStatus>(INITIAL_STATUS);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const deadzoneSaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    const bootstrap = async () => {
      const [prefs, auto] = await Promise.all([loadPreferences(), getAutostartEnabled()]);
      if (cancelled) return;
      setAutostart(auto);

      try {
        const initial = await invoke<AppStatus>("apply_preferences", { prefs });
        if (!cancelled) {
          setStatus(initial);
        }
      } catch {
        // Fallback when running Vite standalone outside Tauri
      }

      try {
        const fn = await listen<AppStatus>("joycon-status-update", (event) => {
          if (!cancelled) {
            setStatus(event.payload);
          }
        });
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      } catch {
        // Ignore outside Tauri runtime
      }
    };

    void bootstrap();
    return () => {
      cancelled = true;
      if (unlisten) unlisten();
      if (deadzoneSaveTimer.current) {
        clearTimeout(deadzoneSaveTimer.current);
      }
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

  const handleApproveDevice = async (address: string) => {
    try {
      const updated = await invoke<AppStatus>("approve_pending_device", { address });
      setStatus(updated);
      await savePreferences({ trusted_addresses: updated.trusted_addresses });
    } catch (err) {
      setStatus((prev) => ({ ...prev, last_error: String(err) }));
    }
  };

  const handleDismissPending = async () => {
    try {
      const updated = await invoke<AppStatus>("dismiss_pending_devices");
      setStatus(updated);
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleForgetTrusted = async () => {
    try {
      const updated = await invoke<AppStatus>("forget_trusted_devices");
      setStatus(updated);
      await savePreferences({ trusted_addresses: [] });
    } catch {
      // Ignore outside Tauri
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
    } catch {
      // Ignore outside Tauri
    }
    if (deadzoneSaveTimer.current) {
      clearTimeout(deadzoneSaveTimer.current);
    }
    deadzoneSaveTimer.current = setTimeout(() => {
      void savePreferences({ deadzone_percent });
    }, 300);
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

  const handleRumbleChange = async (rumble_enabled: boolean) => {
    setStatus((prev) => ({ ...prev, rumble_enabled }));
    try {
      await invoke("set_rumble_enabled", { enabled: rumble_enabled });
      await savePreferences({ rumble_enabled });
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleTestRumble = async () => {
    try {
      await invoke("test_rumble");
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
          <img
            src={appIcon}
            alt="JoyCon2Windows"
            className="h-6 w-6 shrink-0 rounded-[4px]"
            draggable={false}
          />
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

      {/* Main centered controller dock */}
      <main className="mx-auto flex w-full max-w-[780px] flex-1 flex-col items-center justify-center gap-6 px-6 py-6">
        {/* Connection / error status text ABOVE the controller assembly */}
        <p className="min-h-[20px] text-center text-xs text-[#9298a4]">
          {status.last_error ? (
            <span className="text-[#f59e0b]">{status.last_error}</span>
          ) : bothConnected ? (
            "Both Joy-Con 2 controllers merged into virtual Xbox 360 slot."
          ) : anyConnected ? (
            "One Joy-Con 2 active. Click Scan to attach the second side."
          ) : status.transport_mode === "ble_native" ? (
            "Bluetooth required — make sure PC Bluetooth is on, hold SYNC on each Joy-Con 2 rail, then click Scan Controllers."
          ) : (
            "WinUSB Bluetooth dongle required — hold SYNC on each Joy-Con 2 rail, then click Scan Controllers."
          )}
        </p>

        {/* Centered Switch 2 Grip ("cachorro") dock with snap-in animation */}
        <SwitchGripDock left={status.left} right={status.right} />

        {/* Explicit Trust-On-First-Use confirmation for newly discovered Joy-Con 2 controllers */}
        {status.pending_devices.length > 0 && (
          <div className="w-full max-w-[460px] space-y-2 rounded-md border border-[#22d3ee]/40 bg-[#17191d] px-3.5 py-2.5 text-xs">
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 font-medium text-[#edeef0]">
                <ShieldCheck className="h-3.5 w-3.5 text-[#22d3ee]" />
                <span>Confirm new Joy-Con 2</span>
              </span>
              <button
                type="button"
                onClick={() => void handleDismissPending()}
                className="text-[11px] text-[#8e94a0] hover:text-[#edeef0]"
              >
                Dismiss
              </button>
            </div>
            <div className="space-y-1.5">
              {status.pending_devices.map((dev) => (
                <div
                  key={dev.address_formatted}
                  className="flex items-center justify-between gap-3 border-t border-[#242830] pt-1.5 first:border-t-0 first:pt-0"
                >
                  <div className="min-w-0">
                    <span className="font-medium text-[#edeef0]">{dev.name}</span>
                    <span className="ml-2 font-mono-tech text-[11px] text-[#8e94a0]">
                      {dev.address_formatted} · {dev.rssi} dBm
                    </span>
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleApproveDevice(dev.address_formatted)}
                    className="shrink-0 rounded bg-[#22d3ee] px-2.5 py-1 text-[11px] font-semibold text-[#111214] transition-colors hover:bg-[#67e8f9]"
                  >
                    Trust &amp; Connect
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* Centered Scan Controllers button BELOW the dock */}
        <button
          type="button"
          disabled={status.scanning}
          onClick={() => void handleScan()}
          className="inline-flex items-center gap-2 rounded-md border border-[#343944] bg-[#edeef0] px-5 py-2 text-xs font-semibold text-[#111214] transition-colors hover:bg-white disabled:cursor-not-allowed disabled:opacity-60"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${status.scanning ? "animate-spin" : ""}`} />
          <span>{status.scanning ? "Scanning..." : "Scan Controllers"}</span>
        </button>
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
        onToggleRumble={(next) => void handleRumbleChange(next)}
        onTestRumble={() => void handleTestRumble()}
        onChangeTransport={(mode) => void handleTransportChange(mode)}
        onChangeDeadzone={(val) => void handleDeadzoneChange(val)}
        onChangeInactivity={(mins) => void handleInactivityChange(mins)}
        onForgetTrusted={() => void handleForgetTrusted()}
      />
    </div>
  );
}

export default App;
