# nmerge

[English](../../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Deutsch** · [Français](README.fr.md) · [Español](README.es.md)

Ein Werkzeug zum Vergleichen von Dateien und Ordnern für Windows, macOS und Linux nach dem Vorbild von WinMerge.
Die Oberfläche ist mit [NSH](https://github.com/longbridge/nsh) gebaut, die Vergleichslogik ist eine eigene Rust-Bibliothek.

> Jeder Push wird bei GitHub unter Windows und macOS gebaut, getestet und gestartet. Das Programm ist noch jung und wenig im Alltag erprobt. Bitte wichtige Dateien sichern.

## Funktionen

- **Text**: zwei oder drei Bereiche, Unterschiede je Zeile und innerhalb der Zeile, Bearbeiten, Unterschiede kopieren, Rückgängig, Suchen und Ersetzen, Lesezeichen, verschobene Zeilen, Syntaxfarben, Patches und HTML-Berichte.
- **Drei-Wege-Zusammenführung**: automatisch, mit Konfliktdateien und eigenem Ergebnisbereich, in dem man je Konflikt eine Seite wählt.
- **Ordner**: zwei oder drei Ordner, 7 Vergleichsmethoden, Filter, 30 Spalten, Kopieren, Verschieben, Löschen und Umbenennen, umbenannte Dateien, Archive (zip, tar, 7z) als Ordner.
- **Tabellen**: CSV und TSV in Spalten, einzelne Spalten lassen sich ignorieren.
- **Bilder**: markierte Bereiche, Überlagern, Wischen, Zoom, Drehen, Animationen, SVG und in Bildern erkannter Text.
- **Binär**: Hexadezimal- und Zeichenansicht, Bearbeiten, Vorlagen, Kodieren und Dekodieren.
- **Webseiten**: Seiten nebeneinander und synchron, verglichen nach Text, Bildschirmfoto, Quelltext oder verwendeten Dateien.
- **Plugins**: Entpacker, Vorverarbeitung, Ausrichtung und Bearbeitungsskripte, auch mit eigenen Befehlen.

## Installation

Mit [Homebrew](https://brew.sh) unter macOS oder Linux:

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Mit [Chocolatey](https://chocolatey.org) unter Windows, in einem Administrator-Terminal:

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

Unter Ubuntu 24.04, Debian 13 oder neuer mit dem .deb-Paket:

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

Damit steht im Terminal auch der Befehl `nmerge` bereit. Oder ein Paket von [Releases](https://github.com/gokouten/nmerge/releases) herunterladen:

- **Windows**: entpacken und `nmerge.exe` starten. Sonst muss nichts installiert werden.
- **macOS**: entpacken und `nmerge.app` in den Ordner „Programme“ ziehen. Läuft auf Apple Silicon und Intel. Die App ist nicht mit einem Entwicklerzertifikat signiert und wird beim ersten Mal blockiert: einmal doppelklicken, dann in den Systemeinstellungen unter „Datenschutz & Sicherheit“ nach unten blättern und „Dennoch öffnen“ wählen.
- **Linux**: benötigt GTK 4, für Webseiten zusätzlich WebKitGTK 6.0.

### Aus dem Quelltext bauen

Benötigt Rust, unter Linux auch die Entwicklungspakete für GTK 4 (Ubuntu: `libgtk-4-dev clang`).

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## Sprache

Die Oberfläche folgt der Systemsprache. Unter Optionen > Allgemein lässt sich eine andere wählen.
(Ab Version 0.16; ältere Versionen gibt es nur auf Chinesisch.)

## Tastenkürzel unter macOS

Wie unter Windows mit Strg (Ctrl). Rückgängig, Ausschneiden, Kopieren, Einfügen und Alles auswählen gehen auch mit ⌘.
Unter Optionen > Tastenkürzel kann man Ctrl durch ⌘ ersetzen, Konflikte mit dem System sehen, einzelne Kürzel ändern und sie über iCloud Drive auf andere Macs übertragen.

## Befehlszeile

Schreibweise wie bei WinMerge, beginnend mit `-` oder `/`. Die wichtigsten:

| Option | Bedeutung |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | Unterordner einschließen; Filter; Methode (Full, Quick, Binary, Date, SizeDate, Size, Existence) |
| `-t Text` | Als Text, Table, Binary, Image oder Webpage vergleichen |
| `-wl`, `-wm`, `-wr` | Diese Seite schreibgeschützt öffnen |
| `-dl`, `-dm`, `-dr` | Beschreibung statt des Pfads anzeigen |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | Zeile, Spalte und Bereich, in dem der Cursor startet |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | Was ignoriert wird; bleibt als Einstellung erhalten |
| `-e`, `-x`, `-xq` | Beenden mit einem Esc; beenden, wenn alles gleich ist (mit oder ohne Meldung) |
| `-s`, `-sw`, `-s-` | Laufendes Fenster benutzen (muss ebenso gestartet sein); warten, bis es geschlossen wird; immer ein neues öffnen |
| `-al`, `-am`, `-ar` | Nach dem Vergleich von drei Dateien automatisch nach links, in die Mitte oder nach rechts zusammenführen |
| `-or`, `-o` | Bericht schreiben; Ziel für das Ergebnis |
| `-noninteractive -enableexitcode` | Keine Fenster; Rückgabewert 0 gleich, 1 verschieden, 2 Fehler |
| `-unpacker`, `-prediffer` | Zu verwendende Plugins |
| `-noprefs`, `-cfg name=value`, `-inifile file` | Gespeicherte Einstellungen nicht verwenden; eine ändern; Einstellungen in dieser Datei ablegen |

## Was noch fehlt

- Mehrseitige Bilder lassen sich nicht im eigenen Format speichern. EMF und WMF werden nicht unterstützt.
- Der Binärvergleich kann keine Datenträger direkt öffnen.
- Plugins von WinMerge (`.sct`, `.dll`) funktionieren nicht.
- Graue Menüpunkte sind WinMerge-Funktionen, die es hier noch nicht gibt.

Alle Funktionen, die Filtersyntax und der Aufbau des Quelltexts stehen in den [ausführlichen Notizen](../details.zh-CN.md) (Chinesisch).

## Lizenz

Es wurden kein Code, keine Symbole und keine Übersetzungen aus WinMerge (GPL) übernommen. Symbole und Texte sind eigene Arbeit.
Es gibt noch keine Lizenzdatei, alle Rechte sind vorbehalten. Eine Lizenz folgt möglicherweise später.
