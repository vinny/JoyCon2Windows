import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Bluetooth,
  CheckCircle2,
  Clock,
  RefreshCw,
  RotateCcw,
  Sliders,
  Usb,
  X,
} from "lucide-react";
import type { AppStatus, TransportMode, WinUsbDongleInfo } from "../types";

interface SettingsDrawerProps {
  open: boolean;
  onClose: () => void;
  status: AppStatus;
  autostart: boolean;
  onToggleAutostart: (next: boolean) => void;
  onToggleMinimizeToTray: (next: boolean) => void;
  onChangeTransport: (mode: TransportMode) => void;
  onChangeDeadzone: (value: number) => void;
  onChangeInactivity: (minutes: number) => void;
}

const INACTIVITY_OPTIONS = [
  { label: "Off", value: 0 },
  { label: "5 min", value: 5 },
  { label: "15 min", value: 15 },
  { label: "30 min", value: 30 },
];

export function SettingsDrawer({
  open,
  onClose,
  status,
  autostart,
  onToggleAutostart,
  onToggleMinimizeToTray,
  onChangeTransport,
  onChangeDeadzone,
  onChangeInactivity,
}: SettingsDrawerProps) {
  const [dongles, setDongles] = useState<WinUsbDongleInfo[]>([]);
  const [checkingDongles, setCheckingDongles] = useState(false);
  const [confirmWinUsb, setConfirmWinUsb] = useState(false);

  const refreshDongles = async () => {
    setCheckingDongles(true);
    try {
      const list = await invoke<WinUsbDongleInfo[]>("list_winusb_dongles");
      setDongles(list);
    } catch {
      setDongles([]);
    } finally {
      setCheckingDongles(false);
    }
  };

  useEffect(() => {
    if (open) {
      void refreshDongles();
    } else {
      setConfirmWinUsb(false);
    }
  }, [open]);

  if (!open) return null;

  const readyDongle = dongles.find((d) => d.winusb_ready);

  return (
    <div className="fixed inset-0 z-50 flex justify-end bg-black/60 backdrop-blur-[1px]">
      <div
        className="flex h-full w-full max-w-[400px] flex-col border-l border-[#272b33] bg-[#14161a]"
        role="dialog"
        aria-label="Settings"
      >
        {/* Drawer header */}
        <div className="flex items-center justify-between border-b border-[#272b33] px-5 py-4">
          <h2 className="font-display text-sm font-semibold tracking-tight text-[#edeef0]">
            Settings
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md p-1.5 text-[#8e94a0] transition-colors hover:bg-[#1f2228] hover:text-[#edeef0]"
            aria-label="Close settings"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Drawer body */}
        <div className="flex-1 space-y-6 overflow-y-auto px-5 py-5 text-sm">
          {/* System behavior */}
          <div className="space-y-3">
            <h3 className="font-mono-tech text-[11px] uppercase tracking-wider text-[#6e7482]">
              System
            </h3>

            <label className="flex cursor-pointer items-center justify-between rounded-md border border-[#242830] bg-[#17191d] px-3.5 py-2.5">
              <span className="text-[13px] text-[#edeef0]">Start with Windows</span>
              <input
                type="checkbox"
                checked={autostart}
                onChange={(e) => onToggleAutostart(e.target.checked)}
                className="h-4 w-4 accent-[#22d3ee]"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between rounded-md border border-[#242830] bg-[#17191d] px-3.5 py-2.5">
              <span className="text-[13px] text-[#edeef0]">Minimize to tray on close</span>
              <input
                type="checkbox"
                checked={status.minimize_to_tray}
                onChange={(e) => onToggleMinimizeToTray(e.target.checked)}
                className="h-4 w-4 accent-[#22d3ee]"
              />
            </label>
          </div>

          {/* Transport mode */}
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="font-mono-tech text-[11px] uppercase tracking-wider text-[#6e7482]">
                Connection Transport
              </h3>
              <button
                type="button"
                onClick={() => void refreshDongles()}
                className="inline-flex items-center gap-1 text-[11px] text-[#9298a4] hover:text-[#edeef0]"
              >
                <RefreshCw className={`h-3 w-3 ${checkingDongles ? "animate-spin" : ""}`} />
                <span>Scan USB</span>
              </button>
            </div>

            <div className="grid grid-cols-2 gap-2">
              <button
                type="button"
                onClick={() => {
                  setConfirmWinUsb(false);
                  onChangeTransport("ble_native");
                }}
                className={`flex flex-col items-start gap-1 rounded-md border px-3 py-2.5 text-left transition-colors ${
                  status.transport_mode === "ble_native"
                    ? "border-[#22d3ee] bg-[#1a2228] text-[#edeef0]"
                    : "border-[#272b33] bg-[#17191d] text-[#9298a4] hover:border-[#343944]"
                }`}
              >
                <span className="inline-flex items-center gap-1.5 text-xs font-medium">
                  <Bluetooth className="h-3.5 w-3.5" />
                  BLE Native
                </span>
                <span className="font-mono-tech text-[11px] text-[#767c89]">
                  WinRT · ~70 Hz
                </span>
              </button>

              <button
                type="button"
                onClick={() => {
                  if (status.transport_mode !== "winusb_direct") {
                    setConfirmWinUsb(true);
                  }
                }}
                className={`flex flex-col items-start gap-1 rounded-md border px-3 py-2.5 text-left transition-colors ${
                  status.transport_mode === "winusb_direct"
                    ? "border-[#22d3ee] bg-[#1a2228] text-[#edeef0]"
                    : "border-[#272b33] bg-[#17191d] text-[#9298a4] hover:border-[#343944]"
                }`}
              >
                <span className="inline-flex items-center gap-1.5 text-xs font-medium">
                  <Usb className="h-3.5 w-3.5" />
                  WinUSB Direct
                </span>
                <span className="font-mono-tech text-[11px] text-[#767c89]">
                  HCI · 133 Hz
                </span>
              </button>
            </div>

            {/* Confirmation alert when switching to WinUSB Direct */}
            {confirmWinUsb && status.transport_mode !== "winusb_direct" && (
              <div className="space-y-2.5 rounded-md border border-[#f59e0b]/40 bg-[#f59e0b]/10 p-3 text-xs text-[#fde68a]">
                <div className="flex items-start gap-2">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[#f59e0b]" />
                  <div className="space-y-1">
                    <div className="font-medium text-[#fef3c7]">
                      Dedicated USB Bluetooth dongle required
                    </div>
                    <p className="text-[11px] leading-relaxed text-[#fde68a]/90">
                      Binding a dongle to WinUSB does not harm the hardware and is fully reversible,
                      but Windows will stop using it for other Bluetooth devices (headphones, mice,
                      keyboards) while WinUSB is active.
                    </p>
                  </div>
                </div>
                <div className="flex items-center justify-end gap-2">
                  <button
                    type="button"
                    onClick={() => setConfirmWinUsb(false)}
                    className="rounded border border-[#f59e0b]/30 px-2.5 py-1 text-[11px] text-[#fde68a] hover:bg-[#f59e0b]/15"
                  >
                    Cancel
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setConfirmWinUsb(false);
                      onChangeTransport("winusb_direct");
                    }}
                    className="rounded bg-[#f59e0b] px-2.5 py-1 text-[11px] font-semibold text-[#111214] hover:bg-[#fbbf24]"
                  >
                    Switch to WinUSB
                  </button>
                </div>
              </div>
            )}

            {/* WinUSB detection status + setup & revert guide */}
            <div className="space-y-3 rounded-md border border-[#242830] bg-[#17191d] p-3 text-xs">
              {readyDongle ? (
                <div className="flex items-start gap-2 text-[#34d399]">
                  <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                  <div>
                    <div className="font-medium">WinUSB dongle ready</div>
                    <div className="font-mono-tech text-[11px] text-[#8e94a0]">
                      {readyDongle.product} ({readyDongle.vendor_id.toString(16).padStart(4, "0")}:
                      {readyDongle.product_id.toString(16).padStart(4, "0")})
                    </div>
                  </div>
                </div>
              ) : (
                <div className="space-y-2 text-[#9298a4]">
                  <div className="font-medium text-[#edeef0]">
                    WinUSB 133 Hz setup (3 steps)
                  </div>
                  <ol className="list-decimal space-y-1 pl-4 text-[11px] leading-relaxed">
                    <li>Plug in a dedicated USB Bluetooth dongle (kept separate from Windows BT).</li>
                    <li>Open Zadig, select the dongle, and replace its driver with WinUSB.</li>
                    <li>Click Scan USB above, then select WinUSB Direct.</li>
                  </ol>
                </div>
              )}

              <details className="border-t border-[#242830] pt-2.5 text-[#9298a4]">
                <summary className="flex cursor-pointer list-none items-center gap-1.5 text-[11px] font-medium text-[#c7cbd4] hover:text-[#edeef0]">
                  <RotateCcw className="h-3 w-3 text-[#8e94a0]" />
                  <span>How to revert back to normal Windows Bluetooth</span>
                </summary>
                <ol className="mt-2 list-decimal space-y-1 pl-4 text-[11px] leading-relaxed text-[#8e94a0]">
                  <li>Open Device Manager and expand Universal Serial Bus devices.</li>
                  <li>
                    Right-click the dongle, choose Uninstall device, and check &quot;Attempt to
                    remove the driver for this device&quot;.
                  </li>
                  <li>
                    Unplug and plug the dongle back in — Windows will automatically restore the
                    default Bluetooth driver.
                  </li>
                </ol>
              </details>
            </div>
          </div>

          {/* Stick deadzone */}
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="inline-flex items-center gap-1.5 font-mono-tech text-[11px] uppercase tracking-wider text-[#6e7482]">
                <Sliders className="h-3.5 w-3.5" />
                Stick Deadzone
              </span>
              <span className="font-mono-tech text-xs font-medium text-[#edeef0]">
                {Math.round(status.deadzone_percent)}%
              </span>
            </div>
            <div className="flex items-center gap-4 rounded-md border border-[#242830] bg-[#17191d] px-3.5 py-3">
              {/* Minimal radial deadzone preview */}
              <svg
                width="44"
                height="44"
                viewBox="0 0 44 44"
                className="shrink-0"
                aria-hidden="true"
              >
                <circle
                  cx="22"
                  cy="22"
                  r="19"
                  fill="#111214"
                  stroke="#2f343f"
                  strokeWidth="1.2"
                />
                <line x1="22" y1="5" x2="22" y2="39" stroke="#22262f" strokeWidth="1" />
                <line x1="5" y1="22" x2="39" y2="22" stroke="#22262f" strokeWidth="1" />
                <circle
                  cx="22"
                  cy="22"
                  r={Math.max(1.5, (Math.round(status.deadzone_percent) / 20) * 14)}
                  fill="#22d3ee"
                  fillOpacity="0.2"
                  stroke="#22d3ee"
                  strokeWidth="1.2"
                />
                <circle cx="22" cy="22" r="1.5" fill="#edeef0" />
              </svg>
              <input
                type="range"
                min={0}
                max={20}
                step={1}
                value={Math.round(status.deadzone_percent)}
                onChange={(e) => onChangeDeadzone(Number(e.target.value))}
                className="hardware-slider"
                aria-label="Analog stick deadzone"
              />
            </div>
          </div>

          {/* Inactivity auto-sleep */}
          <div className="space-y-2.5">
            <span className="inline-flex items-center gap-1.5 font-mono-tech text-[11px] uppercase tracking-wider text-[#6e7482]">
              <Clock className="h-3.5 w-3.5" />
              Inactivity Sleep
            </span>
            <div className="grid grid-cols-4 gap-1.5">
              {INACTIVITY_OPTIONS.map((opt) => (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => onChangeInactivity(opt.value)}
                  className={`rounded-md border py-1.5 font-mono-tech text-xs transition-colors ${
                    status.inactivity_minutes === opt.value
                      ? "border-[#edeef0] bg-[#242830] text-[#edeef0]"
                      : "border-[#272b33] bg-[#17191d] text-[#8e94a0] hover:border-[#343944]"
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
