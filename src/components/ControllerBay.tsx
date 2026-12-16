import { Battery, BatteryCharging, BatteryLow, CircleDashed } from "lucide-react";
import type { SideStatus } from "../types";
import { JoyConIllustration } from "./JoyConIllustration";

interface ControllerBayProps {
  side: "left" | "right";
  status: SideStatus;
}

export function ControllerBay({ side, status }: ControllerBayProps) {
  const isLeft = side === "left";
  const label = isLeft ? "Joy-Con 2 (L)" : "Joy-Con 2 (R)";
  const accentText = isLeft ? "text-[#22d3ee]" : "text-[#fb7185]";
  const accentBar = isLeft ? "bg-[#22d3ee]" : "bg-[#fb7185]";

  const battery = status.battery_percent;
  const BatteryIcon = status.is_charging
    ? BatteryCharging
    : battery !== null && battery <= 20
      ? BatteryLow
      : Battery;

  return (
    <section
      className={`relative flex flex-1 items-center gap-5 rounded-lg border px-5 py-6 transition-colors duration-200 ${
        status.connected
          ? "border-[#343944] bg-[#17191d]"
          : "border-[#22252c] bg-[#14161a]"
      } ${isLeft ? "flex-row" : "flex-row-reverse text-right"}`}
    >
      <JoyConIllustration side={side} connected={status.connected} />

      <div className={`flex min-w-0 flex-1 flex-col gap-3 ${isLeft ? "items-start" : "items-end"}`}>
        <div className={`flex items-center gap-2 ${isLeft ? "flex-row" : "flex-row-reverse"}`}>
          <span
            className={`h-2 w-2 rounded-full ${
              status.connected ? accentBar : "bg-[#3c414d]"
            }`}
          />
          <h2 className="font-display text-base font-semibold tracking-tight text-[#edeef0]">
            {label}
          </h2>
        </div>

        {status.connected ? (
          <>
            <div className="flex flex-col gap-1">
              <span className={`font-mono-tech text-xs font-medium ${accentText}`}>
                Connected
              </span>
              {status.address && (
                <span className="font-mono-tech text-[11px] text-[#5e6470]">
                  {status.address}
                </span>
              )}
            </div>

            <div className="w-full max-w-[140px] space-y-1.5 pt-1">
              <div
                className={`flex items-center justify-between text-xs text-[#9298a4] ${
                  isLeft ? "flex-row" : "flex-row-reverse"
                }`}
              >
                <span className="inline-flex items-center gap-1.5">
                  <BatteryIcon className="h-3.5 w-3.5 text-[#9298a4]" />
                  <span>Battery</span>
                </span>
                <span className="font-mono-tech font-medium text-[#edeef0]">
                  {battery !== null ? `${battery}%` : "--"}
                </span>
              </div>
              <div className="h-1.5 w-full overflow-hidden rounded-sm bg-[#272b33]">
                <div
                  className={`h-full transition-all duration-500 ${
                    battery !== null && battery <= 20 ? "bg-[#f59e0b]" : accentBar
                  }`}
                  style={{ width: `${battery ?? 0}%` }}
                />
              </div>
            </div>
          </>
        ) : (
          <div className="space-y-2">
            <div
              className={`inline-flex items-center gap-1.5 font-mono-tech text-xs text-[#6e7482] ${
                isLeft ? "flex-row" : "flex-row-reverse"
              }`}
            >
              <CircleDashed className="h-3.5 w-3.5" />
              <span>Disconnected</span>
            </div>
            <p className="max-w-[170px] text-xs leading-relaxed text-[#767c89]">
              Hold the SYNC button on the inner rail until the LEDs flash.
            </p>
          </div>
        )}
      </div>
    </section>
  );
}
