<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="marka/solis-logo-koyu.svg">
  <img src="marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>The Windows 11 taskbar, rebuilt around you.</h3>

<p><b>Taskbar, Start and search, Alt+Tab, quick settings and clipboard history in one app.</b></p>

<p>Pick your widgets, drag them where you want, choose a theme. Close it and the Windows taskbar comes right back.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ Download for Windows</a></h3>

<sub><b>English</b> · <a href="docs/readme/README.tr.md">Türkçe</a> · <a href="docs/readme/README.de.md">Deutsch</a> · <a href="docs/readme/README.es.md">Español</a> · <a href="docs/readme/README.fr.md">Français</a> · <a href="docs/readme/README.pt.md">Português</a> · <a href="docs/readme/README.ru.md">Русский</a> · <a href="docs/readme/README.ar.md">العربية</a> · <a href="docs/readme/README.fa.md">فارسی</a> · <a href="docs/readme/README.zh.md">中文</a></sub>

<br><br>

<img src="docs/img/solis-en.png" alt="Solis bar, its dynamic island panel and quick panel" width="100%">

</div>

## Why Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 A bar you arrange</b><br>Over 100 widgets: clock, weather, calendar, tasks, system, markets, news, notes and more. Drag them onto the bar, drag them off to remove.</td>
<td width="50%" valign="top"><b>🏝️ Dynamic island</b><br>Clock, music and timer in the middle of the bar. Click it to open a panel whose sun or moon moves through your day.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 Find anything</b><br>Apps, files, Windows settings, sums and currencies in one box. Opens with the Win key if you like.</td>
<td width="50%" valign="top"><b>🎛️ Quick panel</b><br>Sound, network, Bluetooth, brightness, power mode and app volumes.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 Clipboard history</b><br>Text, images and files with Win+V. Kept in memory only; pinned items are stored encrypted.</td>
<td width="50%" valign="top"><b>🪟 Window tools</b><br>Live previews, saved layouts, a window switcher and a separate bar for work, games or school.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 Your look</b><br>18 themes including glass, accent colors, corners and a classic full-width style. Bottom, top, left or right, on every screen.</td>
<td width="50%" valign="top"><b>🌍 10 languages</b><br>The app follows your Windows language, or pick one yourself.</td>
</tr>
</table>

<img src="docs/img/duzen-en.png" alt="Your look" width="100%">

## Install

1. Download **solis.exe** from the [latest release](https://github.com/canraenn9/solis/releases/latest). There is no installer and no account.
2. Open the file. It is not code-signed yet, so Windows may show a blue SmartScreen warning: choose **More info > Run anyway**. If you would rather not trust a download, build it yourself (below).
3. On the welcome screen choose what Solis should take over, then press **Start**. Not sure yet? **Try it first** opens Solis next to the Windows taskbar and takes over no keys.
4. Right-click the bar and choose **Edit the bar** to make it yours.

Made for Windows 11 (64-bit).

### What it changes on your PC

- `%USERPROFILE%\.solis`: your settings, to-dos, notes, window layouts and pinned clipboard items (encrypted). If Solis starts with the computer, a copy of the program also goes into its `bin` folder, so you can delete the downloaded file.
- Windows Credential Manager, only if you use them: your mail app password and GIF key, under names starting with `Solis/`. If you pair an Android phone, the pairing key named `Solis telefon` sits in your Windows key store.
- `%TEMP%\Solis`: temporary copies of the screenshots you take with Solis.
- If **Start with the computer** is on: one scheduled task and one startup entry in the registry, both named Solis.
- While Solis runs, the Windows taskbar is hidden. It comes back when Solis closes, even after a crash.

It needs no administrator rights and installs no driver or service. Windows settings such as sound, Wi-Fi or dark mode change only when you change them in Solis.

## Uninstall

1. If you use mail or a phone, sign out on the mail card and remove the pairing on the phone card. Then right-click the bar, choose **Edit the bar**, open **Behavior** and turn off **Start with the computer**. This removes the task and the startup entry.
2. Right-click the bar and choose **Quit Solis**. The Windows taskbar comes back.
3. Delete the `%USERPROFILE%\.solis` folder (paste the path into File Explorer). Your Solis settings go with it.
4. Delete the downloaded **solis.exe** and, if it exists, the `%TEMP%\Solis` folder.

If you had paired an Android phone, this removes the leftover pairing key: `certutil -user -csp "Microsoft Software Key Storage Provider" -delkey "Solis telefon"`

Do step 1 before deleting the folder, otherwise the startup entries stay behind.

## Privacy

Solis has no server, no account and no telemetry. It collects nothing. Widgets talk directly to their own source, and only while you use them:

| Widget | Goes to | What is sent |
| --- | --- | --- |
| Weather | open-meteo.com | the city you type and its coordinates |
| News | rss.dw.com, trthaber.com | nothing about you |
| Prices | Yahoo Finance | the symbol you look at |
| Game deals | epicgames.com, steampowered.com | your country and language |
| Latency | 1.1.1.1 | a ping |
| Mail | your own mail provider | your address and app password, over an encrypted connection |
| Phone (Android) | your phone, inside your own network | replies, files and the ring command, encrypted; works with the KDE Connect app |
| Phone (iPhone) | your phone, over Bluetooth | nothing; it only reads the notifications you allow |
| GIFs in Win+V | api.klipy.com, only after you add your own free key | your key, the words you search and your language |
| Updates | github.com | only when you press Check |

## Build it yourself

You need [Rust](https://rustup.rs) and [w64devkit](https://github.com/skeeto/w64devkit/releases) (put its `bin` folder on your PATH). `rust-toolchain.toml` picks the right version.

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

The result is `target\release\solis.exe`. Settings live in `%USERPROFILE%\.solis` as plain text files.

## Contributing

Bug reports, ideas and translation fixes are welcome in [Issues](https://github.com/canraenn9/solis/issues). Each language is one file: `lang/<code>/LC_MESSAGES/solis.po`.

## License

Solis is free software under the [GNU GPL v3.0](LICENSE). You may use, study, change and share it; versions you distribute must stay open under the same license. Notices for the libraries it uses are in [THIRD-PARTY.txt](THIRD-PARTY.txt).

The interface is made with [Slint](https://slint.dev).
