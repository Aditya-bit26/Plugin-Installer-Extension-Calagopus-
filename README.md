# Plugin Installer (`dev.adi.plugininstaller`)

Browse, install, update, and manage Minecraft plugins from Modrinth, CurseForge, Hangar, SpigotMC, and direct HTTPS URLs for Calagopus `panel-rs`.

## Updating / Installing on your server

Every push to `main` (or `v*` tag) automatically packages the extension in GitHub Actions and publishes `dev_adi_plugininstaller.zip` to the latest GitHub Release.

To pull and install the latest build:

```bash
curl -fsSL https://github.com/Aditya-bit26/plugin-installer-calagopus/releases/latest/download/dev_adi_plugininstaller.zip -o dev_adi_plugininstaller.zip
panel-rs extensions remove dev.adi.plugininstaller
panel-rs extensions add ./dev_adi_plugininstaller.zip
panel-rs extensions apply
```
