# 🌸 VillageMC Custom Launcher

A lightweight, cross-platform (**Windows 10/11 + Linux**) desktop Minecraft launcher built with **Tauri v2 (Rust)** + **React / TypeScript / Tailwind CSS** specifically for the **VillageMC** network (`play.villagemc.xyz`).

## Features
- **Curated VillageMC Base Profile (`26.3` + Fabric + Iris):** Pre-configured with Sodium, Lithium, FerriteCore, Entity Culling, Iris Shaders, auto-managed **Adoptium Temurin Java 25**, and 1-click `--quickPlayMultiplayer play.villagemc.xyz` auto-join.
- **Custom Profiles:** Clone from the VillageMC Base profile or start fresh to install your own **Modrinth** mods or import local `.jar` files / folders without ever polluting the Base profile.
- **Modpack Loader:** Browse & install **Modrinth modpacks**, import local **`.mrpack`** archives, or import **CurseForge `.zip`** modpacks across Fabric, NeoForge, and Forge.
- **Official Microsoft Login:** Device Code OAuth2 → Xbox Live → XSTS → Minecraft Services, stored securely in the OS keychain (`keyring`).
- **Live Server Status & Links:** Polls `https://maps.villagemc.xyz/launcher/status` with automatic fallback to direct Minecraft Server List Ping (SLP) on `play.villagemc.xyz`, plus quick links to **BlueMap 3D** and the **Web Control Panel**.
- **Cozy Midnight Glass UI & Auto-Updates:** Frosted slate + cherry blossom theme with GitHub Releases CI/CD and Tauri in-app updater.

## Local Development

### 1. System Prerequisites (Linux — Debian / Ubuntu)
Tauri v2 requires WebKitGTK and GTK development headers on Linux:
```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config
```

### 2. Run in Dev Mode
```bash
npm install
npm run tauri dev
```
Or preview the frontend UI in a browser without Tauri:
```bash
npm run dev
```

## Microsoft Login Setup (2 Minutes, Free)
Because VillageMC enforces `online-mode = true`, sign-in uses Microsoft's public Device Code OAuth2 flow (no client secret needed):
1. Open [Azure Portal → App Registrations](https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade) and click **New registration**.
2. Choose **Accounts in any organizational directory and personal Microsoft accounts**.
3. Under **Authentication → Advanced settings**, enable **Allow public client flows**.
4. Copy the **Application (client) ID** and either:
   - Paste it into **Settings → Authentication** inside the launcher, or
   - Add it as the `VILLAGEMC_MS_CLIENT_ID` GitHub Actions secret to bake it into Windows/Linux release builds.

## Building & Releasing (Windows + Linux)
Push a version tag (e.g. `v0.1.0`) to trigger [.github/workflows/release.yml](./.github/workflows/release.yml), which builds Windows (`.msi`/`.exe`) and Linux (`.AppImage`/`.deb`) installers plus `latest.json` for in-app auto-updates.
