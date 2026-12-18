/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        midnight: {
          bg: "#0b0f17",
          surface: "#101726",
          card: "#141c2b",
          border: "rgba(148, 163, 184, 0.14)",
        },
        cherry: {
          DEFAULT: "#f472b6",
          soft: "rgba(244, 114, 182, 0.16)",
        },
        emerald: {
          DEFAULT: "#34d399",
          soft: "rgba(52, 211, 153, 0.16)",
        },
        sky: {
          DEFAULT: "#38bdf8",
          soft: "rgba(56, 189, 248, 0.16)",
        },
        amber: {
          DEFAULT: "#fbbf24",
          soft: "rgba(251, 191, 36, 0.16)",
        },
      },
      fontFamily: {
        sans: [
          "Inter",
          "ui-sans-serif",
          "system-ui",
          "-apple-system",
          "Segoe UI",
          "Roboto",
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
        glass: "0 16px 40px -12px rgba(2, 6, 23, 0.7), inset 0 1px 0 0 rgba(255, 255, 255, 0.06)",
        cherry: "0 10px 30px -8px rgba(244, 114, 182, 0.45)",
      },
    },
  },
  plugins: [],
};
