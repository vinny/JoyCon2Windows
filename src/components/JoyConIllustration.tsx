interface JoyConIllustrationProps {
  side: "left" | "right";
  connected: boolean;
}

export function JoyConIllustration({ side, connected }: JoyConIllustrationProps) {
  const isLeft = side === "left";
  const railColor = isLeft ? "#22d3ee" : "#fb7185";
  const bodyFill = connected ? "#23262e" : "#191b20";
  const bodyStroke = connected ? "#3d4350" : "#272b33";
  const controlFill = connected ? "#14161a" : "#15171b";
  const controlStroke = connected ? "#4b5262" : "#282c34";

  return (
    <svg
      width="84"
      height="182"
      viewBox="0 0 84 182"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className="shrink-0 transition-opacity duration-300"
      aria-label={isLeft ? "Joy-Con 2 Left" : "Joy-Con 2 Right"}
    >
      {/* Main Joy-Con 2 matte body */}
      {isLeft ? (
        <path
          d="M36 8H68C70.2091 8 72 9.79086 72 12V170C72 172.209 70.2091 174 68 174H36C20.536 174 8 161.464 8 146V36C8 20.536 20.536 8 36 8Z"
          fill={bodyFill}
          stroke={bodyStroke}
          strokeWidth="1.5"
        />
      ) : (
        <path
          d="M16 8H48C63.464 8 76 20.536 76 36V146C76 161.464 63.464 174 48 174H16C13.7909 174 12 172.209 12 170V12C12 9.79086 13.7909 8 16 8Z"
          fill={bodyFill}
          stroke={bodyStroke}
          strokeWidth="1.5"
        />
      )}

      {/* Magnetic inner rail strip (signature Switch 2 hardware accent) */}
      <rect
        x={isLeft ? 72 : 8}
        y="24"
        width="4"
        height="134"
        rx="2"
        fill={connected ? railColor : "#272b33"}
        className="transition-colors duration-300"
      />

      {isLeft ? (
        <>
          {/* Minus button */}
          <rect x="49" y="24" width="12" height="3.5" rx="1.5" fill={controlStroke} />

          {/* Left analog stick */}
          <circle
            cx="40"
            cy="58"
            r="16"
            fill={controlFill}
            stroke={connected ? railColor : controlStroke}
            strokeOpacity={connected ? 0.65 : 1}
            strokeWidth="1.5"
          />
          <circle cx="40" cy="58" r="10.5" fill={bodyFill} stroke={controlStroke} strokeWidth="1" />

          {/* Directional buttons */}
          <circle cx="40" cy="98" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <circle cx="40" cy="122" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <circle cx="28" cy="110" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <circle cx="52" cy="110" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />

          {/* Capture button */}
          <rect
            x="45"
            y="141"
            width="11"
            height="11"
            rx="2.5"
            fill={controlFill}
            stroke={controlStroke}
            strokeWidth="1.2"
          />
        </>
      ) : (
        <>
          {/* Plus button */}
          <path
            d="M27.5 21V31M22.5 26H32.5"
            stroke={controlStroke}
            strokeWidth="2.4"
            strokeLinecap="round"
          />

          {/* Face buttons (X, Y, A, B) */}
          <circle cx="44" cy="48" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <circle cx="44" cy="72" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <circle cx="32" cy="60" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <circle cx="56" cy="60" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />

          {/* Right analog stick */}
          <circle
            cx="44"
            cy="108"
            r="16"
            fill={controlFill}
            stroke={connected ? railColor : controlStroke}
            strokeOpacity={connected ? 0.65 : 1}
            strokeWidth="1.5"
          />
          <circle cx="44" cy="108" r="10.5" fill={bodyFill} stroke={controlStroke} strokeWidth="1" />

          {/* Home + C buttons */}
          <circle cx="33" cy="143" r="5.5" fill={controlFill} stroke={controlStroke} strokeWidth="1.2" />
          <rect
            x="28"
            y="155"
            width="10"
            height="7"
            rx="2"
            fill={controlFill}
            stroke={controlStroke}
            strokeWidth="1.1"
          />
        </>
      )}
    </svg>
  );
}
