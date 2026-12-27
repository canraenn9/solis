<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>Die Windows-11-Taskleiste, ganz nach deinen Vorstellungen.</h3>

<p><b>Taskleiste, Start und Suche, Alt+Tab, Schnelleinstellungen und Zwischenablage in einer App.</b></p>

<p>Wähle deine Widgets, zieh sie an ihren Platz und such dir ein Design aus. Beim Schließen ist die Windows-Taskleiste sofort wieder da.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ Für Windows herunterladen</a></h3>

<sub><a href="../../README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <b>Deutsch</b> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.pt.md">Português</a> · <a href="README.ru.md">Русский</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a> · <a href="README.zh.md">中文</a></sub>

<br><br>

<img src="../../docs/img/solis-en.png" alt="Solis-Leiste, dynamische Insel und Schnellzugriff" width="100%">

</div>

## Warum Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 Deine Anordnung</b><br>Über 100 Widgets: Uhr, Wetter, Kalender, Aufgaben, System, Märkte, Nachrichten, Notizen und mehr. Auf die Leiste ziehen, zum Entfernen herunterziehen.</td>
<td width="50%" valign="top"><b>🏝️ Dynamische Insel</b><br>Uhr, Musik und Timer in der Mitte der Leiste, dazu Lautstärke und neue Benachrichtigungen. Ein Klick öffnet einen Bereich, in dem Sonne oder Mond durch deinen Tag wandern.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 Alles finden</b><br>Apps, Dateien, Windows-Einstellungen, Rechnungen und Währungen in einem Feld. Auf Wunsch per Win-Taste.</td>
<td width="50%" valign="top"><b>🎛️ Schnellzugriff</b><br>Ton, Netzwerk, Bluetooth, Helligkeit, Energiemodus und App-Lautstärken.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 Zwischenablageverlauf</b><br>Text, Bilder und Dateien mit Win+V, daneben Emojis und Symbole. Nur im Arbeitsspeicher; Angeheftetes wird verschlüsselt gespeichert.</td>
<td width="50%" valign="top"><b>🪟 Fensterwerkzeuge</b><br>Live-Vorschau, gespeicherte Layouts, Fensterwechsler und eigene Leisten für Arbeit, Spiele oder Schule.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 Dein Aussehen</b><br>18 Designs mit Glas, Akzentfarben, Ecken und ein klassischer Stil in voller Breite. Unten, oben, links oder rechts, auf jedem Bildschirm.</td>
<td width="50%" valign="top"><b>🌍 10 Sprachen</b><br>Die App folgt der Windows-Sprache, oder du wählst selbst.</td>
</tr>
</table>

<img src="../../docs/img/duzen-en.png" alt="Dein Aussehen" width="100%">

## Installation

1. Lade **solis.exe** aus der [neuesten Version](https://github.com/canraenn9/solis/releases/latest) herunter. Es gibt kein Installationsprogramm und kein Konto.
2. Öffne die Datei. Sie ist noch nicht signiert, daher zeigt Windows eventuell eine blaue SmartScreen-Warnung: Wähle **Weitere Informationen > Trotzdem ausführen**. Wenn du dem Download nicht vertrauen möchtest, baue Solis selbst (siehe unten).
3. Wähle auf dem Willkommensbildschirm, was Solis übernehmen soll, und klicke auf **Los geht's**. Noch unsicher? **Erst testen** öffnet Solis neben der Windows-Taskleiste und übernimmt keine Tasten.
4. Rechtsklick auf die Leiste, dann **Leiste bearbeiten**.

Für Windows 11 (64 Bit).

### Was sich auf deinem PC ändert

- `%USERPROFILE%\.solis`: deine Einstellungen, Aufgaben und angehefteten Elemente der Zwischenablage (verschlüsselt). Startet Solis mit dem Computer, liegt im Ordner `bin` auch eine Kopie des Programms, und du kannst die heruntergeladene Datei löschen.
- Windows-Anmeldeinformationsverwaltung, nur wenn du Mail nutzt: dein App-Passwort, unter einem Namen, der mit `Solis/` beginnt. Es wird gelöscht, wenn du dich auf der Mailkarte abmeldest.
- `%TEMP%\Solis`: temporäre Kopien der Screenshots, die du mit Solis machst.
- Wenn **Mit dem Computer starten** an ist: eine geplante Aufgabe und ein Autostart-Eintrag in der Registrierung, beide mit dem Namen Solis.
- Solange Solis läuft, ist die Windows-Taskleiste ausgeblendet. Sie kommt zurück, wenn Solis beendet wird, auch nach einem Absturz.

Solis braucht keine Administratorrechte und installiert weder Treiber noch Dienste. Windows-Einstellungen wie Ton, WLAN oder Dunkelmodus ändern sich nur, wenn du sie in Solis änderst.

## Deinstallation

1. Rechtsklick auf die Leiste, **Leiste bearbeiten** wählen und unter **Verhalten** die Option **Mit dem Computer starten** ausschalten. Das entfernt die Aufgabe und den Autostart-Eintrag.
2. Rechtsklick auf die Leiste und **Solis beenden** wählen. Die Windows-Taskleiste kommt zurück.
3. Lösche den Ordner `%USERPROFILE%\.solis` (Pfad in den Explorer einfügen). Deine Solis-Einstellungen werden mitgelöscht.
4. Lösche die heruntergeladene **solis.exe** und, falls vorhanden, den Ordner `%TEMP%\Solis`.

Mache Schritt 1, bevor du den Ordner löschst, sonst bleiben die Autostart-Einträge zurück.

## Datenschutz

Solis hat keinen Server, kein Konto und keine Telemetrie und sammelt nichts. Widgets sprechen direkt mit ihrer Quelle, und nur wenn du sie benutzt:

| Widget | Verbindet mit | Gesendet wird |
| --- | --- | --- |
| Wetter | open-meteo.com | die eingegebene Stadt und ihre Koordinaten |
| Nachrichten | rss.dw.com, trthaber.com | nichts über dich |
| Kurse | Yahoo Finance | das angezeigte Symbol |
| Spieleangebote | epicgames.com, steampowered.com | dein Land und deine Sprache |
| Latenz | 1.1.1.1 | ein Ping |
| Mail | dein eigener Mailanbieter | deine Adresse und dein App-Passwort, verschlüsselt übertragen |
| GIFs in Win+V | api.klipy.com, nur wenn du den GIF-Tab öffnest | deine Suchwörter und deine Sprache |
| Updates | github.com | nur beim Klick auf Prüfen |

## Selbst bauen

Du brauchst [Rust](https://rustup.rs) und [w64devkit](https://github.com/skeeto/w64devkit/releases) (dessen Ordner `bin` in den PATH aufnehmen). `rust-toolchain.toml` wählt die richtige Version.

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

Das Ergebnis ist `target\release\solis.exe`. Die Einstellungen liegen als Textdateien in `%USERPROFILE%\.solis`.

## Mitmachen

Fehlerberichte, Ideen und Korrekturen an Übersetzungen sind in den [Issues](https://github.com/canraenn9/solis/issues) willkommen. Jede Sprache ist eine Datei: `lang/<Code>/LC_MESSAGES/solis.po`.

## Lizenz

Solis ist freie Software unter der [GNU GPL v3.0](../../LICENSE). Du darfst es nutzen, untersuchen, ändern und weitergeben; verbreitete Versionen müssen unter derselben Lizenz offen bleiben. Hinweise zu den Bibliotheken stehen in [THIRD-PARTY.txt](../../THIRD-PARTY.txt).

Die Oberfläche wurde mit [Slint](https://slint.dev) erstellt.
