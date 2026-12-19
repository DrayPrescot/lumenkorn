<div align="center">

<img src="../site/img/hero.webp" alt="Grünes Polarlicht am Nachthimmel über Island" width="900">

<sub><code>DSC08794.ARW · ISO 3200 · 28 mm · f/2,8 · 2,5 s · Island · Entwickelt in Lumenkorn</code></sub>

<br>

<img src="../src-tauri/icons/128x128.png" width="72" alt="Lumenkorn-Symbol">

# Lumenkorn

## Deine Fotos. Auf deinem PC.

Lumenkorn verwaltet deine Fotosammlung und entwickelt RAW-Dateien. Alles läuft auf deinem Computer,
auch die KI. Du brauchst kein Konto und kein Abo.

**[Für Windows herunterladen](https://lumenkorn.com/de/anleitung)** · [Website](https://lumenkorn.com/de/) · [English](../README.md)

**Getestet mit über 80.000 eigenen Fotos** · Kostenlos und quelloffen (GPL-3.0) · Windows 10 und 11 · Linux aus dem Quellcode

<a href="https://lumenkorn.com/de/#trailer"><img src="../site/img/poster-de.webp" alt="Standbild aus dem Trailer: ein Tukan, der Hintergrund per KI-Maske in Schwarzweiß. Öffnet den Trailer auf der Website." width="900"></a>

<sub>Trailer auf der Website ansehen · 1:14</sub>

</div>

## Vier Fälle, in denen Lumenkorn ins Internet geht

Mehr gibt es nicht. Deine Fotos, der Katalog, deine Bearbeitungen und alle KI-Ergebnisse bleiben auf
deinem Rechner. Konto, Cloud und Nutzungsstatistik gibt es nicht.

| Fall | Wohin | Was passiert |
|---|---|---|
| **Update-Prüfung** | `GitHub` | Kurz nach dem Start fragt Lumenkorn einmal, ob es eine neue Version gibt. GitHub erfährt dabei deine IP-Adresse. |
| **KI-Downloads** | `GitHub`, `Hugging Face`, `OpenCV`, `PyPI` | Nur wenn du auf den Knopf dafür klickst. Über deine Fotos wird dabei nichts gesendet. |
| **Karte und Ortsnamen** | `tile.openstreetmap.org`, `nominatim.openstreetmap.org` | Für die Ortsnamen werden die Koordinaten deiner Fotos gesendet, auf etwa 100 m gerundet und je Ort gebündelt. Bei einer neuen Installation ist das aus; du schaltest es unter Einstellungen → Allgemein → Karte und Ortsnamen ein und dort auch wieder ab. |
| **Nextcloud** | Dein eigener Server | Nur wenn du sie selbst verbindest und die Exporte oder Originale eines Projekts hochlädst. Die Daten gehen nur an den Server, den du einträgst. |

Alles genau nachlesen: [Datenschutz](https://lumenkorn.com/de/datenschutz).

## Von der Speicherkarte bis zum Fotobuch

[1 Einlesen](#1--5-einlesen) · [2 Aussortieren](#2--5-aussortieren) · [3 Entwickeln](#3--5-entwickeln) · [4 Finden](#4--5-finden) · [5 Zeigen](#5--5-zeigen)

### 1 / 5 Einlesen

**Deine Ordner bleiben, wie sie sind.** Du fügst Ordner hinzu, Lumenkorn liest sie an Ort und Stelle
und baut daraus einen Katalog. Kopiert wird nur, wenn du von einer Speicherkarte importierst, und
jede Kopie wird Byte für Byte geprüft. Benennst du Dateien um oder verschiebst sie, erkennt Lumenkorn
sie am Inhalt wieder. [Mehr](#bibliothek)

<img src="../site/img/library-v2.webp" alt="Bibliothek mit Tierfotos aus einem Zoo, ein Pinguin ausgewählt, rechts seine Aufnahmedaten" width="900">

### 2 / 5 Aussortieren

**Schnell zu den Fotos, die bleiben.** Der Aussortier-Assistent schlägt vor, was weg kann: aus Serien
die schwächeren Fotos, unscharfe Fotos, geschlossene Augen, stark falsch belichtete und versehentlich
ausgelöste Fotos. Du prüfst die Vorschläge, abgelehnt wird nur, was du anhakst. [Mehr](#aussortieren)

### 3 / 5 Entwickeln

**Das Original bleibt unberührt.** Gespeichert werden nur deine Einstellungen, die Originaldatei
bleibt unverändert. Für RAW-Dateien folgt Lumenkorn dem szenenbezogenen Ablauf von darktable. Masken
für Himmel, Hauptmotiv, Personen und Tiere brauchen nur einen Klick. Neue Lampen setzt du mit
Schatten und beliebiger Farbe ins Foto, und Hautunreinheiten in Porträts entfernt Lumenkorn
automatisch. [Mehr](#entwickeln-non-destruktiv) · [Masken](#masken-lokale-anpassungen) ·
[Neubelichtung](#neubelichtung)

<img src="../site/img/before.webp" alt="Eisvogel auf einem Ast vor der Bearbeitung: flau und matt" width="49%"> <img src="../site/img/after.webp" alt="Dasselbe Foto nach der Bearbeitung: warme, klare Farben" width="49%">

<sub>Vorher · Nachher</sub>

<img src="../site/img/mask-v2.webp" alt="Eisvogel mit einer KI-Maske ausgewählt, rot angezeigt, rechts die Regler der Maske" width="900">

### 4 / 5 Finden

**Such nach dem, was zu sehen ist.** Wer „Berge“ eingibt, bekommt Berge, auch wenn die Fotos nie
verschlagwortet wurden. Die Modelle dafür lädst du einmal herunter, danach rechnen sie offline. Die
Karte zeigt deine Aufnahmeorte und lässt sich komplett abschalten. [KI-Funktionen](#ki-funktionen) ·
[Karte](#karte)

<img src="../site/img/search-v2.webp" alt="Die Suche nach „Berge“ findet Fotos vom Fuji im Abendlicht" width="49%"> <img src="../site/img/map-v2.webp" alt="Karte von Japan mit gebündelten Markierungen für die Fotos einer Reise" width="49%">

### 5 / 5 Zeigen

**Vom Urlaub zum Fotobuch.** Du wählst ein Thema und ein Format, Lumenkorn sucht die Fotos aus und
verteilt sie in zeitlicher Reihenfolge auf die Seiten, und du speicherst ein druckfertiges PDF. Die
Diashow wechselt die Fotos im Takt deiner Musik und lässt sich als MP4-Video speichern.
[Fotoalbum](#fotoalbum) · [Diashow](#diashow)

<img src="../site/img/album-de.webp" alt="Fotoalbum mit Vögeln aus Costa Rica, eine Doppelseite" width="49%"> <img src="../site/img/slideshow-map-de.webp" alt="Schlusskarte einer Diashow: eine Italienreise von Venedig bis Neapel mit Route und einer Stecknadel für jeden Ort" width="49%">

## Über Lumenkorn

Lumenkorn ist gedacht als Ersatz für Lightroom Classic: Fotos und Bearbeitungen bleiben auf der
eigenen Platte. Die KI-Funktionen nutzen offene Modelle, die einmal heruntergeladen werden und danach
offline auf Prozessor oder Grafikkarte rechnen.

Lumenkorn ist in Rust geschrieben, die Oberfläche in Svelte, zusammengehalten von Tauri 2. Es läuft
unter Windows und Linux; für Android ist der Code vorbereitet. Bildbearbeitung und KI nutzen die
Grafikkarte (AMD, NVIDIA, Intel) über DirectX 12 bzw. Vulkan.

**Mit KI entwickelt:** Ein großer Teil des Codes von Lumenkorn ist mit einem KI-Assistenten
entstanden. Was das Programm können soll und ob eine Änderung gut genug ist, entscheidet ein
Mensch, und jede Version wird vor dem Erscheinen an echten Fotos ausprobiert. Fehler können
trotzdem drinstecken. Sichere deshalb deine Fotos und den Katalog, bevor du Lumenkorn auf deine
ganze Sammlung loslässt.

**Installer:** Den aktuellen Stand von `main` gibt es immer als Windows-MSI (deutsch und englisch)
unter [Releases → nightly](https://github.com/DrayPrescot/lumenkorn/releases/tag/nightly). Er wird
nach jedem Push neu gebaut, sobald alle Prüfungen grün sind, und lässt sich über den alten
installieren. Die MSI ist nicht signiert, deshalb fragt Windows SmartScreen beim ersten Start nach
(„Weitere Informationen“ → „Trotzdem ausführen“).

**Updates:** Kurz nach dem Start schaut Lumenkorn einmal auf GitHub nach einer neueren Version. Gibt
es eine, zeigt es, was neu ist, und fragt: **Jetzt installieren** lädt sie, prüft die Signatur,
installiert und startet neu; **Später** fragt beim nächsten Start wieder. Katalog und Bearbeitungen
bleiben erhalten. Updates kommen aus den Versions-Releases, nicht aus *nightly*.

**Inhalt:** [Bibliothek](#bibliothek) · [Entwickeln](#entwickeln-non-destruktiv) ·
[Karte](#karte) · [Masken](#masken-lokale-anpassungen) · [KI-Funktionen](#ki-funktionen) · [KI-Agenten](#ki-agenten-mcp) ·
[Zusammenfügen](#bilder-zusammenfügen) · [Tastenkürzel](#tastenkürzel) ·
[So funktioniert Lumenkorn](#so-funktioniert-lumenkorn) · [Technik](#technik) ·
[Open-Source-Projekte](#genutzte-open-source-projekte) · [Entwickeln am Code](#entwickeln-am-code)

## Sprache

Die Oberfläche gibt es auf Deutsch und Englisch. Lumenkorn folgt der Systemsprache; umschalten
lässt sie sich unter **Einstellungen → Allgemein** (unten links in der Seitenleiste). Auch Meldungen aus dem Hintergrund und neu vergebene
KI-Schlagworte folgen der Sprache. Schon vergebene Schlagworte bleiben, „Einstellungen → KI → Alle neu analysieren“
vergibt sie in der neuen Sprache neu.

## Bibliothek

- **Ordner statt Import.** Du fügst einen Ordner hinzu, Lumenkorn liest ihn ein. Nichts wird
  kopiert, verschoben oder verändert.
- **Import von der Speicherkarte** (Strg+Umschalt+I oder der Pfeil neben „Ordner“): Fotos im
  Vorschauraster nach Tagen oder einzeln auswählen. Lumenkorn kopiert sie nach
  `Ziel\JJJJ\JJJJ.MM.TT[_Anlass]` und benennt sie `JJJJMMTT_HHMMSS_Nummer` – Aufnahmezeit aus
  dem EXIF, Nummer aus dem Dateinamen der Kamera (`DSC07869.ARW` wird `…_7869.ARW`). RAW und
  JPEG mit gleichem Namen sowie `.xmp` behalten denselben Namen. Schon importierte Fotos werden
  erkannt. Jede Kopie wird Byte für Byte geprüft; erst danach lassen sich die Originale auf
  Wunsch von der Karte löschen.
- **Kamerauhr korrigieren:** Ging die Uhr einer Kamera falsch, etwa auf Reisen noch auf der Zeit
  daheim, verschiebt „Korrigieren …“ neben „Uhrzeit“ im Import-Dialog die Aufnahmezeit je Kamera
  vor dem Kopieren. Ordner, Dateinamen und die Zeitangaben in den Kopien (EXIF, XMP) bekommen
  die richtige Zeit; die Dateien auf der Karte bleiben unverändert. „Schätzen“ ermittelt die
  Abweichung aus Fotos mit Ort, die schon in der Bibliothek sind, etwa denen vom Handy.
- **Live-Abgleich.** Eine Dateiüberwachung meldet neue, geänderte und gelöschte Dateien. Lumenkorn
  sammelt die Meldungen 1,5 Sekunden lang und prüft dann nur die gemeldeten Pfade, nicht den ganzen
  Ordner. Bei 50 000 Fotos auf einem NAS macht das einen großen Unterschied. Vollständig
  abgeglichen wird beim Start und wenn das System Ereignisse verliert.
- **Umbenennen und Verschieben** außerhalb der App erkennt Lumenkorn am Inhalts-Hash der Datei.
  Bewertung, Schlagworte und Bearbeitungen bleiben am Bild.
- **Im Explorer oder Finder gelöscht** oder aus der Bibliothek verschoben: Das Foto verschwindet
  aus allen Ansichten, auch aus Personen. Bewertung, Schlagworte, Gesichter und Bearbeitung bleiben
  30 Tage im Katalog; wer das Foto aus dem Papierkorb zurückholt oder zurückschiebt, hat alles
  wieder. Danach geht es aus dem Katalog. Fotos auf einer nicht angesteckten Platte bleiben.
- **Neue Ordner** erscheinen sofort im Ordnerbaum, auch leere. Übersprungene Dateien (z. B. HEIC vom
  Handy) und nicht lesbare Einträge meldet Lumenkorn nach dem Abgleich.
- **Projekte** bündeln beliebig viele Ordner, auch von verschiedenen Laufwerken. Mehrere Ordner in
  der Seitenleiste mit Strg- oder Umschalt-Klick wählen, dann Rechtsklick → „Zu … hinzufügen“ oder
  „Neues Projekt aus diesen Ordnern“. Pro Ordner lässt sich festlegen, ob Unterordner dazugehören.
- **Formate:** JPEG, PNG, TIFF (8, 16 und 32 Bit), WebP, OpenEXR und RAW (NEF, CR2, CR3, ARW, RAF,
  DNG, ORF, RW2, PEF und weitere, die rawler kennt). Sehr große Bilder wie Panoramen mit mehreren
  hundert Megapixeln werden nacheinander geladen und für die Vorschau schon beim Einlesen verkleinert.
- **Thumbnails:** Unbearbeitete RAWs zeigen das eingebettete Kamera-JPEG, bearbeitete Fotos ihre
  Bearbeitung.
- **Raster** im Blocksatz mit echten Seitenverhältnissen, Einzelansicht mit Filmstreifen. Der
  Filmstreifen reicht über alle Fotos der Ansicht; das Mausrad scrollt ihn seitwärts.
- **Suche** über Dateiname, Ordner, Kamera, Objektiv, Schlagworte, Personen und Ortsnamen, oder nach Bildinhalt
  (KI). Teilwörter genügen („sonnen“ findet „Sonnenuntergang“), Groß- und Kleinschreibung und
  Akzente spielen keine Rolle. Dazu Filter nach Mindestbewertung und Sortierung.
- **Filter:** Der Knopf „Filter“ in der Werkzeugleiste zeigt nur bearbeitete oder nur
  unbearbeitete Fotos und listet die Formate der Ansicht (ARW, CR3, JPEG, PNG …) mit ihrer Anzahl,
  getrennt nach RAW und anderen Formaten; JPG und JPEG zählen als ein Typ. Der Filter gilt in der
  Bibliothek und beim Entwickeln (Filmstreifen), zusammen mit Suche und Sternen.
- **Statistik:** Der Knopf „Statistik“ über dem Raster wertet die Fotos der Ansicht aus (Ordner,
  Projekt, Person, mit allen Filtern): Kameras, Objektive, Brennweite, Blende, Belichtungszeit,
  ISO, Aufnahmen je Monat oder Jahr, Tageszeit, Schlagworte, Personen, Länder, Dateitypen und
  Bewertung, dazu der Anteil von RAW, bearbeiteten Fotos und Fotos mit Ort. Ein Klick
  auf eine Kamera, ein Objektiv, Schlagwort, eine Person, ein Land oder einen Dateityp filtert
  danach, und die Statistik rechnet für diese Fotos neu.
- **Seitenleiste:** „Projekte“, „Personen“ und „Ordner“ lassen sich per Klick auf die Überschrift
  einklappen.
- **Breite der Leisten:** Seitenleiste und rechte Leiste werden am Rand breiter oder schmaler
  gezogen, ein Doppelklick stellt die Breite zurück. Entwickeln und Info merken sich ihre eigene
  Breite.
- **Unterordner:** Rechtsklick auf einen Ordner → „Unterordner einbeziehen“ nimmt seine Unterordner
  aus der Bibliothek oder wieder auf. Ob Unterordner standardmäßig dazugehören, steht unter
  Einstellungen → Ordner. Fotos ausgeschlossener Ordner verschwinden aus Raster, Ordnerbaum, Suche
  und Statistik; Bewertungen und Bearbeitungen bleiben im Katalog und sind wieder da, sobald die
  Unterordner wieder dazugehören.
- **Metadaten:** Im Info-Bereich unter „Metadaten“ → „Bearbeiten“: Titel, Beschreibung, Autor,
  Urheberrecht, Aufnahmezeit (festlegen oder bei mehreren Fotos verschieben), Kamera, Objektiv,
  Brennweite, Blende, Belichtungszeit und ISO, für ein oder viele Fotos. Gespeichert im Katalog und
  in einer XMP-Datei neben dem Foto (`foto.xmp` bzw. eine vorhandene `foto.ext.xmp`); XMP-Dateien
  anderer Programme werden ergänzt, nicht ersetzt. Das Foto selbst bleibt unverändert. Jedes Feld
  lässt sich auf den Wert aus der Datei zurücksetzen; Titel, Beschreibung und Autor sind durchsuchbar.
- **Nextcloud:** Rechtsklick auf ein Projekt → „Zu Nextcloud hochladen …“ lädt seine exportierten
  Bilder oder alle seine Fotos als Originale (ohne abgelehnte) in einen Ordner deiner Nextcloud
  und teilt ihn als Link, auf Wunsch mit Passwort und
  Ablaufdatum. Ein erneutes Hochladen überträgt nur neue und geänderte Dateien, der Link bleibt
  derselbe; Dateien, die es im Projekt nicht mehr gibt, lassen sich entfernen. Verbinden unter
  Einstellungen → Nextcloud: Du meldest dich im Browser an, Lumenkorn bekommt ein eigenes
  App-Passwort, das im Anmeldespeicher des Systems liegt (Windows-Anmeldeinformationsverwaltung,
  unter Linux der Schlüsselbund über Secret Service) und sich in Nextcloud
  jederzeit widerrufen lässt. Gezählt werden alle Exporte der Fotos des Projekts, auch solche in
  einen festen Zielordner, und ältere Exporte in den Export-Ordnern seiner Ordner.
- **Umbenennen:** Fotos auswählen, dann F2 oder Rechtsklick → „Umbenennen …“. Ein Muster wie
  `{yyyy}{mm}{dd}_{hh}{min}{ss}_{n}` mit Datum, Uhrzeit, Nummer, Kamera, Objektiv, Ordner und altem
  Namen; die Vorschau zeigt jeden neuen Namen und Konflikte. Nichts wird überschrieben,
  XMP-Dateien wandern mit, RAW+JPEG-Paare behalten einen gemeinsamen Namen.

### Vergleichen und Zoomen

- **Vergleich:** Mehrere Fotos auswählen, dann Taste C, Enter oder Rechtsklick → „Groß nebeneinander
  vergleichen“ (auch im Entwickeln). Bis zu 12 Fotos stehen nebeneinander, mit gekoppeltem Zoom: Zoomen
  und Verschieben wirkt auf alle an derselben Bildstelle. Unten liegt der Filmstreifen; ein Klick
  ersetzt das hervorgehobene Foto, Strg-Klick nimmt eines hinzu oder heraus.
- **Zoom:** Scrollrad (zum Mauszeiger hin), Strg + / −, Strg 0, Z oder Doppelklick (Einpassen ↔ 100 %).
  100 % heißt ein Bildpixel pro Bildschirmpixel, auch auf HiDPI-Bildschirmen. Beim Hineinzoomen lädt
  Lumenkorn das Foto in voller Auflösung nach; im Entwickeln wird nur der sichtbare Ausschnitt aus der
  vollen Auflösung neu gerechnet.

### Aussortieren

- **X** lehnt das Foto ab, **Umschalt+X** lehnt ab und springt zum nächsten. In Einzelansicht,
  Vergleich und Entwickeln wirken Bewertung und Markierung nur auf das groß gezeigte Foto.
- Sind in der Ansicht Fotos abgelehnt, zeigt die Werkzeugleiste „N abgelehnt“. Ein Klick (oder
  Strg+Entf) öffnet die Rückfrage mit Vorschau, Anzahl und Gesamtgröße.
- Gelöscht wird in den Papierkorb des Systems, wahlweise endgültig. Mit der Datei verschwinden
  XMP-Begleitdateien, Katalogeintrag, Bearbeitungen, Masken, Entrauschungen, Reparaturen,
  Vorschauen und Gesichter. Dateien, die sich nicht löschen lassen, bleiben im Katalog und werden
  gemeldet.
- **Aussortier-Assistent** (Rechtsklick auf Ordner oder Projekt → „Aussortieren …“): schlägt vor, was weg kann – aus
  Serien die schwächeren Fotos (je nach Größe bleiben die schärfsten 3 bis 5), unscharfe Fotos,
  geschlossene Augen, stark falsch belichtete und versehentlich ausgelöste Fotos. Die Schärfe wird
  innerhalb der Serie verglichen, ein Porträt mit unscharfem Hintergrund gilt also nicht als
  unscharf; ein einzelnes Foto nur, wenn es deutlich daneben liegt. Die Augen prüft Face Mesh
  (braucht die Gesichtserkennung und die KI-Masken für Personen), versehentliche Fotos erkennt
  CLIP. Du gehst Vorschläge und Grenzfälle durch und stellst die Strenge ein (vorsichtig, normal,
  streng); als abgelehnt markiert wird nur, was angehakt ist. Fotos mit Sternen, Pick-Markierung
  oder Bearbeitung schlägt er nie vor. Der Assistent lernt aus deinen Entscheidungen und aus
  Ablehnungen, die du später wieder aufhebst, außerdem aus dem, was du ohne ihn entscheidest:
  Fotos, die du selbst ablehnst, mit Pick markierst oder mit Sternen bewertest. Das zählt weniger,
  weil er den Grund dann nur vermuten kann. Gelernt wird je Grund und erst, wenn genug zusammenkommt
  (`aussortieren.json` im Datenordner, zurücksetzen unter Einstellungen → Aussortieren).

## Karte

Der Reiter **Karte** (Taste M, neben Bibliothek und Entwickeln) zeigt die Fotos der aktuellen
Ansicht (Ordner, Projekt, Person, Suche, Filter) als gruppierte Markierungen auf einer
OpenStreetMap-Weltkarte. Ein Klick auf eine Markierung oder Gruppe wählt diese Fotos im
Filmstreifen darunter aus (Strg fügt zur Auswahl hinzu); Gruppen zoomen hinein.

- **GPS-Daten** von Kamera oder Handy (EXIF) liest Lumenkorn beim Einlesen. Für Fotos, die schon im
  Katalog sind, werden sie einmalig im Hintergrund nachgetragen.
- **Ort setzen:** Fotos im Filmstreifen auswählen, dann über der Karte nach einem Ort suchen
  (z. B. „München“), Enter drücken, ein Ergebnis wählen und „Für N Fotos übernehmen“ anklicken; oder
  die Fotos auf die Karte ziehen; oder Rechtsklick auf die Karte → „N ausgewählte Fotos
  hierher“. „Ort entfernen“ löscht ihn wieder. Fotos mit Ort zeigen im Filmstreifen eine kleine
  Stecknadel.
- **Ortsnamen:** Jeder Ort bekommt einen Namen wie „München, Bayern, Deutschland“ (Ort, Region,
  Land), immer in lateinischer Schrift (für Japan etwa der englische oder romanisierte Name statt
  Kanji). Die Bibliothekssuche findet ihn, „Ubud“ liefert also die Fotos von dort. Der Infobereich
  zeigt den Namen (bis er bekannt ist: die Koordinaten) mit einem Link zur Karte.
- **Gespeichert** werden selbst gesetzte Orte nur im Katalog. Die Dateien bleiben unverändert, und
  ein erneutes Einlesen überschreibt keinen von Hand gesetzten Ort.
- **Orte vorschlagen …** (Knopf über der Karte) gibt Fotos ohne Ort den Ort eines Fotos mit Ort
  (etwa vom Handy), das wenige Minuten davor oder danach entstand. Das gilt für die Fotos der
  Ansicht oder die ausgewählten, läuft nur auf Klick, und gespeichert wird erst, was du anhakst
  und bestätigst. Geht die Kamerauhr falsch, schätzt Lumenkorn die Abweichung je Kamera aus den
  Zeiten beider, oder du gibst sie selbst ein.
- **Internet:** Karte und Ortsnamen brauchen eine Verbindung, siehe
  [Daten und Arbeitsspeicher](#daten-und-arbeitsspeicher).

## Entwickeln (non-destruktiv)

Taste **D** oder „Entwickeln“ oben. Die Originaldatei wird nie verändert. Gespeichert wird nur der
Parametersatz der Bearbeitung, automatisch nach jeder Änderung.

Der Reiter **Basis** enthält von oben nach unten:

- **Auto** (Strg+U): stellt Belichtung, Kontrast, Lichter, Tiefen, Weiß, Schwarz und Dynamik so
  ein, dass das Foto ausgewogen aussieht. Lumenkorn entwickelt dafür eine kleine Kopie mit der
  echten Pipeline und bringt Regler für Regler auf ein Ziel: mittlere Helligkeit, keine neu
  ausgefressenen Lichter, sichtbare Tiefen, voller Tonwertumfang. Nachtaufnahmen und Motive mit
  großen hellen Flächen (Schnee, Himmel) werden nur wenig aufgehellt. Strg+Z macht es rückgängig.
- **Auto nach deinem Stil:** Auto lernt aus deinen Bearbeitungen, wie du von seinen Vorschlägen
  abweichst, getrennt nach Kamera und RAW/JPEG. Für jedes bearbeitete Foto rechnet Lumenkorn im
  Hintergrund aus, was Auto vorgeschlagen hätte, und merkt sich die Abweichung zu deinem Ergebnis.
  Ab etwa 10–20 Fotos je Kamera gibt es einen festen Ausgleich (z. B. „Schwarz −12“), ab etwa 50
  einen, der von der Helligkeit des Fotos abhängt, ab etwa 300 einen nach ähnlichen Motiven
  (über die CLIP-Bildmerkmale). Ein Regler wird erst angepasst, wenn das nachweislich näher an
  deinen Ergebnissen liegt: Jedes Foto wird ohne sich selbst vorhergesagt, nur Regler, die besser
  sind als das normale Auto, werden genutzt. Neuere Bearbeitungen zählen mehr. Alles bleibt auf
  dem Rechner (`stil.json` im Datenordner); unter **Einstellungen → Entwickeln** siehst du, was gelernt ist,
  und kannst das Lernen ausschalten oder zurücksetzen.
- **Schwarzweiß** (V), gleich neben Auto: wandelt das Foto in Graustufen um. Die Umwandlung kommt
  nach HSL und den lokalen Anpassungen. Die HSL-Luminanz wird so zum Grau-Mix (Blau dunkler gibt
  einen dramatischen Himmel), und Masken färben das Bild nicht wieder ein. Color Grading wirkt
  danach und tont das Schwarzweißbild, etwa kühle Tiefen und warme Lichter oder Sepia.

- **Histogramm** über den Reglern, mit dem Anteil reiner Schwarztöne und ausgebrannter Lichter.
  Ein Schalter darunter zeigt stattdessen die **RGB-Parade** wie in DaVinci Resolve: Rot, Grün und
  Blau nebeneinander, von links nach rechts wie im Bild, unten dunkel, oben hell. So sieht man, wo
  im Bild ein Farbstich sitzt. Die Wahl bleibt gespeichert. Am unteren Rand zieht man Histogramm
  oder Parade höher.
- **Weißabgleich:** Bei RAWs Temperatur in Kelvin (2000–25000 K, ausgehend vom
  Kamera-Weißabgleich) und Tönung; bei JPEGs und anderen fertigen Bildern relativ zur Aufnahme.
  „Automatisch“ schätzt die Lichtfarbe und stellt sie neutral.
- **Enter** löst im Entwickeln den Fokus von einem Regler, damit die Pfeiltasten wieder durch den
  Filmstreifen blättern; beim Zuschneiden übernimmt Enter den Zuschnitt.
- **Licht:** Belichtung, Kontrast, Lichter, Tiefen, Weiß, Schwarz. Lichter und Tiefen wirken auf die
  helle bzw. dunkle Bildhälfte bis in die Mitteltöne, Weiß und Schwarz nur auf die Enden der Skala
  (Weiß- und Schwarzpunkt) – die Mitteltöne bleiben dabei nahezu, wo sie sind.
- **Farbe:** Dynamik, Sättigung.
- **Details:** Klarheit, Schärfen, **Dunst entfernen** und die KI-Rauschreduzierung. Dunst entfernen
  schätzt den Dunst nach dem Dark-Channel-Verfahren, aber mit neutraler Dunstfarbe. Farben behalten
  so ihren Ton, statt ins Blaue oder Gelbe zu kippen; die verlorene Helligkeit wird in den
  Mitteltönen zurückgegeben. Negative Werte fügen Dunst hinzu.
- **HSL:** Farbton, Sättigung und Luminanz für acht Farbbereiche, gerechnet in Oklch mit weichen
  Übergängen. Graue Flächen bleiben bei Farbton und Luminanz unberührt (Blau abdunkeln dunkelt keine
  grauen Wolken ab). Mit der **Pipette** auf eine Farbe im Bild klicken und nach oben oder unten
  ziehen; verstellt werden die getroffenen Bereiche anteilig.
- **Color Grading:** Farbräder für Tiefen, Mitteltöne, Lichter und Global wie in Lightroom. Ziehen
  setzt Farbton und Sättigung, Doppelklick setzt ein Rad zurück. Dazu Luminanz je Bereich,
  Überblenden und Abgleich. Die Tönung macht nichts heller oder dunkler, Schwarz und Weiß bleiben
  neutral.
- **Gradationskurve** (unter Color Grading), wie die RGB-Kurve in darktable: eine Kurve für RGB
  und je eine für Rot, Grün und Blau, dahinter das Histogramm des Kanals. Klicken setzt einen
  Punkt (bis zu 16), Ziehen verschiebt ihn, Doppelklick entfernt ihn. Die Punkte verbindet ein
  monotoner Spline, die Kurve schwingt zwischen ihnen also nicht über. „Farben erhalten“
  (Standard) wendet die RGB-Kurve auf die Helligkeit an, Farbton und Sättigung bleiben; aus wirkt
  sie wie in Lightroom auf jeden Kanal, mehr Kontrast macht dann auch die Farben kräftiger.
- **Objektiv:** Die **Objektivkorrektur** ist für RAWs standardmäßig an und entfernt
  Verzeichnung, Farbsäume und Vignettierung. Die Daten kommen aus dem RAW selbst (Sony
  schreibt sie in jedes ARW, Panasonic die Verzeichnung in jedes RW2, DNG-Dateien enthalten sie
  oft) oder aus der [Lensfun](https://lensfun.github.io/)-Datenbank mit rund 1 500 Objektiven,
  auch den fest eingebauten von Kompakt- und Bridgekameras. Verzeichnung und
  Farbsäume nimmt Lumenkorn bevorzugt aus der Kamera, weil sie genau für Brennweite und Fokus
  der Aufnahme gelten; die Vignettierung bevorzugt aus Lensfun, weil Sony sie mit seinen Daten
  nur teilweise ausgleicht. Unter dem Schalter steht, woher die Daten kommen. Damit keine
  leeren Ränder entstehen, wird minimal vergrößert. Bearbeitungen von vor dieser Funktion, die
  Pinsel- oder KI-Masken enthalten, bleiben ohne Korrektur, damit die Masken nicht verrutschen.
- **Schnappschüsse** halten einen Stand fest, zu dem man später zurückkehren kann.
- **Auf Original zurücksetzen …** ganz unten verwirft nach einer Rückfrage alle Bearbeitungen des
  Fotos: Regler, Masken, Reparaturen, Rauschreduzierung und Zuschnitt. Schnappschüsse bleiben,
  Strg+Z macht es rückgängig, solange das Foto offen ist.

Weitere Reiter:

- **Masken:** lokale Anpassungen, siehe unten.
- **Reparatur:** Störendes mit KI entfernen, Hautunreinheiten in Porträts ausbessern.
- **Licht:** neue Lampen ins Foto setzen und das vorhandene Licht abdunkeln, siehe „Neubelichtung“.
- **Zuschnitt:** Zuschneiden mit Drittel-Raster und festen Seitenverhältnissen (Original, 1:1, 4:5,
  3:2, 16:9, per ⇄ hoch oder quer), Geraderichten bis ±45° ohne leere Ecken, mit **Auto**: Lumenkorn
  sucht Horizont und gerade Kanten und schlägt die Korrektur vor. **Perspektive** senkrecht und
  waagerecht richtet stürzende Linien auf, etwa bei Gebäuden von unten. Mit **Linien** zieht man bis
  zu vier Hilfslinien entlang von Kanten, die senkrecht oder waagerecht stehen sollen: Eine Linie
  richtet das Bild gerade, zwei senkrechte bestimmen zusätzlich die senkrechte Perspektive, zwei
  waagerechte die waagerechte. Die Linien bleiben beim Nachregeln sichtbar; Rechtsklick entfernt eine.
  Drehen und Spiegeln. Taste R öffnet den Reiter, Enter übernimmt, Esc bricht ab.

Außerdem:

- **RAW-Details:** Die RAW-Entwicklung folgt dem Standard-Ablauf von darktable 5.0 (szenenbezogen,
  mit Sigmoid), Lichter-Rekonstruktion und RCD auf dem Stand von darktable 5.6: Bayer-Sensoren
  werden mit RCD demosaikt, Fujifilm X-Trans mit Markesteijn (ein Durchgang, wie bei darktable).
  Wie darktable ab 5.4 gleicht die Belichtung den Lichterschutz der Kamera aus (Canon Auto Lighting
  Optimizer, Fujifilm DR200 und DR400 außer bei den EXR-Kompakten, Nikon HLG, Olympus Gradation, Pentax
  Dynamikbereichserweiterung): Diese Modi belichten bis zu zwei Blenden knapper, Lumenkorn liest
  die Einstellung aus den Herstellerdaten. Bearbeitungen von vor Version 1.2.12 bleiben, wie sie
  waren. Danach folgt eine Eingangsschärfung in Sensorauflösung, wie
  Lightroom sie standardmäßig anwendet: nur auf der Helligkeit, ohne Säume, mit einer Schwelle, die
  sich nach dem gemessenen Rauschen richtet.
- **Vorher/Nachher:** „Original zeigen“ oben in der Leiste (Klick schaltet um, gedrückt halten zeigt
  kurz) oder Taste `\`.
- **Werte per Tastatur:** Tab springt von Regler zu Regler, der Wert ist markiert und kann
  überschrieben werden. Enter übernimmt, Esc verwirft, ↑/↓ ändern schrittweise (Umschalt ×10).
  Doppelklick auf einen Regler setzt ihn zurück.
- **Verlauf** mit Strg+Z / Strg+Umschalt+Z.
- **Einstellungen übertragen:** Strg+Umschalt+C kopiert die Basis-Einstellungen, Strg+Umschalt+V
  fügt sie auf alle ausgewählten Fotos ein (auch per Rechtsklick). Masken, Reparaturen,
  Rauschreduzierung und Zuschnitt des Zielfotos bleiben unberührt.
- **Presets:** Rechtsklick auf ein Foto → „Neues Preset aus diesem Foto …“ speichert seine
  Bearbeitung unter einem Namen; dabei wählst du, was dazugehört (Weißabgleich, Licht, Farbe, HSL,
  Color Grading, Details, Masken ohne KI-Masken, Zuschnitt und Drehen). „Preset anwenden“ im selben
  Menü wendet es auf alle ausgewählten Fotos an; in Entwickeln zeigt das Überfahren eines Presets
  vorher seine Wirkung am offenen Foto. „Presets verwalten …“ benennt um und löscht.
- **Export** als JPEG, 16-Bit-TIFF, PNG oder DNG, auch mehrere Formate auf einmal, optional
  verkleinert, im Hintergrund. DNG wird wie in Lightroom leicht verlustbehaftet gespeichert
  (linear, JPEG-komprimiert) und enthält wahlweise das bearbeitete Foto oder die Bilddaten des
  Originals ohne Bearbeitung. Standardziel ist der Unterordner `Export` neben dem Original; unter Einstellungen → Ordner lässt
  er sich ändern, etwa auf `Export/JPEG` oder `../Exporte`, oder der Export landet im Ordner des
  Originals selbst (auch für Exporte durch KI-Agenten).
  Von Lumenkorn angelegte Export-Ordner tragen eine versteckte Markierung (`.lumenkorn-export`) und
  erscheinen nicht in der Bibliothek. Gibt es eine Datei schon, fragt Lumenkorn: überschreiben,
  zusätzlich exportieren (`Name-2`) oder überspringen. Überschreiben kann auch Fotos der
  Bibliothek ersetzen; der Dialog sagt, wie viele es wären. Ein Foto, das selbst exportiert wird,
  wird nie überschrieben, und KI-Agenten überschreiben keine Fotos der Bibliothek. Alle Formate enthalten die Metadaten des Fotos als EXIF und XMP: Kamera,
  Objektiv, Belichtung, Blende, ISO, Brennweite, Aufnahmezeit, Titel, Beschreibung, Autor,
  Urheberrecht, eigene Schlagworte und die Bewertung, bearbeitete Werte eingeschlossen.
  KI-Schlagworte und der Ort bleiben draußen.
- **Bearbeitung ins Original übernehmen** (Checkbox im Export-Dialog): schreibt die Bearbeitung
  in die JPEG-, TIFF- oder PNG-Datei selbst, in voller Auflösung und im selben Format, mit allen
  Metadaten einschließlich Ort. Die bisherige Datei bleibt im Ordner `Original` neben dem Foto
  (als harter Link, wo das Laufwerk es kann, sonst als Kopie), die Bearbeitung kommt in einen
  Schnappschuss. „Original wiederherstellen“ im Kontextmenü macht beides rückgängig. RAW und DNG
  bleiben außen vor. Die Werkzeugleiste zeigt, wie viele Fotos der Ansicht ein gesichertes
  Original haben; wie abgelehnte Fotos lassen sich diese Originale in den Papierkorb verschieben
  oder endgültig löschen.
- **Ordner archivieren** (Kontextmenü eines Ordners): ersetzt die Fotos eines Ordners samt
  Unterordnern durch stark komprimierte Fassungen. RAW-Dateien und lineare EXR werden zu
  verlustbehaftetem DNG (8 Bit je Farbe, etwa 15 bis 40 % des RAWs), JPEGs werden neu komprimiert,
  ihre Metadaten bleiben unverändert, PNG, TIFF und WebP werden zu JPEG. Bewertung, Schlagworte,
  Personen, Orte und Bearbeitung bleiben am Foto, und die Bearbeitung sieht aus wie vorher und
  lässt sich weiter ändern: Das DNG enthält das Bild so, wie Lumenkorn es aus dem RAW entwickelt,
  dazu Objektivprofil, Kamera-Weißabgleich und Lichterschutz. Sehr dunkle Bereiche vertragen
  danach weniger Aufhellen. Jede neue Datei wird geprüft, bevor sie das Original ersetzt; was nicht
  mindestens 15 % kleiner wird, bleibt, wie es ist. Die Originale kommen in den Papierkorb oder
  werden endgültig gelöscht. Drei Stufen der Kompression (gering, mittel, stark) stehen zur Wahl;
  der Dialog schätzt für jede aus der Bildgröße, wie groß die Fotos danach sind. Animierte PNG und
  WebP, TIFFs mit mehreren Seiten oder Photoshop-Ebenen, CMYK-Dateien und JPEGs mit mehr als einem
  Bild darin (Motion Photos, Ultra-HDR-Gain-Maps) bleiben, wie sie sind.
  Auf Wunsch entfernt das Archivieren vorher doppelte Dateien im Ordner: Von Dateien mit genau
  gleichem Inhalt bleibt eine (die mit Bearbeitung, Bewertung oder Schlagworten, sonst die mit dem
  schlichteren Namen), und sie übernimmt die höchste Bewertung, die Markierung und die
  Schlagworte von Hand der Kopien. Die Kopien verschwinden aus ihrem Ordner und aus dem Katalog und
  kommen wie die Originale in den Papierkorb. Verglichen wird Byte für Byte; harte Links und andere
  Pfade zur selben Datei gelten nie als Kopie. Der Dialog zeigt, welche Datei geht und welche
  bleibt.

## Masken (lokale Anpassungen)

Jede Maskenebene hat eigene Regler (Belichtung, Kontrast, Lichter, Tiefen, Klarheit, Temperatur,
Tönung, Sättigung) und besteht aus einer oder mehreren Formen, die hinzugefügt oder abgezogen werden,
z. B. „Himmel minus Kirchturm“.

- **Verlauf** und **Radial** werden auf dem Bild gezogen und über Griffe nachjustiert.
- **Pinsel** mit Größe und weicher Kante; Alt oder „Radieren“ nimmt Bereiche heraus.
- **Farbe:** Mit der Pipette auf eine Farbe klicken; die Maske erfasst alle Stellen ähnlicher Farbe,
  auch in Licht und Schatten. Weitere Klicks nehmen Farbtöne hinzu, Alt-Klick entfernt einen. Der
  Regler **Farbbereich** bestimmt die Toleranz. Verglichen wird in Oklab, vor allem nach Farbart.
- **Motiv** (KI): erkennt das Hauptmotiv.
- **Himmel** (KI): erkennt den Himmel mit Wolken, Dunst und Dämmerung. Unsichere Kanten wie
  Baumkronen und Äste entscheidet Lumenkorn danach anhand der Farben des Fotos. Ohne die KI-Masken
  greift eine Erkennung nach Farbe und Fläche.
- **Objekt** (KI): auf ein Objekt klicken, weitere Klicks verfeinern, Alt-Klick nimmt heraus.
- **Person** (KI): die ganze Person oder nur einen Teil – Gesichtshaut, Haare, Augen, Iris,
  Augenbrauen, Lippen, Körperhaut oder Kleidung. Gilt für alle Personen im Foto; einzelne nimmt man
  mit **Abziehen** und dem Pinsel heraus.
- **Tier** (KI): alle Tiere, nur Vögel, nur Säugetiere oder nur Reptilien.
- **Maske zeigen** (Taste O) legt die Maske rot über das Bild.

Masken beziehen sich auf das aufrechte Original; Drehen, Spiegeln und späteres Zuschneiden
verschieben sie nicht vom Motiv. KI-Masken liegen als PNG im Datenordner. Auch Thumbnails und Export
zeigen die Masken.

## KI-Funktionen

Alle KI-Funktionen sind optional und werden unter **Einstellungen → KI** (unten links) eingerichtet. Jede lädt ihre
Modelle einmal herunter; danach läuft alles offline. **Alle KI-Komponenten herunterladen** holt alles auf
einmal, weitere Downloads während eines laufenden reihen sich ein.

Auf schwachen Rechnern schaltet **KI-Funktionen verwenden** die KI ganz ab: Lumenkorn lädt dann weder
die ONNX-Laufzeit noch Modelle und analysiert nichts im Hintergrund. Vorhandene Schlagworte, Personen,
Masken, Entrauschungen und Reparaturen bleiben und wirken weiter; der Himmel wird ohne Modell aus Farbe
und Helligkeit erkannt.

Ist die KI an und eine Grafikkarte da, fehlt aber die GPU-Unterstützung (oder steht die KI auf „Nur
Prozessor“), fragt Lumenkorn nach dem Start, ob sie geladen und eingeschaltet werden soll – auch nach
einem Absturz. „Nein, nicht mehr fragen“ merkt es sich.

| Funktion | Modell | Download |
|---|---|---|
| Schlagworte und Inhaltssuche | CLIP ViT-B/32 | ca. 160 MB inkl. ONNX Runtime |
| Masken: Motiv, Objekt, Himmel, Person, Tier | IS-Net, Segment Anything, skyseg, OWLv2, MediaPipe | ca. 1,1 GB |
| Rauschreduzierung | DRUNet | ca. 130 MB |
| Reparatur | LaMa | ca. 93 MB |
| Super-Auflösung | 2xNomosUni Compact | ca. 2,4 MB |
| Neubelichtung | MoGe-2 (ViT-S) | ca. 141 MB |
| Tierarten genauer (optional) | BioCLIP 2 mit Tierarten-Liste | ca. 620 MB |
| Personen | YuNet, SFace | ca. 39 MB |
| Grafikkarte für die KI | ONNX Runtime WebGPU | ca. 25 MB |

### Schlagworte und Inhaltssuche

Lumenkorn analysiert alle Fotos im Hintergrund aus den Thumbnails. Schlagworte kommen aus fünf
Gruppen: Ort, Motiv, Licht, Wetter, Stil. Innerhalb einer Gruppe konkurrieren die Begriffe mit einer
neutralen Option, damit nicht jedes Foto irgendein „Wetter“ bekommt. KI-Schlagworte sind gestrichelt
umrandet und lassen sich entfernen; eigene Schlagworte werden nie überschrieben. Das Vokabular steht in
`crates/lumenkorn-ai/src/vocab.rs`.

Tiere bekommen Schlagworte von grob nach fein, etwa Vogel → Meise → Blaumeise oder Insekt → Käfer →
Marienkäfer (rund 300 Tiere, `crates/lumenkorn-ai/src/animals.rs`). Ob ein Tier zu sehen ist, entscheidet
CLIP. Die Art bestimmt, wenn unter Einstellungen → KI geladen, BioCLIP 2: ein auf Tiere und Pflanzen
trainiertes Modell (ca. 610 MB, MIT-Lizenz), das auch kleine Vögel oder Insekten weit im Bild erkennt.
Mit BioCLIP kennt Lumenkorn rund 10 000 Tiere: die bei [iNaturalist](https://www.inaturalist.org)
meistbeobachteten Arten in Europa, Vögel weltweit, alle Primaten sowie Säugetiere, Vögel und Reptilien aus
Kenia, Tansania und Südafrika, mit deutschen und englischen Namen aus [Wikidata](https://www.wikidata.org)
(CC0). Arten, die in ihrer Region häufig beobachtet werden, haben dabei einen kleinen Vorsprung, damit
etwa ein Graureiher nicht als nordamerikanischer Kanadareiher endet. Ohne BioCLIP bestimmt CLIP die rund 300 Tiere der eingebauten Liste und bleibt dabei öfter bei „Vogel“
stehen. Verglichen wird mit allen Arten
und Gruppen; eine Gruppe zählt mit ihren Arten zusammen, und vergeben wird nur, was sicher genug ist. Die
Texte für BioCLIP sind die taxonomischen Namen (*Animalia Chordata Aves Passeriformes Paridae Cyanistes
caeruleus*), vorab berechnet (`tools/bioclip`) und zusammen mit dem Modell geladen. Schon analysierte Fotos bekommen die Tierarten im
Hintergrund; ersetzt werden dabei nur Tier-Schlagworte, andere bleiben unberührt. Die Inhaltssuche
versteht die Tiernamen ebenfalls („Blaumeise“). Unter Einstellungen → KI gibt es zwei größere
Artenlisten zum Nachladen (von GitHub): alle Erdteile (rund 34 000 Arten) und weltweit (rund 100 000). Arten
aus Europa behalten dabei ihren Vorsprung; nach einem Wechsel werden Fotos mit Tieren im Hintergrund
neu bestimmt.

Für die Inhaltssuche den Schalter „KI“ im Suchfeld anklicken und z. B. „Hund am Strand“ eingeben.
Deutsche Anfragen überträgt Lumenkorn vorher Wort für Wort ins Englische, das CLIP am besten versteht:
mit dem Vokabular, einem Grundwortschatz von rund 1 250 Wörtern, festen Wendungen („bei Nacht“, „von
innen“), gebeugten Formen („rotes“, „Häuser“) und zusammengesetzten Wörtern („Frühstückstisch“ →
„breakfast table“). Unbekannte Wörter bleiben, wie sie sind. Gesucht wird innerhalb des gewählten Ordners, Projekts oder der Person.

### Rauschreduzierung

Im Reiter Basis unter „Details“. Lumenkorn lädt die Original-Gewichte von DRUNet aus dem
GitHub-Release von KAIR und baut daraus auf dem eigenen Rechner ein ONNX-Modell; PyTorch wird dafür
nicht gebraucht.

- Die Rauschstärke wird geschätzt, getrennt nach Helligkeit und auf zwei Skalen. Kamerarauschen ist
  durch das Demosaicing räumlich korreliert und würde in voller Auflösung allein unterschätzt.
- Farbrauschen wird zusätzlich in halber Auflösung entfernt.
- Der Regler **Stärke** skaliert die Schätzung: 0 = ¾, 50 (Standard) = 1,5-fach, 100 = 3-fach.
- Gerechnet wird einmal in voller Auflösung im Hintergrund. Das Ergebnis liegt im Datenordner und
  wird von Vorschau, Thumbnails und Export genutzt. **Mischung** blendet ohne Neuberechnung zum
  Original.

### Super-Auflösung

Im Kontextmenü eines Fotos unter **Super-Auflösung …**, wie „Verbessern → Super-Auflösung“ in
Lightroom. Das Foto wird auf doppelte Breite und Höhe vergrößert und als neue, verlustfreie
DNG-Datei `Name-SR.dng` (16-Bit-Gleitkomma) neben das Original gelegt, das unverändert bleibt.

- Gerechnet wird auf der Grafikkarte, wenn die GPU für die KI eingeschaltet ist (WebGPU), sonst
  auf dem Prozessor.
- Das neue Foto übernimmt Bearbeitung, KI-Masken, Bewertung, Schlagworte, Metadaten und Ort.
  Rauschreduzierung, Reparaturen und Objektivkorrektur sind in die neue Datei eingerechnet, alles
  danach (Weißabgleich, Belichtung, Masken, Zuschnitt …) bleibt einstellbar: Das Modell rechnet auf
  dem linearen Bild vor diesen Schritten.
- Modell: [2xNomosUni Compact](https://huggingface.co/Phips/2xNomosUni_compact_multijpg_ldl) von Philip Hofmann
  ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/deed.de)). Lumenkorn lädt die Original-Gewichte
  (2,4 MB) und baut daraus auf dem eigenen Rechner ein ONNX-Modell. Verglichen mit SwinIR (drei Varianten),
  Swin2SR, Real-ESRGAN und SPAN an Fotos von sieben Kameras lieferte es den besten Eindruck fürs Auge
  (LPIPS) und braucht auf der Grafikkarte etwa 1,5 s je 24-MP-Foto. Modelle, die Details erfinden
  (GAN), schnitten bei sauberen Fotos schlechter ab als einfaches Vergrößern.
- Gerechnet wird in Kacheln von 256 Pixeln mit gespiegeltem Rand, der breiter ist als die Reichweite
  des Netzes: keine Nähte. Vorher wird das lineare Bild um zwei Blenden abgedunkelt und mit weicher
  Schulter sRGB-kodiert, danach wird das Ergebnis wieder verkleinert und die Abweichung zum Original
  zurückgerechnet. Farbe und Helligkeit stimmen so genau mit dem Original überein.
- Ist das Foto zugeschnitten, wird nur der Zuschnitt (mit etwas Rand) vergrößert: Das Ergebnis ist
  doppelt so groß wie der Zuschnitt, Zuschnitt und Masken werden darauf umgerechnet, Geraderichten
  bleibt einstellbar. Bei korrigierter Perspektive wird das ganze Foto vergrößert. Lichter/Tiefen,
  Klarheit und Dunst beziehen sich danach auf den Zuschnitt und können etwas anders wirken. Der
  Dialog zeigt die Größe vorher und nachher.
- Bis 50 MP nach dem Zuschnitt (Fotos bis 120 MP). Ein 24-MP-RAW wird rund 350 MB groß und braucht
  auf dem Prozessor etwa eine Minute, mit Grafikkarte deutlich weniger.

### Reparatur

Im Reiter **Reparatur**. Entfernt Staubflecken, Leitungen, Passanten oder Schilder und füllt die
Stelle passend aus dem Bild.

- Auswählen mit Pinsel oder Objekt-Klick. „Hinzufügen“ und „Abziehen“ fassen mehrere Auswahlen zu
  einer Reparatur zusammen. Gerechnet wird erst nach Klick auf **Reparieren**.
- LaMa rechnet mit 512 × 512 Pixeln. Jeder Bereich wird deshalb mit Umgebung ausgeschnitten,
  gefüllt und nur innerhalb der weich auslaufenden Auswahl eingesetzt. Kleine Reparaturen bleiben so
  pixelscharf.
- Das Ergebnis ist ein Flicken im Datenordner, den die Pipeline direkt nach der Rauschreduzierung
  einsetzt. Reparaturen lassen sich ausblenden, löschen und neu berechnen.
- **Hautunreinheiten entfernen** sucht in allen Gesichtern Pickel, Rötungen, kleine Flecken und
  Erhebungen und bessert sie aus. Die **Gründlichkeit** (Zurückhaltend, Normal, Gründlich)
  bestimmt, wie schwach eine Stelle sein darf; „Gründlich“ sucht auch in unruhiger Haut und findet
  mehr, darunter einzelne Fehltreffer zum Wegradieren. Muttermale bleiben, außer **Muttermale auch
  entfernen** ist an; rotbraune Flecken wie abheilende Pickel zählen als Unreinheit. Die Gesichtshaut
  liefern die Modelle der Personenmasken (ohne Augen, Brauen, Lippen, Nasenlöcher und Haaransatz).
  Die Stellen selbst findet Lumenkorn ohne KI: Unterschiede in Helligkeit und Rot gegenüber der
  Umgebung in mehreren Größen, gemessen an der Unruhe der Haut; ein Profil um jede Stelle trennt
  Unreinheiten und Muttermale von Schatten und Poren. Liegt neben einem dunklen Fleck ein ähnlich
  großer heller, ist es eine seitlich beleuchtete Erhebung; sie wird als Ganzes ausgebessert.
  Gefüllt wird mit Hautstruktur aus der Nähe und
  der Farbe des Randes, ohne LaMa. Die Stellen landen als Pinselpunkte in einer eigenen Reparatur
  und lassen sich mit dem Pinsel ergänzen oder wegradieren.

### Neubelichtung

Im Reiter **Licht**. Setzt neue Lampen ins Foto, etwa ein warmes Licht von der Seite auf ein
Gesicht, und dunkelt auf Wunsch das vorhandene Licht ab.

- **Lampe** legt ein neues Licht an, bis zu acht. Beim ersten Mal schätzt MoGe-2, wo jeder Bildpunkt
  im Raum liegt und wohin seine Fläche zeigt. Das dauert einige Sekunden und geschieht einmal je
  Foto; die Karte liegt wie eine KI-Maske im Datenordner.
- Auf dem Bild zieht man den Kreis (die Lampe) und das Kreuz (den beleuchteten Punkt). Die Lampe darf
  außerhalb des Bildes stehen. **Abstand** ist die Entfernung vor dem beleuchteten Punkt in Metern;
  ein negativer Abstand stellt die Lampe dahinter, für Gegen- und Kantenlicht.
- **Stärke** in Blendenstufen, **Farbe** in Kelvin (5500 K ist neutral) oder als RGB-Farbe,
  **Weichheit** lässt das Licht weiter um Rundungen greifen und macht die Lampe größer, ihre
  Schatten also weicher.
- **Farbe:** Der Schalter wählt zwischen **Temperatur** und **RGB**. Unter RGB stellt man Rot, Grün
  und Blau mit Reglern ein, tippt einen Hex-Wert wie `#ff8000` oder nimmt eines der Farbfelder. Die
  Farbe wirkt wie eine Farbfolie vor einer weißen Lampe: Weiß entspricht 5500 K, ein reines Rot
  leuchtet im Rotkanal so hell wie Weiß und sonst gar nicht. Kräftige Farben geben also weniger
  Licht; mit **Stärke** gleicht man das aus. Jede Lampe merkt sich beide Werte.
  **Vorhandenes Licht** dunkelt das Foto ab, damit die neuen Lampen mehr Gewicht bekommen.
- **Schatten werfen** (je Lampe, an): Was zwischen Lampe und Fläche steht, wirft einen Schatten, etwa
  die Nase auf die Wange oder der Kopf auf die Wand dahinter. Von jedem Punkt aus wird der Weg zur
  Lampe im Bild abgeschritten und mit der Tiefe der Karte verglichen; liegt eine Fläche weniger als
  etwa 30 cm vor diesem Strahl, verdeckt sie die Lampe. Acht Strahlen über die Fläche der Lampe geben
  den weichen Rand. Das rechnet die CPU einmal je Lampe in halber Auflösung, ein geführter Filter mit
  Tiefe und Richtung der Karte als Führung bringt es auf volle Größe. Das Ergebnis wird
  zwischengespeichert: Wer eine Lampe verschiebt, wartet nur auf deren Schatten (etwa 0,1 s).
- Gerechnet wird im linearen Licht direkt nach Weißabgleich und Belichtung: Die Helligkeit fällt mit
  dem Quadrat der Entfernung ab, Flächen, die von der Lampe wegzeigen, bleiben dunkel. Lumenkorn hellt
  die vorhandenen Bildpunkte auf; Stellen, die im Foto im Schatten liegen, bekommen dabei mehr
  Verstärkung, sonst bliebe eine Lampe dort fast wirkungslos.
- Damit der Hintergrund dicht neben einer Person nicht mitleuchtet, richtet ein geführter Filter die
  Karte an den Kanten des Fotos aus.

### Personen

Nach dem Download sucht Lumenkorn im Hintergrund in allen Fotos nach Gesichtern.

- **Finden und gruppieren:** YuNet findet Gesichter, auch kleine in Gruppenfotos (Suche in Kacheln).
  Jedes Gesicht wird ausgerichtet und von SFace in einen Merkmalsvektor übersetzt. Ähnliche Gesichter
  landen in derselben Gruppe; eine Person erscheint höchstens einmal pro Foto.
- **Benennen:** Einer Gruppe einen Namen geben. Ähnliche Gruppen und neue Fotos werden der Person
  danach vorgeschlagen; ✓ bestätigt, ✕ nimmt heraus und schlägt das Gesicht nie wieder vor. Ein Name,
  den es schon gibt, führt beide zusammen.
- **Name ändern:** Klick auf den Namen einer geöffneten Person oder Gruppe, oder Doppel- bzw.
  Rechtsklick in der Seitenleiste.
- **Viele auf einmal:** In „Gesichter prüfen“ Gesichter mit Klick, Umschalt-Klick oder Strg+A wählen
  und gemeinsam bestätigen oder herausnehmen. Für ausgewählte Fotos zeigt der Infobereich unter
  „Personen in der Auswahl“ alle erkannten Personen; sie lassen sich dort für alle Fotos neu zuordnen
  oder entfernen.
- **Gruppen:** „+ Gruppe“ in der Personenübersicht legt eine Gruppe an, z. B. „Familie“ oder
  „Freunde“. Jede Gruppe ist ein eigener Abschnitt, der sich wie „Unbenannt“ einklappen lässt.
  Zugeordnet wird per Ziehen der Personenkarte auf die Gruppe oder über das Ordnersymbol an der
  Karte; eine Person gehört zu höchstens einer Gruppe. Doppelklick auf den Gruppennamen benennt
  um, ✕ löscht die Gruppe (die Personen bleiben). Auch die Seitenleiste ordnet die Personen nach
  Gruppen; jede lässt sich dort für sich einklappen, und Personen lassen sich auch dort auf eine
  Gruppe ziehen oder aus ihr heraus.
- **Übersicht:** Benannte Personen ohne Gruppe stehen unter „Sonstige“, alle noch unbenannten
  Gesichtergruppen eingeklappt unter „Unbenannt“, die größten zuerst.
- Die verbreiteten InsightFace-Modelle sind bewusst nicht dabei; sie dürfen nur nichtkommerziell
  genutzt werden.

### Grafikkarte

Im KI-Dialog unter „Grafikkarte“. Zwei Teile, die unabhängig voneinander laufen:

- **Bildbearbeitung:** Vorschau, Thumbnails und Export laufen auf der Grafikkarte, sobald eine
  gefunden ist. Es muss nichts installiert werden. Klappt es nicht (keine Karte, zu wenig
  Grafikspeicher, Treiberfehler), rechnet die CPU, und der Dialog nennt den Grund.
- **KI:** Ein Klick lädt die WebGPU-Fassung von ONNX Runtime. Sie läuft auf AMD, NVIDIA und Intel über
  den normalen Treiber, ohne CUDA oder ROCm. Ein Modell läuft nur dann auf der GPU, wenn alle seine
  Operationen dort laufen können, sonst ganz auf der CPU; der Dialog zeigt pro Modell, wo es rechnet.
  Die quantisierten Modelle (CLIP-Text) bleiben auf der CPU.
- **Absturzschutz:** Vor riskanten Schritten wie dem Laden einer GPU-Laufzeit legt Lumenkorn eine
  Markierung an. Stürzt die App dabei ab, schaltet der nächste Start den Auslöser ab und erklärt im
  KI-Dialog, was passiert ist.
- **„Geschwindigkeit testen“** misst die Rauschreduzierung an einem Testbild und rechnet auf ein
  24-MP-Foto hoch.

## KI-Agenten (MCP)

Lumenkorn bringt einen Server für das [Model Context Protocol](https://modelcontextprotocol.io)
mit. Damit können KI-Agenten wie Claude oder ChatGPT/Codex das Programm bedienen, etwa „Suche alle
Fotos vom Strand mit mindestens drei Sternen, mach sie wärmer und exportiere sie als JPEG“. Die
Schnittstelle ist anfangs aus und wird unter **Einstellungen → KI-Agenten (MCP)** eingeschaltet; dort stehen
auch die fertigen Angaben zum Kopieren.

- **stdio** (Claude Desktop, OpenAI Codex und die meisten anderen Agenten): Programm
  `lumenkorn.exe` (mit vollem Pfad), Argument `--mcp`. Diese kleine Brücke startet Lumenkorn bei
  Bedarf und reicht alles an das laufende Programm weiter.
- **HTTP** (Claude Code und andere Agenten, die es können): `http://127.0.0.1:47823/mcp` mit dem
  Header `Authorization: Bearer <Schlüssel>`. Der Schlüssel liegt in `mcp.json` im Datenordner;
  verbinden kann sich nur dieser Rechner, Anfragen von Webseiten werden abgewiesen.

Werkzeuge: `list_library`, `search_photos` (Text, Inhaltssuche, Ordner, Projekt, Person,
Bewertung, Markierung, Dateityp), `get_photo`, `view_photo` (das Foto als Bild mit seinen Bearbeitungen),
`rate_photos`, `flag_photos`, `tag_photos`, `get_develop_settings`, `set_develop_settings`
(beliebige Entwicklungswerte ändern), `auto_tone`, `reset_photos`, `apply_preset`,
`copy_settings`, `add_mask` (KI-Maske wie Himmel, `person:eyes` oder `animal:bird` mit lokalen
Anpassungen), `export_photos` und `show_photo`. Keines löscht Fotos oder entfernt Ordner.
Änderungen erscheinen sofort im Programm; beim gerade entwickelten Foto macht Strg+Z sie rückgängig.

## Bilder zusammenfügen

Mehrere Fotos auswählen, dann Rechtsklick → **Zusammenfügen** oder per Tastenkürzel. Die Berechnung
läuft im Hintergrund und lässt sich abbrechen.

| | Kürzel | Was passiert |
|---|---|---|
| **HDR** | Strg+H | Ausrichten (auch Freihand), Belichtungsverhältnisse aus den Pixeln gemessen, gewichtetes Zusammenführen, optional Geisterbilder unterdrücken. Bis ±6 EV. |
| **Panorama** | Strg+M | Reihenfolge egal, auch mehrzeilig. Brennweite und Kameradrehungen werden geschätzt, der Horizont ausgerichtet. Projektion zylindrisch, Kugel oder perspektivisch, Helligkeit angeglichen, optional automatisch zugeschnitten. Nahe Gegenstände wie ein Baum im Vordergrund erscheinen nicht doppelt. |
| **Focus Stacking** | Strg+Umschalt+F | Ausrichten einschließlich Objektiv-Atmen, dann gewinnt je Pixel und Größenordnung das schärfste Bild. |

Das Ergebnis ist eine EXR-Datei (lineares 16-Bit-Gleitkomma) neben dem ersten Foto, z. B.
`IMG_0412-HDR.exr`. Sie kommt sofort in den Katalog. Aus RAWs entstandene Ergebnisse werden wie ein
RAW entwickelt, Lichter über 1,0 lassen sich also zurückholen. Zusammengefügt werden die
unbearbeiteten Originale.

## Fotoalbum

Über **Fotoalbum** oberhalb eines Projekts oder Ordners entsteht daraus ein Fotobuch. Man wählt
das Thema (Urlaub, Reise, Hochzeit, Geburtstag, Familie, Baby und Kind, Natur, Feier, Sport,
Tiere oder eine eigene Beschreibung), das Format (30 × 30, 20 × 20, A4 hoch oder quer, 28 × 21,
A3 oder eigene Maße in mm), die Anzahl der Fotos und Seiten und ob mit Rand oder randlos.

- Gemessen werden Schärfe (an der schärfsten Stelle, Porträts mit unscharfem Hintergrund
  verlieren also nicht) und Belichtung an den Vorschauen, dazu zählen Sterne und Markierungen.
  Ist die KI eingerichtet, bewertet CLIP, wie gut ein Foto zum Thema passt, und schiebt
  Bildschirmfotos und abfotografierte Dokumente nach hinten; bei Personenthemen zählen
  Gesichter. Ohne KI bleibt das Thema unberücksichtigt.
- Standardmäßig kommen nur bearbeitete Fotos und JPEGs ins Album; unbearbeitete RAW-Dateien,
  die nur das flaue Kamerabild zeigen, bleiben draußen. Unter **Fotos** im Dialog lässt sich
  stattdessen „Nur bearbeitete“ oder „Alle“ wählen.
- Serien und fast gleiche Fotos zählen als ein Motiv, auch wenn andere Fotos dazwischen liegen –
  außer es sind andere Personen darauf. Fotos mit 4 oder 5 Sternen kommen immer ins Album, auch
  wenn es dadurch mehr werden als gewünscht. Die Fotos werden über die Tage und Ausflüge
  verteilt, innerhalb eines Ausflugs gewinnen verschiedene Motive gegenüber ähnlichen.
- Die Seiten werden chronologisch gefüllt, möglichst ohne Ausflüge zu mischen. Jede Seite bekommt
  die Anordnung, die die Fotos am wenigsten beschneidet; die besten Fotos stehen auch mal allein.
- Danach lässt sich alles ändern: Ein Klick auf ein Foto zeigt Ersatzfotos (aus derselben Serie
  zuerst), Entfernen und Verschieben auf die vorige oder nächste Seite; Ziehen verschiebt den
  Ausschnitt. Ein Klick auf eine Seite bietet Fotos zum Hinzufügen, eine andere Anordnung und
  Seiten einfügen oder löschen. Ein rotes Schild zeigt Fotos, deren Auflösung für die Größe im
  Druck zu gering ist.
- **Texte:** Datum und Ort stehen einmal auf der Seite, auf der ein neuer Tag bzw. Ort beginnt
  (Datum und Ort, nur Datum, nur Ort oder keine). Eigene Texte kommen über oder unter die Fotos
  (die Fotos rücken zusammen) oder frei auf die Seite (ziehen), mit Größe, Ausrichtung, Farbe und
  Fett, in Instrument Sans, Lora oder jeder auf dem System installierten Schrift; den Stil der Beschriftung (und die Vorgabe für neue Texte)
  wählt man beim Erstellen und kann ihn später für alle auf einmal ändern. Vorschau und Druck zeichnen Texte auf dieselbe Weise.
- **Karte:** Eine Kartenseite als erste oder letzte Seite zeigt die Ländergrenzen, hebt die
  besuchten Länder hervor und setzt eine Stecknadel für jeden Ort; nahe Orte teilen sich eine
  Nadel, benannt nach dem Ort oder – für eine ganze Insel – nach der Region. Die Namen lassen sich
  in der Seitenleiste ändern oder ausblenden. Wo Platz ist, kommen größere Städte, wichtige Berge
  mit Höhe, Flüsse und Seen dazu (einzeln abschaltbar). Ohne Internet.
- **Als PDF speichern** schreibt ein druckfertiges PDF (300 dpi, 3 mm Beschnittzugabe an jedem
  Rand, mit Endformat-Rahmen) und einen Ordner mit jeder Seite als JPG, wie ihn die meisten
  Fotobuch-Druckereien annehmen. Das Album bleibt erhalten und lässt sich später weiter
  bearbeiten.

## Diashow

Über **Diashow** neben **Fotoalbum** wählt Lumenkorn die besten Fotos genauso aus wie für das
Fotoalbum und macht daraus eine Diashow. Man wählt das Thema, die Anzahl der Fotos, wie lange
jedes zu sehen ist, den Übergang (weich überblenden, schieben oder harter Schnitt) und ob Datum
und Ort erscheinen.

- Am Anfang steht das am besten bewertete Foto mit dem Titel (ein anderes lässt sich wählen). Die
  Fotos zoomen und schwenken langsam, zu Gesichtern hin, wenn welche darauf sind. Hochformate
  erscheinen ganz vor einer unscharfen Kopie ihrer selbst. Datum und Ort werden eingeblendet, wo
  ein neuer Tag bzw. Ort beginnt. Vollbild und Video zeigen die Fotos in voller Auflösung.
- **Texte:** wie im Fotoalbum in Instrument Sans, Lora oder jeder auf dem System installierten
  Schrift. Beschriftungen und Titel haben je Ausrichtung (links, mittig, rechts), Lage (oben,
  Mitte, unten), Größe, helle oder dunkle Farbe und Fett; einzelne Texte können einen eigenen Stil
  bekommen.
- Ziehen ändert die Reihenfolge. Ein Klick auf ein Foto erlaubt eine eigene Dauer, einen eigenen
  Text, das ganze Foto ohne Beschnitt oder den Tausch gegen ein anderes (aus derselben Serie
  zuerst). Rechts spielt die Vorschau das gewählte Foto ab.
- **Musik:** eine oder mehrere MP3-, M4A-, WAV-, FLAC- oder Ogg-Dateien. Sie laufen
  hintereinander mit Überblenden oder nach Ort (ab 20 km Entfernung): Je Ort lassen sich Lieder
  anhaken, die dort nacheinander laufen; Orte ohne Haken bekommen reihum die übrigen Lieder.
  Lumenkorn erkennt den Takt (Spectral Flux, Tempo per Autokorrelation, Schläge per dynamischer
  Programmierung); jedes Foto steht mindestens die eingestellte Zeit und wechselt auf dem nächsten
  passenden Schlag – starke Schläge und Taktanfänge bevorzugt. Mit „Diashow endet mit der Musik“
  teilen sich die Fotos die Länge der Lieder.
- **Karte:** Liegt der nächste Aufnahmeort mehr als 5 km entfernt, fliegt eine Karte vom vorigen
  zum neuen Ort, passend zur Entfernung gezoomt, zeichnet die Route und setzt eine Stecknadel mit
  dem Ortsnamen. Sie sieht aus wie die Kartenseite im Fotoalbum (Ländergrenzen, besuchte Länder,
  Flüsse, Seen, Städte und Berge aus den eingebauten Kartendaten) und braucht kein Internet.
  Abschaltbar, auch für einzelne Fotos. Auf Wunsch zeigt eine letzte Karte alle Orte und die ganze
  Route.
- **Abspielen** zeigt die Diashow im Vollbild. Leertaste hält an, die Pfeiltasten springen, Esc
  beendet.
- **Als Video speichern** schreibt eine MP4-Datei (H.264, H.265, AV1 oder VP9 mit AAC-Ton, 720p,
  1080p oder 1440p, 30 Bilder pro Sekunde). H.264 spielt fast überall, H.265 und AV1 sind bei
  gleicher Qualität kleiner. Codecs, die das System nicht kodieren kann, sind ausgegraut. Kodiert wird mit den Encodern von Windows bzw. der Grafikkarte über
  WebView2, es muss nichts heruntergeladen werden. Die Diashow bleibt erhalten und lässt sich
  später weiter bearbeiten.

## Einstellungen

Der Knopf **Einstellungen** unten links öffnet ein Menü mit diesen Bereichen:

- **Allgemein:** Sprache, nach Updates suchen, Karte und Ortsnamen (OpenStreetMap) an/aus,
  Vorschau-Cache, Speicher-Sparmodus, Datenordner.
- **Ordner:** Standardziel für den Import, den Export (sonst Unterordner „Export“ neben dem
  Original) und für Fotoalben.
- **Entwickeln:** Auto nach deinem Stil.
- **KI:** KI-Funktionen an/aus, Modelle für Schlagworte und Suche, Masken, Rauschreduzierung,
  Personenerkennung.
- **Grafikkarte:** Bildbearbeitung und KI auf der Grafikkarte.
- **Tastenkürzel:** Jeder Befehl lässt sich mit einer anderen oder weiteren Taste belegen; ist eine
  Taste schon vergeben, sagt Lumenkorn das. Einzelne Befehle oder alle lassen sich zurücksetzen.
  Pfeiltasten, Enter, Leertaste und Escape bleiben für die Bedienung fest. Tooltips zeigen immer
  die aktuelle Taste.
- **KI-Agenten (MCP).**

Läuft gerade eine KI-Analyse, steht der Fortschritt klein neben dem Knopf.

## Tastenkürzel

Das sind die Vorgaben; unter **Einstellungen → Tastenkürzel** lassen sie sich ändern.

| Taste | Aktion |
|---|---|
| Pfeiltasten | Navigieren |
| Enter / Leertaste / E | Groß anzeigen (mehrere ausgewählt: Vergleich) |
| D | Entwickeln |
| M | Karte |
| Esc / G | Zurück zum Raster |
| 0–5 | Bewertung |
| P / X / U | Markieren / Ablehnen / Aufheben |
| Umschalt+X | Ablehnen und zum nächsten Foto |
| Strg+Entf | Abgelehnte Fotos löschen (mit Rückfrage) |
| F2 | Ausgewählte Fotos umbenennen |
| Strg+A | Alles auswählen |
| Strg- / Umschalt-Klick | Mehrfachauswahl |
| C | Ausgewählte Fotos vergleichen |
| Scrollrad | Zoomen zum Mauszeiger hin |
| Strg + / Strg − / Strg 0 | Vergrößern / Verkleinern / Einpassen |
| Z oder Doppelklick | Einpassen ↔ 100 % |
| Entf | Foto aus dem Vergleich nehmen |
| I | Infobereich ein/aus |
| \ | Vorher/Nachher |
| F11 | Vollbild |
| [ / ] | Links / rechts drehen |
| Strg+U | Auto-Tonwerte (Entwickeln) |
| V | Schwarzweiß ein/aus (Entwickeln) |
| Strg+Z / Strg+Umschalt+Z | Rückgängig / Wiederholen |
| Strg+Umschalt+C / Strg+Umschalt+V | Einstellungen kopieren / einfügen |
| O | Maske rot anzeigen |
| R | Zuschneiden |
| Strg+Umschalt+E | Auswahl exportieren |
| Strg+Umschalt+I | Fotos von der Speicherkarte importieren |
| Strg+H / Strg+M / Strg+Umschalt+F | HDR / Panorama / Focus Stacking |

## So funktioniert Lumenkorn

### Aufbau

Lumenkorn besteht aus zwei Hälften. Das Fenster zeigt eine Weboberfläche in Svelte. Alles, was
Dateien, Pixel oder Modelle anfasst, passiert in Rust. Verbunden sind beide über Tauri: Die Oberfläche
ruft Rust-Befehle auf und bekommt JSON zurück. Bilder holt sie über ein eigenes URL-Schema (`lw://`),
damit keine Pixeldaten durch JSON müssen und der Browser-Cache greift.

Der Rust-Teil ist in drei Bibliotheken (Crates) aufgeteilt, die Tauri nicht kennen und sich ohne
Fenster testen lassen:

- **lumenkorn-core:** Katalog, Ordner-Scan, Dateiüberwachung, Thumbnails, Personen.
- **lumenkorn-develop:** RAW-Dekodierung, Demosaicing, Entwicklungspipeline für CPU und GPU,
  Masken, Reparatur-Flicken, Zusammenfügen, Export.
- **lumenkorn-ai:** ONNX Runtime laden, alle KI-Modelle, Downloads.

Dazu kommt `src-tauri`, die eigentliche App: Befehle für die Oberfläche, Hintergrundaufträge
(Scan → Thumbnails → KI-Analyse → Gesichter), das `lw://`-Schema, Absturzschutz und Protokoll.

### Katalog

Der Katalog ist eine SQLite-Datenbank im Datenordner. Sie enthält Quellordner, Fotos, Projekte,
Schlagworte, Gesichter und Bearbeitungen. Beim Scan liest Lumenkorn die EXIF-Daten und berechnet
für jede Datei einen BLAKE3-Hash. Verschwindet eine Datei und taucht eine mit gleichem Hash woanders
auf, gilt sie als verschoben und behält ihre Daten. Bleibt eine Datei verschwunden, merkt sich der
Katalog, seit wann; nach 30 Tagen nimmt das tägliche Aufräumen sie heraus, aber nur, wenn ihr
Quellordner erreichbar ist und die Datei dort noch immer fehlt. Die Suche nutzt einen
FTS5-Volltextindex mit Trigrammen, deshalb finden auch Teilwörter etwas.

### Entwicklungspipeline

Eine Bearbeitung ist ein kleines JSON-Dokument mit allen Reglerwerten, Masken und dem Zuschnitt. Zum
Anzeigen wird das Foto einmal in ein lineares Gleitkommabild umgewandelt: RAWs liest rawler, danach
folgt Lumenkorn dem Standard-Ablauf von [darktable](https://github.com/darktable-org/darktable) 5.0,
aus dessen C-Code nach Rust übersetzt: Weiß- und Schwarzpegel des Sensors aus der Kameradatenbank von
[rawspeed](https://github.com/darktable-org/rawspeed), Weißabgleich wie von der Kamera gesetzt,
Lichter-Rekonstruktion („inpaint opposed“), Demosaicing (RCD bzw. Markesteijn mit einem Durchgang für
X-Trans, über rawler), Belichtung +0,7 EV abzüglich der Belichtungskorrektur der Kamera, Kameramatrix
nach linear Rec.2020 und Farbkalibrierung mit CAT16 aus dem Illuminanten der Kamera. Danach folgt die
Eingangsschärfung. JPEG, PNG, TIFF und WebP werden in lineares Licht umgerechnet.

Für die Live-Vorschau liegt dieses Bild mit 2048 Pixeln Kantenlänge im Speicher. Jede
Regleränderung rechnet die Pipeline auf dieser Vorschau neu, auf der Grafikkarte in wenigen
Millisekunden. Beim Zoomen wird nur der sichtbare Ausschnitt aus der vollen Auflösung gerechnet, beim
Export das ganze Bild.

Die Reihenfolge ist fest:

| Stufe | Arbeitsraum |
|---|---|
| Weißabgleich, Belichtung | linear, szenenbezogen |
| Neubelichtung (Lampen) | linear, szenenbezogen |
| Sigmoid-Tonwertzuordnung (nur RAW) | Szene → Anzeige |
| Objektivkorrektur (nur RAW) | linear, vor allem anderen |
| Dunst entfernen | anzeigebezogen |
| Weiß/Schwarz, Lichter/Tiefen, Kontrast, Klarheit | Helligkeit |
| Dynamik, Sättigung, HSL, Color Grading | Farbe (HSL in Oklch) |
| Gradationskurve | anzeigebezogen (RGB bzw. Helligkeit, je Kanal) |
| Masken | je Ebene überblendet |
| Schärfen | Helligkeit |
| Drehen, Spiegeln, Geraderichten, Zuschneiden | zuletzt |

Lichter, Tiefen und Klarheit arbeiten mit weichgezeichneten Helligkeitskarten, deren Radius sich nach
der Bildgröße richtet. Die Vorschau sieht deshalb aus wie der Export. Mit Standardwerten lässt die
Pipeline ein JPEG unverändert.

Die Pipeline gibt es zweimal: in Rust für die CPU (parallel mit Rayon) und als WGSL-Compute-Shader
für die Grafikkarte über wgpu. Ein Test rechnet alle Regler, Maskenarten und Geometriefälle auf
beiden und vergleicht die Pixel; die größte erlaubte Abweichung liegt weit unter einer 8-Bit-Stufe.
Nur die Form einer Maske wird auf der CPU berechnet und zwischengespeichert, weil sie sich beim
Ziehen eines Reglers nicht ändert.

### KI

ONNX Runtime ist nicht fest eingebaut, sondern wird zur Laufzeit geladen. Lumenkorn startet und
funktioniert also auch ohne, und für jede Plattform kann die passende Fassung heruntergeladen
werden: beide Fassungen (CPU und WebGPU) als offizielle Pakete von PyPI, geprüft per SHA-256. Weil die WebGPU-Laufzeit nicht zwei Modelle gleichzeitig
rechnen lässt, kommen Rechnungen auf der GPU nacheinander dran.

Aufwendige Ergebnisse (entrauschtes Bild, Reparatur-Flicken, KI-Masken, Oberflächenkarten der
Neubelichtung) liegen im Datenordner und
fließen wie jede andere Eingabe in die Pipeline ein. Modelle werden nach einigen Minuten ohne Nutzung
aus dem Speicher entladen; ein Modell, das gerade rechnet, nie.

Die Himmelserkennung arbeitet in zwei Schritten: skyseg sagt für jeden Bildpunkt, wie sicher er Himmel
ist. Wo es unsicher ist, etwa an Ästen, vergleicht Lumenkorn den Bildpunkt mit den Farben von
sicherem Himmel und sicherem Vordergrund in der Nähe.

### Zusammenfügen

Alle drei Verfahren richten die Bilder zuerst aus: Harris-Ecken auf einem helligkeitsnormierten
Graubild, BRIEF-Beschreiber, Zuordnung über den Hamming-Abstand und eine Homografie per RANSAC.
HDR misst danach die Belichtungsverhältnisse und führt zur linearen Strahldichte zusammen. Das
Panorama schätzt aus allen Bildpaaren Brennweite und Drehungen und projiziert. Danach kommt jedes
Pixel aus genau einem Bild: Die Naht zwischen zwei Aufnahmen verläuft dort, wo sie sich am
wenigsten unterscheiden, und nur entlang der Naht wird schmal überblendet. Focus Stacking
zerlegt jedes Bild in eine Laplace-Pyramide und behält je Stufe das schärfste Detail.

### Daten und Arbeitsspeicher

- **Datenordner:** Katalog, Bearbeitungen, Alben, Diashows, KI-Modelle und KI-Ergebnisse. Windows
  `%APPDATA%\io.github.drayprescot.lumenkorn\`, Linux `~/.local/share/io.github.drayprescot.lumenkorn/`.
  Thumbnails liegen im Cache-Ordner des Systems; die großen Vorschauen dort sind auf 5 GB begrenzt
  (Einstellungen → Allgemein), darüber gehen die am längsten nicht angesehenen. Daten der früheren
  Fassung „Lichtwerk“ werden beim
  ersten Start übernommen.
- **Sicherung des Katalogs:** Vor jeder Änderung des Katalogformats legt Lumenkorn eine Kopie
  `katalog.db.v<alter Stand>.bak` im Datenordner an und behält die letzten zwei. Zurück geht es so:
  Lumenkorn schließen, `katalog.db` entfernen und die Kopie so umbenennen.
- **Fotoordner** werden nur beschrieben, wenn du es auslöst: abgelehnte Fotos löschen,
  Zusammenfügen, Export, Bearbeitung ins Original übernehmen, Ordner archivieren.
- **Nextcloud:** Verbindungen erst, wenn du unter Einstellungen → Nextcloud verbindest, und nur
  zu dem Server, den du einträgst. Hochgeladen wird, wenn du es für ein Projekt startest; das
  App-Passwort liegt im Anmeldespeicher des Systems (Windows-Anmeldeinformationsverwaltung; unter
  Linux GNOME Keyring, KWallet oder ein anderer Secret Service), nicht im Datenordner.
- **Netzwerk** braucht Lumenkorn für die KI-Downloads und für die Karte. Downloads nutzen den
  Zertifikatsspeicher des Betriebssystems und funktionieren damit auch hinter Firmen-Proxys.
  `ki/quellen.json` im Datenordner kann die Download-Adressen überschreiben, z. B. für einen
  Spiegelserver. Kartenkacheln kommen von `tile.openstreetmap.org`, Ortssuche und Ortsnamen von
  `nominatim.openstreetmap.org`. Die Anfragen laufen über die App mit einem eindeutigen User-Agent,
  an Nominatim höchstens eine pro Sekunde, und Kacheln werden 7 Tage im Cache-Ordner
  zwischengespeichert. Die Koordinaten deiner Fotos gehen an Nominatim, damit es Ortsnamen liefert –
  auf etwa 100 m gerundet und gebündelt: Eine Anfrage gilt für alle Fotos im selben Ort.
  Alles andere bleibt lokal. Bei einer neuen Installation ist das alles aus, bis du es unter
  **Einstellungen → Allgemein → Karte und Ortsnamen** einschaltest. Ausgeschaltet geht nichts an
  OpenStreetMap (die Karte im Fotoalbum funktioniert weiter, sie ist im Programm enthalten).
- **Aufräumen:** 90 Sekunden nach dem Start und danach täglich löscht Lumenkorn verwaiste Dateien im
  Datenordner (alte Entrauschungen, gelöschte Masken und Reparaturen, Vorschauen entfernter Fotos).
  Was eine Bearbeitung oder ein Schnappschuss noch braucht, bleibt.
- **Speicher:** Zwischenspeicher wie das Bild in voller Auflösung werden beim Verlassen des Entwickelns
  freigegeben, KI-Modelle nach 3 bzw. 5 Minuten ohne Nutzung. Die Vorschauen der letzten vier
  bearbeiteten Fotos bleiben im Speicher, damit sie beim Zurückkehren sofort da sind.
- **Speicher-Sparmodus** (Einstellungen → Allgemein): schaltet sich bei bis zu 8 GB Arbeitsspeicher
  von selbst ein, lässt sich aber auch fest ein- oder ausschalten. Dann bleiben nur zwei Vorschauen
  und Vollbilder im Speicher, Masken und vorbereitete Quellbilder nehmen weniger Platz, Modelle,
  Vollbilder und Suchindex gehen schon nach einer Minute, große Bilder und bearbeitete Thumbnails
  werden nacheinander entwickelt und die Rauschreduzierung rechnet auf dem Prozessor in kleineren
  Kacheln.
- **Protokoll:** `lumenkorn.log` im Datenordner, mit Fehlern, Rust-Paniken und den Angaben der KI
  (z. B. „Himmel (KI): Fläche …“).

## Technik

| Bereich | Eingesetzt |
|---|---|
| Sprache | Rust 1.95 (Edition 2024), TypeScript |
| App-Gerüst | Tauri 2 (WebView2 unter Windows, WebKitGTK unter Linux) |
| Oberfläche | Svelte 5 (Runes), Vite |
| Datenbank | SQLite über rusqlite, FTS5-Volltextsuche |
| RAW | rawler (aus dnglab); RCD, Inpaint opposed, Farbkalibrierung und Sigmoid aus darktable übersetzt; Sensorpegel aus rawspeed |
| Bilddateien | image-rs, jpeg-encoder, exrs, kamadak-exif |
| Grafikkarte | wgpu mit WGSL-Compute-Shadern (DirectX 12, Vulkan, Metal) |
| Parallelisierung | Rayon |
| KI | ONNX Runtime über ort, CPU oder WebGPU |
| Downloads | ureq mit dem Zertifikatsspeicher des Systems |
| CI | GitHub Actions, Mesa lavapipe für GPU-Tests ohne Grafikkarte, Dependabot |
| Installer | Tauri-Bundler: MSI und NSIS (Windows), deb, rpm, AppImage (Linux) |

## Genutzte Open-Source-Projekte

Lumenkorn baut auf der Arbeit vieler anderer auf. Danke an alle, die diese Projekte pflegen.
Dieselbe Liste steht auch in der App: unten links in der Seitenleiste auf ⓘ (**Über Lumenkorn**)
klicken.

**In der App enthalten:**
[Tauri](https://github.com/tauri-apps/tauri) mit den Plugins [dialog, updater und single-instance](https://github.com/tauri-apps/plugins-workspace) (MIT/Apache-2.0),
[Svelte](https://github.com/sveltejs/svelte) (MIT),
[rawler](https://github.com/dnglab/dnglab) (LGPL-2.1),
[darktable](https://github.com/darktable-org/darktable) (GPL-3.0-or-later; RAW-Entwicklung: Lichter-Rekonstruktion, Demosaicing, Farbkalibrierung, Sigmoid, nach Rust übersetzt),
die Kameradaten von [rawspeed](https://github.com/darktable-org/rawspeed) (LGPL-2.1-or-later; `cameras.xml`, mit `tools/rawspeed_white.py` zu einer Tabelle für Weiß- und Schwarzpegel verkleinert),
[wgpu](https://github.com/gfx-rs/wgpu) (MIT/Apache-2.0),
[ort](https://github.com/pykeio/ort) (MIT/Apache-2.0),
[SQLite](https://sqlite.org) (gemeinfrei) über [rusqlite](https://github.com/rusqlite/rusqlite) (MIT),
[image](https://github.com/image-rs/image) (MIT/Apache-2.0),
[jpeg-encoder](https://github.com/vstroebel/jpeg-encoder) (MIT/Apache-2.0, IJG),
[exrs](https://github.com/johannesvollmer/exrs) (BSD-3-Clause),
[kamadak-exif](https://github.com/kamadak/exif-rs) (BSD-2-Clause),
[Rayon](https://github.com/rayon-rs/rayon) (MIT/Apache-2.0),
[notify](https://github.com/notify-rs/notify) (CC0-1.0),
[walkdir](https://github.com/BurntSushi/walkdir) (MIT/Unlicense),
[BLAKE3](https://github.com/BLAKE3-team/BLAKE3) (CC0-1.0/Apache-2.0),
[trash](https://github.com/Byron/trash-rs) (MIT),
[ureq](https://github.com/algesten/ureq) (MIT/Apache-2.0),
[quick-xml](https://github.com/tafia/quick-xml) für XMP-Dateien und Nextcloud (MIT),
[keyring-core](https://github.com/open-source-cooperative/keyring-core) mit den Speichern für Windows, macOS und Secret Service für das Nextcloud-App-Passwort (MIT/Apache-2.0),
[fontdb](https://github.com/RazrFalcon/fontdb) für die Liste der Systemschriften im Fotoalbum (MIT),
[tiny_http](https://github.com/tiny-http/tiny-http) für die Schnittstelle für KI-Agenten (MIT/Apache-2.0),
[serde](https://github.com/serde-rs/serde) und [serde_json](https://github.com/serde-rs/json) (MIT/Apache-2.0),
[sha2](https://github.com/RustCrypto/hashes) (MIT/Apache-2.0),
[flate2](https://github.com/rust-lang/flate2-rs), [tar](https://github.com/composefs/tar-rs) und [zip](https://github.com/zip-rs/zip2) (MIT/Apache-2.0 bzw. MIT),
[half](https://github.com/VoidStarKat/half-rs), [bytemuck](https://github.com/Lokathor/bytemuck) und [pollster](https://github.com/zesterer/pollster) (MIT/Apache-2.0),
[regex](https://github.com/rust-lang/regex), [log](https://github.com/rust-lang/log), [env_logger](https://github.com/rust-cli/env_logger), [thiserror](https://github.com/dtolnay/thiserror), [dirs](https://github.com/dirs-dev/dirs-rs) und [base64](https://github.com/marshallpierce/rust-base64) (MIT/Apache-2.0),
[libloading](https://github.com/nagisa/rust_libloading) (ISC),
die [Lensfun](https://github.com/lensfun/lensfun)-Datenbank für die Objektivkorrektur (CC BY-SA 3.0, als JSON mitgeliefert, erzeugt mit `tools/lensfun_db.py`),
die Schriften [Instrument Sans](https://github.com/Instrument/instrument-sans) und [Lora](https://github.com/cyrealtype/Lora-Cyrillic) über [Fontsource](https://fontsource.org) (OFL-1.1),
die Kartendaten von [Natural Earth](https://www.naturalearthdata.com) für die Karte im Fotoalbum und in der Diashow – Länder (1:50m), Städte, Berggipfel, Flüsse und Seen (1:10m) – (gemeinfrei, mitgeliefert, erzeugt mit `tools/build_countries.mjs` und `tools/build_mapdetails.mjs`),
[Mediabunny](https://github.com/Vanilagy/mediabunny) zum Schreiben des Diashow-Videos (MPL-2.0),
[Leaflet](https://github.com/Leaflet/Leaflet) für die Kartenanzeige (BSD-2-Clause),
[Leaflet.markercluster](https://github.com/Leaflet/Leaflet.markercluster) für die gruppierten Markierungen (MIT).

**Online-Dienst:** Die Karte nutzt [OpenStreetMap](https://www.openstreetmap.org/copyright).
Kartendaten © OpenStreetMap-Mitwirkende (ODbL), Standardkacheln CC BY-SA 2.0, Ortssuche über
Nominatim. Der Hinweis „© OpenStreetMap contributors“ steht auf der Karte.

**Zur Laufzeit geladen (nicht mitgeliefert):**

| Was | Von | Bezugsquelle | Lizenz |
|---|---|---|---|
| ONNX Runtime | [Microsoft](https://onnxruntime.ai) | PyPI | MIT |
| Dawn, DirectX Shader Compiler (in der WebGPU-Fassung von ONNX Runtime enthalten) | [Google](https://dawn.googlesource.com/dawn), [Microsoft](https://github.com/microsoft/DirectXShaderCompiler) | mit ONNX Runtime | BSD-3-Clause, NCSA (`dxil.dll`: Microsoft-Lizenz) |
| CLIP ViT-B/32 | OpenAI, ONNX-Fassung von [Xenova](https://huggingface.co/Xenova/clip-vit-base-patch32) | Hugging Face | MIT |
| IS-Net / DIS | [Xuebin Qin u. a.](https://github.com/xuebinqin/DIS) | Releases von [rembg](https://github.com/danielgatis/rembg) | Apache-2.0 |
| Segment Anything 2.1 (Hiera Base+, fp16) | [Meta AI](https://github.com/facebookresearch/sam2) | ONNX-Export von onnx-community (Hugging Face) | Apache-2.0 |
| skyseg (U²-Net) | [xiongzhu666](https://github.com/xiongzhu666/Sky-Segmentation-and-Post-processing), auf Basis von [U²-Net](https://github.com/xuebinqin/U-2-Net) | [Hugging Face](https://huggingface.co/JianyuanWang/skyseg) | MIT |
| OWLv2 (base, patch16, ensemble) | [Google Research](https://github.com/google-research/scenic/tree/main/scenic/projects/owl_vit), ONNX-Fassung von [Xenova](https://huggingface.co/Xenova/owlv2-base-patch16-ensemble) | Hugging Face | Apache-2.0 |
| MediaPipe Selfie Multiclass | [Google](https://ai.google.dev/edge/mediapipe/solutions/vision/image_segmenter), ONNX-Umwandlung von [senty-au](https://huggingface.co/senty-au/selfie_multiclass_256x256-ONNX) | Hugging Face | Apache-2.0 |
| MediaPipe Face Mesh V2 | [Google](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker), ONNX-Umwandlung für [QtMeshEditor](https://huggingface.co/fernandotonon/QtMeshEditor-facemesh-onnx) | Hugging Face | Apache-2.0 |
| BioCLIP 2 | [Imageomics Institute](https://huggingface.co/imageomics/bioclip-2) (Gu u. a., NeurIPS 2025), ONNX-Umwandlung für Lumenkorn | [Hugging Face](https://huggingface.co/DrayPrescot/bioclip2-onnx) | MIT |
| DRUNet | Kai Zhang u. a., [KAIR](https://github.com/cszn/KAIR) | Releases von KAIR | MIT |
| LaMa | [Samsung AI](https://github.com/advimman/lama) | [OpenCV Model Zoo](https://github.com/opencv/opencv_zoo) | Apache-2.0 |
| MoGe-2 (ViT-S mit Normalen) | Ruicheng Wang u. a., [Microsoft Research](https://github.com/microsoft/MoGe); Bildteil [DINOv2](https://github.com/facebookresearch/dinov2) von Meta (Apache-2.0) | ONNX-Export der Autoren auf [Hugging Face](https://huggingface.co/Ruicheng/moge-2-vits-normal-onnx) | MIT |
| 2xNomosUni Compact | Philip Hofmann ([Phhofm/models](https://github.com/Phhofm/models)), Netz SRVGGNetCompact aus [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN) (Xintao Wang u. a., BSD-3-Clause); auf deinem Rechner nach ONNX umgewandelt | [Hugging Face](https://huggingface.co/Phips/2xNomosUni_compact_multijpg_ldl) | [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/deed.de) |
| YuNet | Shiqi Yu u. a. | OpenCV Model Zoo | MIT |
| SFace | Yaoyao Zhong u. a. | OpenCV Model Zoo | Apache-2.0 |

**Nicht quelloffen, aber nötig:** Unter Windows zeigt Lumenkorn seine Oberfläche mit Microsoft
WebView2, das zu Windows gehört. Die GPU-Fassung von ONNX Runtime braucht das Microsoft Visual C++
Redistributable; fehlt es, weist Lumenkorn darauf hin. Beides liefert Lumenkorn nicht mit.

**Veröffentlichte Verfahren, die Lumenkorn umsetzt:** die Objektivmodelle von Lensfun/Hugin, die DNG-Opcodes WarpRectilinear und FixVignetteRadial, die Bedeutung der Sony-Korrekturdaten nach den Vorarbeiten von [darktable](https://github.com/darktable-org/darktable) und [RawTherapee](https://github.com/Beep6581/RawTherapee) (dafür ohne deren Code), die Panasonic-Verzeichnungsdaten in RW2-Dateien nach den Notizen von Raphaël Rigo ([trou/panasonic-rw2](https://github.com/trou/panasonic-rw2)), aus darktable nach Rust übersetzt: RCD-Demosaicing (Luis Sanz Rodríguez),
die Lichter-Rekonstruktion „inpaint opposed“ (garagecoder und Iain vom G'MIC-Team sowie Hanno Schwalm), Farbkalibrierung mit CAT16 und der Sigmoid-Tonwertzuordner,
Markesteijn-Demosaicing für X-Trans (Frank Markesteijn, über rawler), Oklab/Oklch (Björn Ottosson), Dark Channel
Prior (Kaiming He u. a.) als Grundlage für „Dunst entfernen“, Harris-Ecken, BRIEF, RANSAC und
Hartley-Normierung zum Ausrichten, Laplace-Pyramiden (Burt und Adelson) für Focus Stacking,
Rückprojektion (Michal Irani und Shmuel Peleg), damit die Super-Auflösung Farben und Helligkeit
des Originals behält, der geführte Filter (Kaiming He, Jian Sun und Xiaoou Tang), die Schätzung
von Brennweite und Tiefenverschiebung aus MoGe und Interleaved Gradient Noise (Jorge Jimenez) für die
Schatten der Neubelichtung.

**Zum Entwickeln und Testen:** [TypeScript](https://github.com/microsoft/TypeScript),
[Vite](https://github.com/vitejs/vite), [svelte-check](https://github.com/sveltejs/language-tools),
[Vitest](https://github.com/vitest-dev/vitest),
die [Tauri-CLI](https://github.com/tauri-apps/tauri), [Mesa](https://www.mesa3d.org) (lavapipe für
GPU-Tests in der CI), [tempfile](https://github.com/Stebalien/tempfile) und die RAW-Beispiele aus
[OpenImageIO-images](https://github.com/AcademySoftwareFoundation/OpenImageIO-images), mit denen die
CI jedes rawler-Update prüft.

## Entwickeln am Code

Voraussetzungen: Rust 1.95 (in `rust-toolchain.toml` festgelegt, rustup installiert es selbst),
Node.js ab 20 und die Tauri-Systemabhängigkeiten:

- **Windows:** Microsoft C++ Build Tools und WebView2 (ab Windows 10 meist vorhanden).
- **Linux (Debian/Ubuntu):** `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev libayatana-appindicator3-dev libdbus-1-dev build-essential`
- Details: <https://v2.tauri.app/start/prerequisites/>

```bash
npm install
npm run tauri dev        # App mit Hot-Reload starten
npm run tauri build      # Installer bauen
npm run dev              # nur die Oberfläche im Browser, mit Beispieldaten
LUMENKORN_DATA_DIR=/tmp/lk npm run tauri dev   # mit eigenem Katalog und Cache (echten Katalog nicht anfassen)

cargo test --workspace                                               # alle Tests
cargo run -p lumenkorn-core --example scan -- ~/Bilder               # Scan ohne GUI
cargo run -p lumenkorn-develop --example develop -- in.NEF out.jpg '{"exposure":0.5}'
cargo run --release -p lumenkorn-develop --example bench             # CPU gegen GPU
cargo run --release -p lumenkorn-develop --example merge -- in.CR2 /tmp/merge-test

# Tests mit echten Dateien (optional)
LUMENKORN_TEST_RAW=/ordner/mit/raws cargo test -p lumenkorn-develop
LUMENKORN_TEST_ORT=/pfad/libonnxruntime.so LUMENKORN_TEST_MODEL=/pfad/modell cargo test -p lumenkorn-ai
LUMENKORN_TEST_ORT=/pfad/libonnxruntime.so LUMENKORN_TEST_SEG=/pfad/masken cargo test -p lumenkorn-ai --test segment
LUMENKORN_TEST_ORT=/pfad/libonnxruntime.so LUMENKORN_TEST_DENOISE=/pfad cargo test -p lumenkorn-ai --test denoise
LUMENKORN_TEST_ORT=/pfad/libonnxruntime.so LUMENKORN_TEST_FACES=/pfad cargo test -p lumenkorn-ai --test faces
LUMENKORN_TEST_ORT=/pfad/libonnxruntime.so LUMENKORN_TEST_LAMA=/pfad/lama.onnx LUMENKORN_TEST_IMAGE=/pfad/foto.jpg cargo test --release -p lumenkorn-ai --test inpaint
# GPU gegen CPU (ohne Grafikkarte: Mesa lavapipe)
LUMENKORN_GPU_SOFTWARE=1 cargo test -p lumenkorn-develop --test gpu
LUMENKORN_TEST_ORT_GPU=/pfad/runtime-webgpu/libonnxruntime.so LUMENKORN_TEST_DENOISE=/pfad LUMENKORN_TEST_SEG=/pfad/masken cargo test --release -p lumenkorn-ai --test gpu
```

Vor einem Pull Request: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, `npm run check`, `npm test` und `npm run i18n`.

**Übersetzungen:** Die Texte der Oberfläche stehen im Quelltext auf Deutsch und sind zugleich der
Schlüssel: `t("Ordner hinzufügen")` ergibt auf Englisch „Add folder“. Die englischen Texte liegen in
`src/lib/i18n/en/*.ts`. Für Wörter mit mehreren Bedeutungen sucht `tc("kontext", "…")` unter
`"kontext|…"`. Meldungen aus Rust: `tr!("deutsch", "english")`. `npm run i18n` meldet fehlende
Übersetzungen und abweichende Platzhalter.

**Abhängigkeiten:** Dependabot prüft jeden Montag Rust-Crates, npm-Pakete und GitHub-Actions. Kleine
Updates werden nach grüner CI automatisch übernommen, dabei entsteht eine neue Nightly-MSI.
Inkompatible Sprünge bekommen das Label `manual-review` und bleiben offen. Jede neue rawler-Version
prüft die CI mit echten RAWs mehrerer Kameras. Rust-Version, KI-Modelle und ONNX Runtime sind bewusst
festgelegt und werden von Hand aktualisiert.

**Build auf GitHub:** Ein Versions-Tag wie `v1.2.12` baut auf GitHub Actions die Installer für
Windows und Linux und hebt sie 14 Tage als Artefakt auf, ohne Signaturschlüssel und ohne ein Release
anzulegen. Von Hand gestartet (Actions → Release → Run workflow) macht der Workflow dasselbe.

**Releases entstehen lokal:** In VS Code **Terminal → Aufgabe ausführen → „Lumenkorn: Release
bauen“** (oder `node tools/release_local.mjs`) baut die Windows-Installer, fragt in einem eigenen
Fenster nach dem Passwort des Signaturschlüssels, signiert, erzeugt `latest.json` und prüft die
Signaturen. Der Schlüssel wird in `~/.tauri` gesucht, sonst lässt er sich im Fenster auswählen. Die
Schritte laufen auch einzeln (`build`, `sign`, `verify`). Danach prüft
`python tools/publish_release.py . <Version>` die Dateien noch einmal, legt das veröffentlichte
Release mit dem Tag `v<Version>` und dem Abschnitt der Version aus dem CHANGELOG an und lädt die
beiden MSI und `latest.json` hoch. Ab dann bieten installierte Programme das Update an.

## Android

Der Rust-Code ist für Android vorbereitet, die Oberfläche passt sich schmalen Bildschirmen an.
Gebaut und getestet ist die Android-Fassung bisher nicht.

```bash
# Android Studio mit SDK + NDK installieren, ANDROID_HOME und NDK_HOME setzen
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
npm run tauri android init
npm run tauri android dev
```

- **Dateizugriff:** Android erlaubt seit Version 11 keinen freien Zugriff auf Ordnerpfade. Die App
  braucht dafür *Zugriff auf alle Dateien*: nach `tauri android init` in
  `src-tauri/gen/android/app/src/main/AndroidManifest.xml`
  `<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />` ergänzen. Den Pfad
  fragt die App ab (z. B. `/storage/emulated/0/DCIM`).
- **KI:** Für Android gibt es keinen automatischen Download der Laufzeit. `libonnxruntime.so` aus dem
  offiziellen AAR in `<daten>/ki/runtime/` legen; die Modelle lädt die App wie auf dem Desktop.

## Fahrplan

1. Masken: Helligkeitsbereich als Form, KI-Masken auf andere Bilder übertragen.
2. Mehrsprachiges Textmodell für die Inhaltssuche, hierarchische Schlagworte, XMP-Sidecars.
3. GPU-Feinschliff nach Messungen auf echter Hardware, z. B. die Vorschau direkt als Textur zeigen.

## Bekannte Grenzen

- Windows: Ein Projektordner, der beim Hinzufügen nicht erreichbar ist, wird so gespeichert, wie er
  eingegeben wurde. Weicht die Schreibweise dann ab (`d:\fotos` statt `D:\Fotos`), zeigt das Projekt
  die Fotos dieses Ordners nicht.
- Bei JPEGs und anderen fertigen Bildern ist die Temperatur relativ zur Aufnahme, nicht in Kelvin.
- Jede aktive Maskenebene kostet einen weiteren Durchlauf der Tonwert-Pipeline; ohne Grafikkarte wird
  die Vorschau bei vielen Ebenen spürbar langsamer.
- Die Vorschau wird nach dem Rechnen auf der GPU als JPEG an die Oberfläche übergeben. Bei sehr
  schnellen Karten ist das der größere Teil der Zeit.
- Ändert sich eine Originaldatei nach dem Entrauschen, wird das Ergebnis nicht automatisch neu
  berechnet.
- Panoramen über volle 360° gehen noch nicht; Aufnahmen brauchen etwa 20 % Überlappung. Wurde die
  Kamera nicht um den Objektiv-Drehpunkt geschwenkt, zeigen sich im Nahbereich Doppelkonturen.
- Die Schatten der Neubelichtung sind immer etwas weich und nur so genau wie die Karte: Sie kennt nur
  die sichtbare Vorderseite der Dinge. Dünne Teile wie eine Gabel werfen ungenaue Schatten, bei weit
  entfernten Motiven fallen sie kaum auf. Kantenlicht von hinten zeigt bei großer Stärke einen
  schmalen Saum am Umriss.
- Zusammenfügen rechnet in voller Auflösung auf der CPU. Eine HDR-Reihe aus drei 24-MP-RAWs braucht
  etwa 1–2 GB Arbeitsspeicher, Panoramen sind auf 150 MP begrenzt.

## Lizenz

Ab Version 1.0.5 steht Lumenkorn unter der [GNU General Public License, Version 3 oder
neuer](../LICENSE) (GPL-3.0-or-later), weil es aus darktable übersetzten Code enthält
(GPL-3.0-or-later). Die Versionen bis einschließlich 1.0.4 wurden unter MIT OR Apache-2.0
veröffentlicht und bleiben unter diesen Bedingungen verfügbar. Die Sensortabelle
(`crates/lumenkorn-develop/data/rawspeed_sensors.tsv`) stammt aus der Kameradatenbank von rawspeed
(LGPL-2.1-or-later). Die mitgelieferte Lensfun-Datenbank steht unter CC BY-SA 3.0
(`crates/lumenkorn-develop/data/LICENSE-lensfun-db.txt`). rawler steht unter der LGPL-2.1 und wird in den Installern statisch gelinkt; wer
eine geänderte Fassung nutzen will, ändert die Abhängigkeit `rawler` in
`crates/lumenkorn-develop/Cargo.toml` und baut selbst. Die KI-Modelle gehören nicht zu Lumenkorn und
behalten ihre oben genannten Lizenzen.
