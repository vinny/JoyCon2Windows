import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  Bluetooth,
  CheckCircle2,
  Clock,
  Download,
  ExternalLink,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sliders,
  Usb,
  Vibrate,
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
  onToggleRumble: (next: boolean) => void;
  onTestRumble: () => void;
  onChangeTransport: (mode: TransportMode) => void;
  onChangeDeadzone: (value: number) => void;
  onChangeInactivity: (minutes: number) => void;
  onForgetTrusted: () => void;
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
  onToggleRumble,
  onTestRumble,
  onChangeTransport,
  onChangeDeadzone,
  onChangeInactivity,
  onForgetTrusted,
}: SettingsDrawerProps) {
  const [dongles, setDongles] = useState<WinUsbDongleInfo[]>([]);
  const [checkingDongles, setCheckingDongles] = useState(false);
  const [hasScannedUsb, setHasScannedUsb] = useState(false);
  const [scanMessage, setScanMessage] = useState<string | null>(null);
  const [confirmWinUsb, setConfirmWinUsb] = useState(false);
  const [zadigInstalled, setZadigInstalled] = useState(false);
  const [confirmZadig, setConfirmZadig] = useState(false);
  const [zadigBusy, setZadigBusy] = useState(false);
  const [zadigMessage, setZadigMessage] = useState<string | null>(null);

  const refreshDongles = async () => {
    setCheckingDongles(true);
    setScanMessage(null);
    try {
      const [list, hasZadig] = await Promise.all([
        invoke<WinUsbDongleInfo[]>("list_winusb_dongles"),
        invoke<boolean>("check_zadig_installed").catch(() => false),
      ]);
      setDongles(list);
      setZadigInstalled(hasZadig);
      setHasScannedUsb(true);
      const readyCount = list.filter((d) => d.compatible && d.winusb_ready).length;
      const compatibleCount = list.filter((d) => d.compatible).length;
      if (list.length === 0) {
        setScanMessage("No USB Bluetooth dongle detected.");
      } else if (readyCount > 0) {
        setScanMessage(
          `Found ${readyCount} compatible WinUSB Bluetooth dongle(s) ready.`,
        );
      } else if (compatibleCount > 0) {
        setScanMessage(
          `Found ${compatibleCount} compatible USB dongle(s) — bind to WinUSB with Zadig.`,
        );
      } else {
        setScanMessage(
          `Found ${list.length} Bluetooth adapter(s), none compatible with WinUSB Direct. Use BLE Native.`,
        );
      }
    } catch (err) {
      setDongles([]);
      setHasScannedUsb(true);
      setScanMessage(`USB scan failed: ${String(err)}`);
    } finally {
      setCheckingDongles(false);
    }
  };

  const handleLaunchZadig = async () => {
    setConfirmZadig(false);
    setZadigBusy(true);
    setZadigMessage(zadigInstalled ? "Launching Zadig..." : "Downloading official Zadig 2.9...");
    try {
      const msg = await invoke<string>("download_and_launch_zadig");
      setZadigInstalled(true);
      setZadigMessage(msg);
    } catch (err) {
      setZadigMessage(`Error: ${String(err)}`);
    } finally {
      setZadigBusy(false);
    }
  };

  useEffect(() => {
    if (open) {
      void refreshDongles();
    } else {
      setConfirmWinUsb(false);
      setConfirmZadig(false);
    }
  }, [open]);

  if (!open) return null;

  const readyDongle = dongles.find((d) => d.compatible && d.winusb_ready);
  const compatibleDongle = dongles.find((d) => d.compatible);
  const canEnableWinUsb = Boolean(readyDongle) || status.transport_mode === "winusb_direct";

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

            <div className="flex items-center justify-between rounded-md border border-[#242830] bg-[#17191d] px-3.5 py-2.5">
              <label className="flex cursor-pointer items-center gap-2 text-[13px] text-[#edeef0]">
                <Vibrate className="h-3.5 w-3.5 text-[#9298a4]" />
                <span>Vibration (HD Rumble)</span>
              </label>
              <div className="flex items-center gap-2.5">
                <button
                  type="button"
                  disabled={!status.rumble_enabled || (!status.left.connected && !status.right.connected)}
                  onClick={onTestRumble}
                  className="rounded border border-[#2f343f] bg-[#20242c] px-2 py-0.5 font-mono-tech text-[10px] text-[#c7cbd4] hover:bg-[#2a2f39] hover:text-[#edeef0] disabled:cursor-not-allowed disabled:opacity-40"
                >
                  Test
                </button>
                <input
                  type="checkbox"
                  checked={status.rumble_enabled}
                  onChange={(e) => onToggleRumble(e.target.checked)}
                  className="h-4 w-4 accent-[#22d3ee]"
                  aria-label="Enable vibration"
                />
              </div>
            </div>

            <div className="flex items-center justify-between rounded-md border border-[#242830] bg-[#17191d] px-3.5 py-2.5">
              <div className="flex items-center gap-2 text-[13px] text-[#edeef0]">
                <ShieldCheck className="h-3.5 w-3.5 text-[#9298a4]" />
                <span>Trusted controllers</span>
                <span className="font-mono-tech text-[11px] text-[#767c89]">
                  ({status.trusted_addresses.length})
                </span>
              </div>
              <button
                type="button"
                disabled={status.trusted_addresses.length === 0}
                onClick={onForgetTrusted}
                className="rounded border border-[#2f343f] bg-[#20242c] px-2 py-0.5 font-mono-tech text-[10px] text-[#c7cbd4] hover:bg-[#2a2f39] hover:text-[#edeef0] disabled:cursor-not-allowed disabled:opacity-40"
              >
                Forget
              </button>
            </div>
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
                disabled={!canEnableWinUsb}
                title={
                  canEnableWinUsb
                    ? "Switch to WinUSB Direct (133 Hz)"
                    : "Requires a compatible WinUSB-ready dongle (e.g. CSR8510 0A12:0001)"
                }
                onClick={() => {
                  if (status.transport_mode !== "winusb_direct" && readyDongle) {
                    setConfirmWinUsb(true);
                  }
                }}
                className={`flex flex-col items-start gap-1 rounded-md border px-3 py-2.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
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
                  {readyDongle ? "HCI · 133 Hz (Exp.)" : "Needs compatible dongle"}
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
                      but Windows will stop using it for other Bluetooth devices while WinUSB is
                      active. Never bind your PC&apos;s built-in Bluetooth adapter (Intel, Realtek,
                      MediaTek, Qualcomm) — use a dedicated compatible dongle such as a genuine
                      TP-Link UB400 (CSR8510).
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

            {/* WinUSB detection status + live dongle list + Zadig helper + revert guide */}
            <div className="space-y-3 rounded-md border border-[#242830] bg-[#17191d] p-3 text-xs">
              {/* Live Scan USB feedback */}
              {hasScannedUsb && scanMessage && (
                <div
                  className={`flex items-start gap-2 text-[11px] ${
                    readyDongle ? "text-[#34d399]" : "text-[#c7cbd4]"
                  }`}
                >
                  {readyDongle ? (
                    <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#34d399]" />
                  ) : (
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#f59e0b]" />
                  )}
                  <span>{scanMessage}</span>
                </div>
              )}

              {/* List every detected USB Bluetooth adapter and its driver state */}
              {dongles.length > 0 && (
                <div className="space-y-1.5">
                  {dongles.map((d) => {
                    const id = `${d.vendor_id.toString(16).padStart(4, "0")}:${d.product_id
                      .toString(16)
                      .padStart(4, "0")}`;
                    return (
                      <div
                        key={id}
                        className="space-y-1 rounded border border-[#272b33] bg-[#121418] px-2.5 py-2"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="min-w-0">
                            <div className="truncate text-[11px] font-medium text-[#edeef0]">
                              {d.product}
                            </div>
                            <div className="font-mono-tech text-[10px] text-[#6e7482]">
                              {d.manufacturer} · {id.toUpperCase()}
                            </div>
                          </div>
                          <span
                            className={`shrink-0 rounded px-1.5 py-0.5 font-mono-tech text-[10px] font-medium ${
                              d.compatible && d.winusb_ready
                                ? "bg-[#34d399]/15 text-[#34d399]"
                                : d.compatible
                                  ? "bg-[#f59e0b]/15 text-[#f59e0b]"
                                  : "bg-[#fb7185]/15 text-[#fb7185]"
                            }`}
                          >
                            {d.compatible && d.winusb_ready
                              ? "WinUSB Ready"
                              : d.compatible
                                ? "Needs WinUSB"
                                : "Incompatible"}
                          </span>
                        </div>
                        {!d.compatible && d.incompatibility_reason && (
                          <p className="text-[10px] leading-snug text-[#8e94a0]">
                            {d.incompatibility_reason}
                          </p>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}

              {/* Zadig setup only shown when a compatible dongle is detected; otherwise show safe guidance */}
              {!readyDongle && !compatibleDongle && (
                <p className="border-t border-[#242830] pt-2.5 text-[11px] leading-relaxed text-[#8e94a0]">
                  WinUSB Direct is locked until a compatible external USB Bluetooth dongle (such as
                  a genuine TP-Link UB400 / CSR8510{" "}
                  <code className="font-mono-tech text-[#c7cbd4]">0A12:0001</code>) is detected.
                  Never bind your PC&apos;s built-in Bluetooth adapter — keep it on{" "}
                  <strong className="text-[#c7cbd4]">BLE Native</strong>.
                </p>
              )}

              {!readyDongle && compatibleDongle && (
                <div className="space-y-2 border-t border-[#242830] pt-2.5 text-[#9298a4]">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-medium text-[#edeef0]">
                      WinUSB 133 Hz setup (Zadig)
                    </span>
                    <button
                      type="button"
                      onClick={() => void openUrl("https://zadig.akeo.ie/")}
                      className="inline-flex items-center gap-1 text-[10px] text-[#8e94a0] hover:text-[#edeef0]"
                    >
                      <span>zadig.akeo.ie</span>
                      <ExternalLink className="h-2.5 w-2.5" />
                    </button>
                  </div>

                  <ol className="list-decimal space-y-1 pl-4 text-[11px] leading-relaxed">
                    <li>
                      Open Zadig and select ONLY{" "}
                      <strong className="text-[#edeef0]">
                        {compatibleDongle.product} (
                        {compatibleDongle.vendor_id.toString(16).padStart(4, "0").toUpperCase()}:
                        {compatibleDongle.product_id.toString(16).padStart(4, "0").toUpperCase()})
                      </strong>{" "}
                      — never select your PC&apos;s built-in Bluetooth adapter.
                    </li>
                    <li>Replace its driver with WinUSB (Options → List All Devices if hidden).</li>
                    <li>Click Scan USB above to verify WinUSB Ready, then select WinUSB Direct.</li>
                  </ol>

                  {confirmZadig ? (
                    <div className="space-y-2 rounded border border-[#22d3ee]/35 bg-[#22d3ee]/10 p-2.5 text-[11px] text-[#cffafe]">
                      <p className="leading-relaxed">
                        Download official <strong>Zadig 2.9</strong> from GitHub
                        (<code className="font-mono-tech">pbatard/libwdi</code>) and launch it?
                        Windows will ask for administrator permission (UAC).
                      </p>
                      <div className="flex items-center justify-end gap-2">
                        <button
                          type="button"
                          onClick={() => setConfirmZadig(false)}
                          className="rounded border border-[#22d3ee]/30 px-2.5 py-1 text-[11px] text-[#cffafe] hover:bg-[#22d3ee]/15"
                        >
                          Cancel
                        </button>
                        <button
                          type="button"
                          disabled={zadigBusy}
                          onClick={() => void handleLaunchZadig()}
                          className="rounded bg-[#22d3ee] px-2.5 py-1 text-[11px] font-semibold text-[#111214] hover:bg-[#67e8f9] disabled:opacity-60"
                        >
                          Confirm &amp; Launch
                        </button>
                      </div>
                    </div>
                  ) : (
                    <button
                      type="button"
                      disabled={zadigBusy}
                      onClick={() =>
                        zadigInstalled ? void handleLaunchZadig() : setConfirmZadig(true)
                      }
                      className="inline-flex w-full items-center justify-center gap-1.5 rounded-md border border-[#343944] bg-[#22262e] px-3 py-1.5 text-[11px] font-medium text-[#edeef0] transition-colors hover:bg-[#2a2f39] disabled:opacity-50"
                    >
                      <Download className="h-3.5 w-3.5 text-[#22d3ee]" />
                      <span>
                        {zadigBusy
                          ? "Working..."
                          : zadigInstalled
                            ? "Open Zadig"
                            : "Install & Open Zadig"}
                      </span>
                    </button>
                  )}

                  {zadigMessage && (
                    <p className="text-[11px] leading-relaxed text-[#9298a4]">{zadigMessage}</p>
                  )}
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
            <p className="text-[11px] leading-relaxed text-[#767c89]">
              Adjusts the neutral center zone to filter stick drift. Higher values prevent
              accidental movement; lower values increase fine sensitivity (recommended: 8%).
            </p>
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
