# Italian translation for Locus.

translator-credits = sachesi
about-summary = Monitora risorse e termina processi
window-title = Monitor di sistema

shortcuts-navigation = Navigazione
shortcuts-switch-pages = Cambia pagina
shortcuts-search-processes-or-services = Cerca processi o servizi
shortcuts-search-processes = Cerca processi
preferences = Preferenze
menu-actions = Azioni
menu-view = Visualizza
menu-go = Vai
menu-refresh = Aggiorna
menu-add-startup-app = Aggiungi app all’avvio…

signal-permission-denied = Impossibile inviare segnale a { $name }: permesso negato
signal-not-running = { $name } non è più in esecuzione
signal-killed = { $name } terminato forzatamente
signal-ended = { $name } terminato
signal-stopped = { $name } sospeso
signal-continued = { $name } ripreso
signal-sent = Segnale inviato a { $name }

confirm-kill-process-title = Terminare forzatamente il processo?
confirm-kill-process-body = Terminare forzatamente { $name } potrebbe causare la perdita di lavoro non salvato.
action-kill = Termina forzatamente
confirm-end-process-title = Terminare il processo?
confirm-end-process-body = Inviare un segnale di terminazione a { $name }?
action-end = Termina
action-cancel = Annulla
confirm-remove-startup-title = Rimuovere l’app dall’avvio?
confirm-remove-startup-body = { $name } non si avvierà più automaticamente con la sessione.
action-remove = Rimuovi

toast-priority-updated = Priorità aggiornata
toast-priority-denied = Permesso negato per cambiare la priorità
toast-policy-updated = Criterio di scheduling aggiornato
toast-policy-denied = Permesso negato per cambiare il criterio di scheduling
toast-service-updated = Servizio aggiornato: { $unit }
log-no-entries = Nessuna voce di registro trovata.

unit-percent = { $value }%
size-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } byte
    }
unit-rate = { $size }/s
usage-of = { $used } di { $total }
free-of = { $available } liberi di { $total }
unit-celsius = { $value } °C
unit-ghz = { $value } GHz
unit-mhz = { $value } MHz
unit-watts = { $value } W
unit-rpm = { $value } RPM
unit-ms = { $value } ms
unit-seconds = { $value } s
unit-mbps = { $value } Mb/s
uptime-days =
    { $count ->
        [one] { $count } giorno { $time }
       *[other] { $count } giorni { $time }
    }
process-count =
    { $count ->
        [one] { $count } processo
       *[other] { $count } processi
    }
cpu-cores =
    { $count ->
        [one] { $count } core
       *[other] { $count } core
    }
services-failed =
    { $count ->
        [one] { $count } servizio non riuscito
       *[other] { $count } servizi non riusciti
    }

nav-system = Sistema
nav-performance = Prestazioni
page-processes = Processi
page-services = Servizi
page-startup = Avvio
device-cpu = CPU
device-memory = Memoria
device-disk = Disco
device-gpu = GPU
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Rete
gpu-asleep = In sospensione

search = Cerca
processes-empty-title = Nessun processo
processes-no-apps-title = Nessuna app in esecuzione
processes-no-match-title = Nessun processo corrispondente
processes-empty-desc = In attesa dei dati di sistema
processes-no-apps-desc = Apri un’app o passa a Tutti per vedere i processi in background
processes-no-match-desc = Prova un nome, un comando o un PID diverso
arrangement-apps = App
arrangement-tree = Albero
filter-all = Tutti
processes-search-placeholder = Filtra per nome, comando, utente o PID…
column-name = Nome
column-pid = PID
process-stopped = Sospeso
action-details = Dettagli
action-continue = Riprendi
action-stop = Sospendi
action-copy-pid = Copia PID
toast-pid-copied = PID copiato
action-copy-command = Copia comando
toast-command-copied = Comando copiato
action-end-process = Termina processo
action-kill-process = Termina processo forzatamente

status-running = In esecuzione
status-failed = Non riuscito
status-inactive = Inattivo
services-unavailable = Servizi non disponibili
services-loading = Caricamento servizi…
services-no-match-title = Nessun servizio corrispondente
services-no-match-desc = Prova a cancellare il filtro o la ricerca
scope-user = Utente
services-show-failed = Mostra non riusciti
services-search-placeholder = Filtra servizi per unità o descrizione…
column-service = Servizio
column-state = Stato
action-restart = Riavvia
action-start = Avvia
action-disable-at-boot = Disabilita all’avvio
action-enable-at-boot = Abilita all’avvio
action-view-full-log = Visualizza registro completo…
action-copy-unit-name = Copia nome unità
toast-unit-name-copied = Nome unità copiato

details-no-process-title = Nessun processo selezionato
details-no-process-desc = Seleziona un processo per ispezionarne attività, thread e file
details-tab-overview = Panoramica
details-tab-threads = Thread
details-tab-files = File
details-nice = Nice
details-unit = Unità
details-command = Comando
priority-high = Alta
priority-normal = Normale
priority-low = Bassa
priority-foreground = Primo piano
priority-background = Secondo piano
details-priority = Priorità
details-loading-threads = Caricamento thread…
details-no-threads = Nessun thread
details-loading-files = Caricamento file aperti…
permission-denied = Permesso negato
details-files-denied = Impossibile ispezionare i file aperti per questo processo
details-no-files = Nessun file aperto
details-loading-connections = Caricamento connessioni…
details-sockets-denied = Impossibile ispezionare i socket di rete per questo processo
details-no-sockets = Nessun socket aperto
socket-established = Stabilito
socket-listening = In ascolto
socket-time-wait = Time wait
socket-close-wait = Close wait
details-no-service-title = Nessun servizio selezionato
details-no-service-desc = Seleziona un servizio per visualizzarne stato e registri
action-disable = Disabilita
action-enable = Abilita
details-main-pid = PID principale
details-start-time = Ora di avvio
details-unit-file = File unità
details-no-recent-logs = Nessuna voce recente nel registro
details-recent-log = Registro recente
log-find-placeholder = Trova nel registro…
action-copy-log = Copia registro
toast-log-copied = Registro copiato
log-title = Registro

perf-utilization = Utilizzo
perf-core = Core
perf-logical-processors = Processori logici
perf-speed = Frequenza
perf-temperature = Temperatura
perf-load-average = Carico medio
perf-wait-pressure = Pressione di attesa
perf-uptime = Tempo di attività
perf-top-processes = Processi principali
perf-swap = Swap
perf-in-use = In uso
perf-cached = In cache
perf-free = Libera
perf-available = Disponibile
perf-compressed-swap = Swap compresso
perf-memory-pressure = Pressione memoria
perf-composition = Composizione
disk-disconnected = Disco scollegato
disk-read = Lettura
disk-write = Scrittura
disk-read-speed = Velocità di lettura
disk-write-speed = Velocità di scrittura
disk-active-time = Tempo attivo
disk-capacity = Capacità
disk-type = Tipo
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Tempo di risposta
disk-file-systems = File system
net-disconnected = Interfaccia scollegata
net-receiving = Ricezione
net-sending = Invio
net-total-received = Totale ricevuto
net-total-sent = Totale inviato
net-link-speed = Velocità collegamento
net-driver = Driver
net-hardware-address = Indirizzo hardware
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU non disponibile
gpu-engines = Motori
gpu-video-memory = Memoria video
gpu-power = Potenza
gpu-clock = Clock
gpu-fan = Ventola
gpu-pci-slot = Slot PCI

range-1-minute = 1 minuto
range-2-minutes = 2 minuti
range-5-minutes = 5 minuti
range-1-min = 1 min
range-2-min = 2 min
range-5-min = 5 min
prefs-sampling = Campionamento
prefs-performance-interval = Intervallo prestazioni
prefs-performance-interval-desc = Secondi tra aggiornamenti nelle pagine delle prestazioni
prefs-processes-interval = Intervallo processi
prefs-processes-interval-desc = Secondi tra aggiornamenti nella pagina Processi
prefs-graph-history = Cronologia grafici
prefs-display = Visualizzazione
prefs-binary-units = Unità binarie
prefs-binary-units-desc = Calcola le dimensioni in multipli di 1024 (KiB, MiB, GiB) anziché 1000
prefs-all-users = Processi di tutti gli utenti
prefs-all-users-desc = Mostra i processi appartenenti a tutti gli utenti sul sistema
prefs-general = Generali

startup-boot-time = Tempo di avvio
startup-add-app = Aggiungi app…
boot-firmware = Firmware
boot-loader = Bootloader
boot-kernel = Kernel
boot-session = Sessione
startup-empty-title = Nessuna app all’avvio
startup-empty-desc = Le app aggiunte qui si avviano automaticamente con la sessione
startup-apps = App all’avvio
startup-slowest-services = Servizi più lenti all’avvio
startup-search-apps-placeholder = Cerca app installate…
startup-no-matching-apps = Nessuna app corrispondente
startup-add-dialog-title = Aggiungi app all’avvio
