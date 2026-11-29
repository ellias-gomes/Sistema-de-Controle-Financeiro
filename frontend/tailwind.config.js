/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  darkMode: 'class',
  theme: {
    extend: {
      fontFamily: {
        sans: ['"Plus Jakarta Sans"', 'system-ui', 'sans-serif'],
        serif: ['Newsreader', 'Georgia', 'serif'],
        mono: ['"JetBrains Mono"', 'ui-monospace', 'monospace'],
      },
      colors: {
        canvas: 'rgb(var(--rgb-canvas) / <alpha-value>)',
        surface: 'rgb(var(--rgb-surface) / <alpha-value>)',
        subtle: 'rgb(var(--rgb-subtle) / <alpha-value>)',
        elevated: 'rgb(var(--rgb-elevated) / <alpha-value>)',
        line: 'rgb(var(--rgb-line) / <alpha-value>)',
        'line-strong': 'rgb(var(--rgb-line-strong) / <alpha-value>)',
        ink: {
          DEFAULT: 'rgb(var(--rgb-ink) / <alpha-value>)',
          secondary: 'rgb(var(--rgb-ink-secondary) / <alpha-value>)',
          muted: 'rgb(var(--rgb-ink-muted) / <alpha-value>)',
          inverse: 'rgb(var(--rgb-ink-inverse) / <alpha-value>)',
        },
        ledger: {
          DEFAULT: 'rgb(var(--rgb-ledger) / <alpha-value>)',
          soft: 'var(--accent-ledger-soft)',
        },
        danger: {
          DEFAULT: 'rgb(var(--rgb-danger) / <alpha-value>)',
          soft: 'var(--signal-danger-soft)',
        },
        warn: {
          DEFAULT: 'rgb(var(--rgb-warn) / <alpha-value>)',
          soft: 'var(--signal-warn-soft)',
        },
      },
      boxShadow: {
        'soft': '0 1px 2px rgba(20, 20, 19, 0.04)',
        'soft-dark': '0 1px 2px rgba(0, 0, 0, 0.25)',
      },
    },
  },
  plugins: [],
};
