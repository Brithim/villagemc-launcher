# VillageMC Launcher — Architecture & Design Brief

This document captures everything to think through, decide, and build for the custom **VillageMC Desktop Launcher**.

---

## 1. Existing VillageMC Server Context
- **Server Address:** `villagemc.xyz:25565` (Velocity `3.5.1` Proxy, `online-mode = true`)
- **Primary Engine & Version:** Purpur `26.3` (Cozy Hub, Cozy Survival SMP, Cozy Prison, Infinite Spire) + Vanilla `1.8`–`26.3` CTM/Adventure maps via ViaProxy
- **Web Control Panel:** `https://maps.villagemc.xyz` (protected by Cloudflare Access for admin endpoints; we can expose a read-only public `/launcher/status` and `/launcher/manifest` endpoint for the launcher)
- **Resource Packs Host:** `https://packs.villagemc.xyz`
- **Core Players:** `Domestix` & `my7angels` (allowlisted at Velocity proxy)
- **Visual Theme:** **Cozy Midnight Glass** (deep slate `#0b0f17`, cherry pink `#f472b6`, emerald `#34d399`, sky `#38bdf8`, gold `#fbbf24`, clean glass cards & rounded pills)

---

## 2. Key Decisions to Lock In First (Great for `/grill-me`)

1. **Target Operating Systems:**
   - Windows 10/11 only, Linux only, or **Windows + Linux** cross-platform builds?
2. **Desktop Framework:**
   - **Tauri v2 (Rust + HTML/CSS/JS):** Tiny installer (~15 MB), low RAM, blazing-fast parallel downloads for Mojang assets & Modrinth mods, native OS keychain (`keyring` crate). Requires Rust + WebView2 (pre-installed on Win 10/11).
   - **Electron (Node.js + TypeScript + HTML/CSS/JS):** Faster to prototype if you prefer 100% JS/TS, larger bundle (~120 MB).
3. **Microsoft / Mojang Login Setup:**
   - Because Velocity enforces `online-mode = true`, players **must** authenticate with a real Microsoft account (Microsoft OAuth2 Device Code → Xbox Live `XBL` → `XSTS` → Minecraft Services access token → Minecraft profile & skin).
   - **Prerequisite (2 min, free):** Register a personal Azure App in Azure Portal ("Accounts in any organizational directory and personal Microsoft accounts", enable "Allow public client flows") to get a `CLIENT_ID` for Device Code login.
4. **Java Runtime Management:**
   - Auto-download portable **Adoptium / Eclipse Temurin JDK 25** (for `26.3`) into the launcher's `runtimes/` folder so neither player ever has to install Java manually.
5. **Default Client Modpack Profile:**
   - **Cozy Performance + Shaders (Fabric `26.3`):** Sodium, Lithium, Iris Shaders, FerriteCore, Entity Culling, Zoomify, plus optional Simple Voice Chat & curated cozy shader packs (Complementary Reimagined / BSL).
   - Plus support for switching profiles when playing heavy server modpacks (e.g. Vault Hunters / Forge / NeoForge).

---

## 3. Core Feature Blueprint

### A. Home / Play Screen
- **Hero Play Card:** Big **🌸 Play VillageMC** button (launches Minecraft with `--quickPlayMultiplayer villagemc.xyz:25565`).
- **Live Server Status Strip:** Active world (`🌲 Cozy Survival SMP`, `⚔️ CTM`, or `🏝️ Cozy Hub`), online player heads/names, and quick buttons for **🌍 BlueMap 3D** & **⚙️ Web Panel**.
- **Account Pill:** Player skin avatar, username, sign-out / switch account button.
- **Launch Progress Bar:** Clean download & verification progress for Mojang assets, Java, Fabric, and synced mods.

### B. Mod Loader & Downloader Page
- **Curated VillageMC Sync:** Compares local `mods/` against `https://maps.villagemc.xyz/launcher/manifest` and offers **1-Click Sync** (so both players always have identical client mods & shaders).
- **Modrinth Browser:** Search Modrinth filtered automatically to the profile's MC version (`26.3`) & loader (`Fabric` / `NeoForge`), with 1-click **Install**, **Toggle On/Off**, **Update**, and **Remove**.
- **Shaders & Resource Packs Tab:** Manage `.zip` shaders and optional client resource packs cleanly.

### C. Profiles & Settings Page
- **RAM Slider:** Easy slider (e.g. `4 GB` – `12 GB`, smart default `6 GB`) + JVM ZGC preset.
- **Window Resolution / Fullscreen** toggle.
- **Instance Folder** button (open `mods/`, `screenshots/`, `logs/` in file explorer).
- **Live Game Log Drawer** (helpful if a mod ever crashes on launch).

---

## 4. Phased Build Roadmap

| Phase | Milestone | Deliverable |
|---|---|---|
| **Phase 1** | **Auth & Launch Core** | App shell (Cozy Midnight Glass UI), Microsoft Device Code OAuth login + skin avatar, Mojang `26.3` + Fabric + Temurin Java 25 downloader, and working 1-click **Play VillageMC** (`--quickPlayMultiplayer`). |
| **Phase 2** | **Mod Loader & Downloader** | Modrinth search/install/toggle/delete UI, dependency auto-resolver, and Shaders/Resource Packs manager. |
| **Phase 3** | **VillageMC Live Sync** | Add read-only `/launcher/manifest` & `/launcher/status` endpoints to `villagemc-map-network/orchestrator/server.py`, live online-player banner, and 1-click curated modpack sync. |
| **Phase 4** | **Packaging & Polish** | Windows `.exe`/`.msi` & Linux `.AppImage`/`.deb` installers, app icon, and optional auto-update check via GitHub Releases. |

---

## 5. Things to Watch Out For (Lessons from VillageMC)
- **Minecraft `26.3` requires Java 25** (don't bundle Java 21 for `26.3`!).
- **Never hardcode secrets** in the launcher binary (Device Code OAuth is a public client flow — no client secret needed!).
- **Keep client mods strictly client-side** (Sodium, Iris, Zoomify, MiniHUD, AppleSkin) unless the matching server plugin/mod is installed on VillageMC.
- **Backup/isolate game directories** per profile (`instances/villagemc-26.3/`) so installing a modpack never pollutes your main Cozy Survival SMP profile.
