# Polish translation for Locus.

translator-credits = sachesi
about-summary = Monitoruj zasoby i kończ procesy
window-title = Monitor systemu

shortcuts-navigation = Nawigacja
shortcuts-switch-pages = Przełącz strony
shortcuts-search-processes-or-services = Szukaj procesów lub usług
shortcuts-search-processes = Szukaj procesów
preferences = Preferencje
menu-actions = Czynności
menu-view = Widok
menu-go = Przejdź
menu-refresh = Odśwież
menu-add-startup-app = Dodaj aplikację startową…

signal-permission-denied = Nie można wysłać sygnału do { $name }: brak uprawnień
signal-not-running = { $name } już nie działa
signal-killed = Wymuszono zamknięcie { $name }
signal-ended = Zakończono { $name }
signal-stopped = Wstrzymano { $name }
signal-continued = Wznowiono { $name }
signal-sent = Wysłano sygnał do { $name }

confirm-kill-process-title = Wymusić zamknięcie procesu?
confirm-kill-process-body = Wymuszenie zamknięcia { $name } może spowodować utratę niezapisanej pracy.
action-kill = Wymuś zamknięcie
confirm-end-process-title = Zakończyć proces?
confirm-end-process-body = Wysłać sygnał zakończenia do { $name }?
action-end = Zakończ
action-cancel = Anuluj
confirm-remove-startup-title = Usunąć aplikację startową?
confirm-remove-startup-body = { $name } nie będzie już uruchamiany automatycznie podczas sesji.
action-remove = Usuń

toast-priority-updated = Zaktualizowano priorytet
toast-priority-denied = Brak uprawnień do zmiany priorytetu
toast-policy-updated = Zaktualizowano politykę szeregowania
toast-policy-denied = Brak uprawnień do zmiany polityki szeregowania
toast-service-updated = Zaktualizowano usługę: { $unit }
log-no-entries = Nie znaleziono wpisów dziennika.

unit-percent = { $value }%
size-bytes =
    { $count ->
        [one] { $count } bajt
        [few] { $count } bajty
        [many] { $count } bajtów
       *[other] { $count } bajtów
    }
unit-rate = { $size }/s
usage-of = { $used } z { $total }
free-of = { $available } wolne z { $total }
unit-celsius = { $value } °C
unit-ghz = { $value } GHz
unit-mhz = { $value } MHz
unit-watts = { $value } W
unit-rpm = { $value } obr./min
unit-ms = { $value } ms
unit-seconds = { $value } s
unit-mbps = { $value } Mb/s
uptime-days =
    { $count ->
        [one] { $count } dzień { $time }
        [few] { $count } dni { $time }
        [many] { $count } dni { $time }
       *[other] { $count } dni { $time }
    }
process-count =
    { $count ->
        [one] { $count } proces
        [few] { $count } procesy
        [many] { $count } procesów
       *[other] { $count } procesów
    }
cpu-cores =
    { $count ->
        [one] { $count } rdzeń
        [few] { $count } rdzenie
        [many] { $count } rdzeni
       *[other] { $count } rdzeni
    }
services-failed =
    { $count ->
        [one] Awaria { $count } usługi
        [few] Awaria { $count } usług
        [many] Awaria { $count } usług
       *[other] Awaria { $count } usług
    }

nav-system = System
nav-performance = Wydajność
page-processes = Procesy
page-services = Usługi
page-startup = Uruchamianie
device-cpu = Procesor
device-memory = Pamięć
device-disk = Dysk
device-gpu = GPU
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Sieć
gpu-asleep = Uśpiony

search = Szukaj
processes-empty-title = Brak procesów
processes-no-apps-title = Brak działających aplikacji
processes-no-match-title = Brak pasujących procesów
processes-empty-desc = Oczekiwanie na odczyty systemu
processes-no-apps-desc = Otwórz aplikację lub przełącz na Wszystkie, aby zobaczyć procesy w tle
processes-no-match-desc = Spróbuj innej nazwy, polecenia lub PID
arrangement-apps = Aplikacje
arrangement-tree = Drzewo
filter-all = Wszystkie
processes-search-placeholder = Filtruj według nazwy, polecenia, użytkownika lub PID…
column-name = Nazwa
column-pid = PID
process-stopped = Wstrzymany
action-details = Szczegóły
action-continue = Wznów
action-stop = Wstrzymaj
action-copy-pid = Kopiuj PID
toast-pid-copied = Skopiowano PID
action-copy-command = Kopiuj polecenie
toast-command-copied = Skopiowano polecenie
action-end-process = Zakończ proces
action-kill-process = Wymuś zamknięcie procesu

status-running = Działa
status-failed = Błąd
status-inactive = Nieaktywna
services-unavailable = Usługi niedostępne
services-loading = Wczytywanie usług…
services-no-match-title = Brak pasujących usług
services-no-match-desc = Spróbuj wyczyścić filtr lub zapytanie wyszukiwania
scope-user = Użytkownik
services-show-failed = Pokaż z błędem
services-search-placeholder = Filtruj usługi według jednostki lub opisu…
column-service = Usługa
column-state = Stan
action-restart = Uruchom ponownie
action-start = Uruchom
action-disable-at-boot = Wyłącz przy rozruchu
action-enable-at-boot = Włącz przy rozruchu
action-view-full-log = Wyświetl pełny dziennik…
action-copy-unit-name = Kopiuj nazwę jednostki
toast-unit-name-copied = Skopiowano nazwę jednostki

details-no-process-title = Nie wybrano procesu
details-no-process-desc = Wybierz proces, aby sprawdzić jego aktywność, wątki i pliki
details-tab-overview = Przegląd
details-tab-threads = Wątki
details-tab-files = Pliki
details-nice = Nice
details-unit = Jednostka
details-command = Polecenie
priority-high = Wysoki
priority-normal = Normalny
priority-low = Niski
priority-foreground = Pierwszoplanowy
priority-background = W tle
details-priority = Priorytet
details-loading-threads = Wczytywanie wątków…
details-no-threads = Brak wątków
details-loading-files = Wczytywanie otwartych plików…
permission-denied = Brak uprawnień
details-files-denied = Nie można sprawdzić otwartych plików tego procesu
details-no-files = Brak otwartych plików
details-loading-connections = Wczytywanie połączeń…
details-sockets-denied = Nie można sprawdzić gniazd sieciowych tego procesu
details-no-sockets = Brak otwartych gniazd
socket-established = Nawiązane
socket-listening = Nasłuchuje
socket-time-wait = Time wait
socket-close-wait = Close wait
details-no-service-title = Nie wybrano usługi
details-no-service-desc = Wybierz usługę, aby zobaczyć jej stan i dzienniki
action-disable = Wyłącz
action-enable = Włącz
details-main-pid = Główny PID
details-start-time = Czas uruchomienia
details-unit-file = Plik jednostki
details-no-recent-logs = Brak ostatnich wpisów dziennika
details-recent-log = Ostatni dziennik
log-find-placeholder = Znajdź w dzienniku…
action-copy-log = Kopiuj dziennik
toast-log-copied = Skopiowano dziennik
log-title = Dziennik

perf-utilization = Wykorzystanie
perf-core = Rdzeń
perf-logical-processors = Procesory logiczne
perf-speed = Taktowanie
perf-temperature = Temperatura
perf-load-average = Średnie obciążenie
perf-wait-pressure = Presja oczekiwania
perf-uptime = Czas działania
perf-top-processes = Najaktywniejsze procesy
perf-swap = Partycja wymiany
perf-in-use = Używana
perf-cached = W pamięci podręcznej
perf-free = Wolna
perf-available = Dostępna
perf-compressed-swap = Skompresowana wymiana
perf-memory-pressure = Presja pamięci
perf-composition = Skład
disk-disconnected = Dysk odłączony
disk-read = Odczyt
disk-write = Zapis
disk-read-speed = Prędkość odczytu
disk-write-speed = Prędkość zapisu
disk-active-time = Czas aktywności
disk-capacity = Pojemność
disk-type = Typ
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Czas odpowiedzi
disk-file-systems = Systemy plików
net-disconnected = Interfejs odłączony
net-receiving = Odbieranie
net-sending = Wysyłanie
net-total-received = Łącznie odebrano
net-total-sent = Łącznie wysłano
net-link-speed = Prędkość łącza
net-driver = Sterownik
net-hardware-address = Adres sprzętowy
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU niedostępne
gpu-engines = Silniki
gpu-video-memory = Pamięć wideo
gpu-power = Pobór mocy
gpu-clock = Taktowanie
gpu-fan = Wentylator
gpu-pci-slot = Gniazdo PCI

range-1-minute = 1 minuta
range-2-minutes = 2 minuty
range-5-minutes = 5 minut
range-1-min = 1 min
range-2-min = 2 min
range-5-min = 5 min
prefs-sampling = Próbkowanie
prefs-performance-interval = Interwał wydajności
prefs-performance-interval-desc = Sekundy między aktualizacjami na stronach wydajności
prefs-processes-interval = Interwał procesów
prefs-processes-interval-desc = Sekundy między aktualizacjami na stronie Procesy
prefs-graph-history = Historia wykresu
prefs-display = Wyświetlanie
prefs-binary-units = Jednostki binarne
prefs-binary-units-desc = Licz rozmiary w wielokrotnościach 1024 (KiB, MiB, GiB) zamiast 1000
prefs-all-users = Procesy wszystkich użytkowników
prefs-all-users-desc = Pokazuj procesy należące do każdego użytkownika w systemie
prefs-general = Ogólne

startup-boot-time = Czas rozruchu
startup-add-app = Dodaj aplikację…
boot-firmware = Oprogramowanie układowe
boot-loader = Program rozruchowy
boot-kernel = Jądro
boot-session = Sesja
startup-empty-title = Brak aplikacji startowych
startup-empty-desc = Dodane tutaj aplikacje uruchamiają się automatycznie wraz z sesją
startup-apps = Aplikacje startowe
startup-slowest-services = Najwolniejsze usługi rozruchowe
startup-search-apps-placeholder = Szukaj zainstalowanych aplikacji…
startup-no-matching-apps = Brak pasujących aplikacji
startup-add-dialog-title = Dodaj aplikację startową
