# ALPHA CODE Desktop

React + TypeScript + Vite + Tailwind CSS v4 + Framer Motion + Lucide + **Tauri 2** desktop product shell for **ALPHA CODE**.

The CLI and TUI in the root workspace remain completely intact as advanced interfaces.

## Development

```sh
cd desktop
npm install

# Frontend-only preview (shows honest offline state when outside Tauri)
npm run dev

# Full native Tauri 2 desktop window
npm run tauri:dev
```

## Production Build

```sh
cd desktop
npm run build
npm run tauri:build
```

## Architecture & Plan

See [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) for the audit, selective React Bits integration, dual-theme token specification, and real Rust backend IPC surface.
