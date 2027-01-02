# German translation for Locus.

translator-credits = sachesi
about-summary = Ressourcen überwachen und Prozesse beenden
window-title = Systemüberwachung

shortcuts-navigation = Navigation
shortcuts-switch-pages = Seiten wechseln
shortcuts-search-processes-or-services = Prozesse oder Dienste durchsuchen
shortcuts-search-processes = Prozesse durchsuchen
preferences = Einstellungen
menu-actions = Aktionen
menu-view = Ansicht
menu-go = Gehe zu
menu-refresh = Aktualisieren
menu-add-startup-app = Startprogramm hinzufügen…

signal-permission-denied = Signal an { $name } nicht möglich: Zugriff verweigert
signal-not-running = { $name } läuft nicht mehr
signal-killed = { $name } sofort beendet
signal-ended = { $name } beendet
signal-stopped = { $name } angehalten
signal-continued = { $name } fortgesetzt
signal-sent = Signal an { $name } gesendet

confirm-kill-process-title = Prozess sofort beenden?
confirm-kill-process-body = Das erzwungene Beenden von { $name } kann zum Verlust ungespeicherter Arbeit führen.
action-kill = Sofort beenden
confirm-end-process-title = Prozess beenden?
confirm-end-process-body = Ein Beendigungssignal an { $name } senden?
action-end = Beenden
action-cancel = Abbrechen
confirm-remove-startup-title = Startprogramm entfernen?
confirm-remove-startup-body = { $name } wird nicht mehr automatisch mit Ihrer Sitzung gestartet.
action-remove = Entfernen

toast-priority-updated = Priorität aktualisiert
toast-priority-denied = Zugriff beim Ändern der Priorität verweigert
toast-policy-updated = Planungsrichtlinie aktualisiert
toast-policy-denied = Zugriff beim Ändern der Planungsrichtlinie verweigert
toast-service-updated = Dienst aktualisiert: { $unit }
log-no-entries = Keine Protokolleinträge gefunden.

unit-percent = { $value }%
size-bytes =
    { $count ->
        [one] { $count } Byte
       *[other] { $count } Bytes
    }
unit-rate = { $size }/s
usage-of = { $used } von { $total }
free-of = { $available } frei von { $total }
unit-celsius = { $value } °C
unit-ghz = { $value } GHz
unit-mhz = { $value } MHz
unit-watts = { $value } W
unit-rpm = { $value } U/min
unit-ms = { $value } ms
unit-seconds = { $value } s
unit-mbps = { $value } Mbit/s
uptime-days =
    { $count ->
        [one] { $count } Tag { $time }
       *[other] { $count } Tage { $time }
    }
process-count =
    { $count ->
        [one] { $count } Prozess
       *[other] { $count } Prozesse
    }
cpu-cores =
    { $count ->
        [one] { $count } Kern
       *[other] { $count } Kerne
    }
services-failed =
    { $count ->
        [one] { $count } Dienst fehlgeschlagen
       *[other] { $count } Dienste fehlgeschlagen
    }

nav-system = System
nav-performance = Leistung
page-processes = Prozesse
page-services = Dienste
page-startup = Autostart
device-cpu = CPU
device-memory = Arbeitsspeicher
device-disk = Laufwerk
device-gpu = GPU
link-wifi = WLAN
link-ethernet = Ethernet
link-network = Netzwerk
gpu-asleep = Ruhezustand

search = Suchen
processes-empty-title = Keine Prozesse
processes-no-apps-title = Keine laufenden Apps
processes-no-match-title = Keine passenden Prozesse
processes-empty-desc = Warte auf Systemdaten
processes-no-apps-desc = Öffnen Sie eine App oder wechseln Sie zu „Alle“, um Hintergrundprozesse zu sehen
processes-no-match-desc = Versuchen Sie einen anderen Namen, Befehl oder eine andere PID
arrangement-apps = Apps
arrangement-tree = Baum
filter-all = Alle
processes-search-placeholder = Nach Name, Befehl, Benutzer oder PID filtern…
column-name = Name
column-pid = PID
process-stopped = Angehalten
action-details = Details
action-continue = Fortsetzen
action-stop = Anhalten
action-copy-pid = PID kopieren
toast-pid-copied = PID kopiert
action-copy-command = Befehl kopieren
toast-command-copied = Befehl kopiert
action-end-process = Prozess beenden
action-kill-process = Prozess sofort beenden

status-running = Läuft
status-failed = Fehlgeschlagen
status-inactive = Inaktiv
services-unavailable = Dienste nicht verfügbar
services-loading = Dienste werden geladen…
services-no-match-title = Keine passenden Dienste
services-no-match-desc = Versuchen Sie, den Filter oder Suchbegriff zu leeren
scope-user = Benutzer
services-show-failed = Fehlgeschlagene anzeigen
services-search-placeholder = Dienste nach Unit oder Beschreibung filtern…
column-service = Dienst
column-state = Status
action-restart = Neu starten
action-start = Starten
action-disable-at-boot = Beim Start deaktivieren
action-enable-at-boot = Beim Start aktivieren
action-view-full-log = Vollständiges Protokoll anzeigen…
action-copy-unit-name = Unit-Namen kopieren
toast-unit-name-copied = Unit-Name kopiert

details-no-process-title = Kein Prozess ausgewählt
details-no-process-desc = Wählen Sie einen Prozess, um Aktivität, Threads und Dateien einzusehen
details-tab-overview = Übersicht
details-tab-threads = Threads
details-tab-files = Dateien
details-nice = Nice-Wert
details-unit = Unit
details-command = Befehl
priority-high = Hoch
priority-normal = Normal
priority-low = Niedrig
priority-foreground = Vordergrund
priority-background = Hintergrund
details-priority = Priorität
details-loading-threads = Threads werden geladen…
details-no-threads = Keine Threads
details-loading-files = Geöffnete Dateien werden geladen…
permission-denied = Zugriff verweigert
details-files-denied = Geöffnete Dateien dieses Prozesses können nicht eingesehen werden
details-no-files = Keine geöffneten Dateien
details-loading-connections = Verbindungen werden geladen…
details-sockets-denied = Netzwerksockets dieses Prozesses können nicht eingesehen werden
details-no-sockets = Keine offenen Sockets
socket-established = Verbunden
socket-listening = Lauschend
socket-time-wait = Time Wait
socket-close-wait = Close Wait
details-no-service-title = Kein Dienst ausgewählt
details-no-service-desc = Wählen Sie einen Dienst, um Status und Protokolle anzuzeigen
action-disable = Deaktivieren
action-enable = Aktivieren
details-main-pid = Haupt-PID
details-start-time = Startzeit
details-unit-file = Unit-Datei
details-no-recent-logs = Keine aktuellen Protokolleinträge
details-recent-log = Aktuelles Protokoll
log-find-placeholder = Im Protokoll suchen…
action-copy-log = Protokoll kopieren
toast-log-copied = Protokoll kopiert
log-title = Protokoll

perf-utilization = Auslastung
perf-core = Kern
perf-logical-processors = Logische Prozessoren
perf-speed = Taktfrequenz
perf-temperature = Temperatur
perf-load-average = Durchschnittslast
perf-wait-pressure = Wartedruck
perf-uptime = Betriebszeit
perf-top-processes = Aktivste Prozesse
perf-swap = Auslagerung
perf-in-use = Verwendet
perf-cached = Zwischengespeichert
perf-free = Frei
perf-available = Verfügbar
perf-compressed-swap = Komprimierte Auslagerung
perf-memory-pressure = Speicherdruck
perf-composition = Zusammensetzung
disk-disconnected = Laufwerk getrennt
disk-read = Lesen
disk-write = Schreiben
disk-read-speed = Lesegeschwindigkeit
disk-write-speed = Schreibgeschwindigkeit
disk-active-time = Aktive Zeit
disk-capacity = Kapazität
disk-type = Typ
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Antwortzeit
disk-file-systems = Dateisysteme
net-disconnected = Schnittstelle getrennt
net-receiving = Empfangen
net-sending = Senden
net-total-received = Gesamt empfangen
net-total-sent = Gesamt gesendet
net-link-speed = Verbindungsgeschwindigkeit
net-driver = Treiber
net-hardware-address = Hardware-Adresse
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU nicht verfügbar
gpu-engines = Recheneinheiten
gpu-video-memory = Videospeicher
gpu-power = Leistung
gpu-clock = Takt
gpu-fan = Lüfter
gpu-pci-slot = PCI-Steckplatz

range-1-minute = 1 Minute
range-2-minutes = 2 Minuten
range-5-minutes = 5 Minuten
range-1-min = 1 Min.
range-2-min = 2 Min.
range-5-min = 5 Min.
prefs-sampling = Abtastung
prefs-performance-interval = Leistungsintervall
prefs-performance-interval-desc = Sekunden zwischen Aktualisierungen auf Leistungsseiten
prefs-processes-interval = Prozessintervall
prefs-processes-interval-desc = Sekunden zwischen Aktualisierungen auf der Prozessseite
prefs-graph-history = Diagrammverlauf
prefs-display = Darstellung
prefs-binary-units = Binäre Einheiten
prefs-binary-units-desc = Größen in 1024er-Schritten (KiB, MiB, GiB) statt 1000er-Schritten berechnen
prefs-all-users = Prozesse aller Benutzer
prefs-all-users-desc = Prozesse aller Benutzer auf dem System anzeigen
prefs-general = Allgemein

startup-boot-time = Startzeit
startup-add-app = App hinzufügen…
boot-firmware = Firmware
boot-loader = Bootloader
boot-kernel = Kernel
boot-session = Sitzung
startup-empty-title = Keine Startprogramme
startup-empty-desc = Hier hinzugefügte Apps starten automatisch mit Ihrer Sitzung
startup-apps = Startprogramme
startup-slowest-services = Langsamste Startdienste
startup-search-apps-placeholder = Installierte Apps durchsuchen…
startup-no-matching-apps = Keine passenden Apps
startup-add-dialog-title = Startprogramm hinzufügen
