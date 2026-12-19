# VillageMC Launcher

Desktop Minecraft: Java Edition launcher built for the VillageMC server (`play.villagemc.xyz`). Written with Tauri v2 (Rust) and React/TypeScript for Windows and Linux.

## What it does
- **Base VillageMC Profile:** Ships with a locked Fabric `26.3` profile pre-configured with client-side performance mods (Sodium, Lithium, FerriteCore, Entity Culling) and Iris Shaders, plus automatic Adoptium Temurin Java 25 downloads and `--quickPlayMultiplayer play.villagemc.xyz` launch support.
- **Custom Profiles & Modpacks:** Create separate profiles (either fresh or copied from the base profile) to add your own Modrinth mods or local `.jar` files without touching the base setup. Also supports importing Modrinth (`.mrpack`) and CurseForge (`.zip`) modpacks.
- **Microsoft Account Login:** Authenticates through Microsoft Device Code OAuth2, Xbox Live, XSTS, and Minecraft Services, caching session tokens in the OS keychain.
- **Server Status & Mod Sync:** Checks `play.villagemc.xyz` (and the VillageMC status endpoint) to show who is online, and lets players sync the base mod list in one click.

## Download
Grab the latest Windows (`.exe` / `.msi`) or Linux (`.deb` / `.AppImage` / `.rpm`) build from the [Releases](https://github.com/Brithim/villagemc-launcher/releases) page.

## Building from source

### Prerequisites
- Rust (stable)
- Node.js 22+
- On Debian/Ubuntu Linux, install the WebKitGTK/GTK dev packages required by Tauri v2:
  ```bash
  sudo apt-get update
  sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config
  ```

### Run locally
```bash
npm install
npm run tauri dev
```

### Build release bundles
```bash
npm run tauri build
```

## Notes
- Requires a valid Microsoft account with Minecraft: Java Edition ownership (`online-mode=true`).
- Game instances, libraries, assets, and managed Java runtimes are stored in the platform app data folder (`%APPDATA%/villagemc-launcher` on Windows, `~/.local/share/villagemc-launcher` on Linux).
