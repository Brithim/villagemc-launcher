/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        midnight: {
          bg: "#090c12",
          surface: "#111622",
          card: "#141a26",
          elevated: "#1a2233",
          border: "rgba(255, 255, 255, 0.08)",
        },
        cherry: {
          DEFAULT: "#f472b6",
          soft: "rgba(244, 114, 182, 0.14)",
        },
        emerald: {
          DEFAULT: "#34d399",
          soft: "rgba(52, 211, 153, 0.14)",
        },
        sky: {
          DEFAULT: "#38bdf8",
          soft: "rgba(56, 189, 248, 0.14)",
        },
        amber: {
          DEFAULT: "#fbbf24",
          soft: "rgba(251, 191, 36, 0.14)",
        },
      },
      fontFamily: {
        display: [
          "Space Grotesk",
          "Plus Jakarta Sans",
          "ui-sans-serif",
          "system-ui",
          "sans-serif",
        ],
        sans: [
          "Plus Jakarta Sans",
          "Inter",
          "ui-sans-serif",
          "system-ui",
          "-apple-system",
          "sans-serif",
        ],
        mono: [
          "JetBrains Mono",
          "ui-monospace",
          "SFMono-Regular",
          "Menlo",
          "monospace",
        ],
      },
      boxShadow: {
        studio:
          "0 18px 44px -18px rgba(0, 0, 0, 0.8), inset 0 1px 0 0 rgba(255, 255, 255, 0.06)",
        cherry: "0 12px 32px -8px rgba(244, 114, 182, 0.5)",
      },
    },
  },
  plugins: [],
};
