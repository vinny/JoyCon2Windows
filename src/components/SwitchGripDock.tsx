import { useEffect, useRef, useState } from "react";
import { Battery, BatteryCharging, BatteryLow, CircleDashed } from "lucide-react";
import type { SideStatus } from "../types";
import { JoyConIllustration } from "./JoyConIllustration";

interface SwitchGripDockProps {
  left: SideStatus;
  right: SideStatus;
}

function SideTelemetry({ side, status }: { side: "left" | "right"; status: SideStatus }) {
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
    <div
      className={`flex w-[166px] shrink-0 flex-col gap-2.5 rounded-lg border px-4 py-3.5 transition-colors duration-200 ${
        status.connected
          ? "border-[#2f343f] bg-[#16181c]"
          : "border-[#20232a] bg-[#131519]"
      } ${isLeft ? "items-end text-right" : "items-start text-left"}`}
    >
      <div className={`flex items-center gap-2 ${isLeft ? "flex-row-reverse" : "flex-row"}`}>
        <span
          className={`h-2 w-2 rounded-full transition-colors ${
            status.connected ? accentBar : "bg-[#383d48]"
          }`}
        />
        <span className="font-display text-sm font-semibold tracking-tight text-[#edeef0]">
          {label}
        </span>
      </div>

      {status.connected ? (
        <>
          <div className="flex flex-col gap-0.5">
            <span className={`font-mono-tech text-[11px] font-medium ${accentText}`}>
              Connected
            </span>
            {status.address && (
              <span className="font-mono-tech text-[10px] text-[#5e6470]">
                {status.address}
              </span>
            )}
          </div>

          <div className="w-full space-y-1.5 pt-1">
            <div
              className={`flex items-center justify-between text-[11px] text-[#9298a4] ${
                isLeft ? "flex-row-reverse" : "flex-row"
              }`}
            >
              <span className="inline-flex items-center gap-1">
                <BatteryIcon className="h-3.5 w-3.5 text-[#9298a4]" />
                <span>Battery</span>
              </span>
              <span className="font-mono-tech font-medium text-[#edeef0]">
                {battery !== null ? `${battery}%` : "--"}
              </span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-sm bg-[#252931]">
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
        <div className="space-y-1.5">
          <div
            className={`inline-flex items-center gap-1 font-mono-tech text-[11px] text-[#6a707d] ${
              isLeft ? "flex-row-reverse" : "flex-row"
            }`}
          >
            <CircleDashed className="h-3 w-3" />
            <span>Disconnected</span>
          </div>
          <p className="text-[11px] leading-relaxed text-[#6b717e]">
            Hold SYNC on the inner rail to pair.
          </p>
        </div>
      )}
    </div>
  );
}

export function SwitchGripDock({ left, right }: SwitchGripDockProps) {
  const [leftFlash, setLeftFlash] = useState(false);
  const [rightFlash, setRightFlash] = useState(false);
  const prevLeft = useRef(left.connected);
  const prevRight = useRef(right.connected);

  useEffect(() => {
    if (left.connected && !prevLeft.current) {
      setLeftFlash(true);
      const t = setTimeout(() => setLeftFlash(false), 650);
      prevLeft.current = true;
      return () => clearTimeout(t);
    }
    prevLeft.current = left.connected;
  }, [left.connected]);

  useEffect(() => {
    if (right.connected && !prevRight.current) {
      setRightFlash(true);
      const t = setTimeout(() => setRightFlash(false), 650);
      prevRight.current = true;
      return () => clearTimeout(t);
    }
    prevRight.current = right.connected;
  }, [right.connected]);

  const anyConnected = left.connected || right.connected;
  const bothConnected = left.connected && right.connected;

  return (
    <div className="flex items-center justify-center gap-6">
      {/* Left telemetry */}
      <SideTelemetry side="left" status={left} />

      {/* Authentic Switch 2 Joy-Con Grip silhouette ("controle cachorro") with sliding Joy-Cons */}
      <div className="relative flex h-[236px] w-[308px] shrink-0 items-center justify-center">
        {/* Back layer: Sweeping ergonomic grip handles (left & right wings) */}
        <svg
          width="308"
          height="236"
          viewBox="0 0 308 236"
          fill="none"
          xmlns="http://www.w3.org/2000/svg"
          className="pointer-events-none absolute inset-0"
          aria-label="Switch 2 Joy-Con Grip"
        >
          <defs>
            <linearGradient id="gripWingGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#353942" />
              <stop offset="22%" stopColor="#1d2026" />
              <stop offset="100%" stopColor="#14161b" />
            </linearGradient>
            <linearGradient id="gripCenterGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#2b2f38" />
              <stop offset="8%" stopColor="#22262e" />
              <stop offset="100%" stopColor="#1a1d23" />
            </linearGradient>
          </defs>

          {/* Left sweeping ergonomic handle */}
          <path
            d="M110 66 C80 66, 46 72, 30 102 C14 134, 8 182, 16 208 C22 225, 38 228, 52 220 C68 210, 78 176, 86 144 C90 128, 96 120, 110 120 Z"
            fill="url(#gripWingGrad)"
            stroke="#323741"
            strokeWidth="1.5"
          />
          {/* Left handle inner contour shadow */}
          <path
            d="M104 78 C78 79, 50 86, 38 112 C25 140, 20 180, 26 202 C30 212, 40 214, 49 208 C61 199, 70 168, 77 139 C81 124, 89 114, 104 114 Z"
            fill="#13151a"
            opacity="0.72"
          />

          {/* Right sweeping ergonomic handle */}
          <path
            d="M198 66 C228 66, 262 72, 278 102 C294 134, 300 182, 292 208 C286 225, 270 228, 256 220 C240 210, 230 176, 222 144 C218 128, 212 120, 198 120 Z"
            fill="url(#gripWingGrad)"
            stroke="#323741"
            strokeWidth="1.5"
          />
          {/* Right handle inner contour shadow */}
          <path
            d="M204 78 C230 79, 258 86, 270 112 C283 140, 288 180, 282 202 C278 212, 268 214, 259 208 C247 199, 238 168, 231 139 C227 124, 219 114, 204 114 Z"
            fill="#13151a"
            opacity="0.72"
          />

          {/* Center matte vertical monolith (Switch 2 Grip center body, no logo) */}
          <rect
            x="108"
            y="14"
            width="92"
            height="208"
            rx="4"
            fill="url(#gripCenterGrad)"
            stroke={bothConnected ? "#414857" : "#2f343f"}
            strokeWidth="1.5"
          />
          {/* Subtle top bevel highlight */}
          <line x1="112" y1="16" x2="196" y2="16" stroke="#474e5d" strokeWidth="1" />

          {/* Left rail 4 square LED windows (matching real Switch 2 Grip) */}
          <rect x="114" y="102" width="4" height="4" rx="1" fill={left.connected ? "#22d3ee" : "#3a404c"} />
          <rect x="114" y="111" width="4" height="4" rx="1" fill="#323742" />
          <rect x="114" y="120" width="4" height="4" rx="1" fill="#323742" />
          <rect x="114" y="129" width="4" height="4" rx="1" fill="#323742" />

          {/* Right rail 4 square LED windows */}
          <rect x="190" y="102" width="4" height="4" rx="1" fill={right.connected ? "#fb7185" : "#3a404c"} />
          <rect x="190" y="111" width="4" height="4" rx="1" fill="#323742" />
          <rect x="190" y="120" width="4" height="4" rx="1" fill="#323742" />
          <rect x="190" y="129" width="4" height="4" rx="1" fill="#323742" />

          {/* Minimal status indicator in center (no Nintendo logo) */}
          <circle
            cx="154"
            cy="108"
            r="4"
            fill={bothConnected ? "#34d399" : anyConnected ? "#f59e0b" : "#353a46"}
          />
          <text
            x="154"
            y="128"
            textAnchor="middle"
            fill="#8e94a0"
            fontSize="9"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="600"
            letterSpacing="1.4"
          >
            XINPUT
          </text>
          <text
            x="154"
            y="140"
            textAnchor="middle"
            fill="#565c68"
            fontSize="8"
            fontFamily="JetBrains Mono, monospace"
          >
            360
          </text>
        </svg>

        {/* Left Joy-Con 2 sliding vertically down into the left rail of the Grip */}
        <div
          className={`absolute left-[31px] top-[27px] z-10 transition-all duration-400 ease-out ${
            left.connected
              ? leftFlash
                ? "animate-joycon-click translate-y-0 opacity-100"
                : "translate-y-0 opacity-100"
              : "-translate-y-9 opacity-40"
          }`}
        >
          <JoyConIllustration side="left" connected={left.connected} />
          {leftFlash && (
            <span className="animate-rail-flash-cyan pointer-events-none absolute right-[8px] top-6 h-[134px] w-1 rounded-full bg-[#22d3ee]" />
          )}
        </div>

        {/* Right Joy-Con 2 sliding vertically down into the right rail of the Grip */}
        <div
          className={`absolute right-[31px] top-[27px] z-10 transition-all duration-400 ease-out ${
            right.connected
              ? rightFlash
                ? "animate-joycon-click translate-y-0 opacity-100"
                : "translate-y-0 opacity-100"
              : "-translate-y-9 opacity-40"
          }`}
        >
          <JoyConIllustration side="right" connected={right.connected} />
          {rightFlash && (
            <span className="animate-rail-flash-coral pointer-events-none absolute left-[8px] top-6 h-[134px] w-1 rounded-full bg-[#fb7185]" />
          )}
        </div>
      </div>

      {/* Right telemetry */}
      <SideTelemetry side="right" status={right} />
    </div>
  );
}
