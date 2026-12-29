# Ukrainian translation for Locus.

translator-credits = sachesi
about-summary = Стежте за ресурсами й завершуйте процеси
window-title = Системний монітор

shortcuts-navigation = Навігація
shortcuts-switch-pages = Перемикання сторінок
shortcuts-search-processes-or-services = Пошук процесів або служб
shortcuts-search-processes = Пошук процесів
preferences = Налаштування
menu-actions = Дії
menu-view = Перегляд
menu-go = Перехід
menu-refresh = Оновити
menu-add-startup-app = Додати в автозапуск…

signal-permission-denied = Не вдалося надіслати сигнал «{ $name }»: відмовлено в доступі
signal-not-running = «{ $name }» уже не працює
signal-killed = Примусово завершено «{ $name }»
signal-ended = Завершено «{ $name }»
signal-stopped = Зупинено «{ $name }»
signal-continued = Продовжено «{ $name }»
signal-sent = Надіслано сигнал «{ $name }»

confirm-kill-process-title = Примусово завершити процес?
confirm-kill-process-body = Примусове завершення «{ $name }» може призвести до втрати незбережених даних.
action-kill = Убити
confirm-end-process-title = Завершити процес?
confirm-end-process-body = Надіслати сигнал завершення процесу «{ $name }»?
action-end = Завершити
action-cancel = Скасувати
confirm-remove-startup-title = Прибрати програму з автозапуску?
confirm-remove-startup-body = «{ $name }» більше не запускатиметься автоматично разом із сеансом.
action-remove = Прибрати

toast-priority-updated = Пріоритет оновлено
toast-priority-denied = Відмовлено в доступі для зміни пріоритету
toast-policy-updated = Політику планування оновлено
toast-policy-denied = Відмовлено в доступі для зміни політики планування
toast-service-updated = Службу оновлено: { $unit }
log-no-entries = Записів журналу не знайдено.

unit-percent = { $value } %
size-bytes =
    { $count ->
        [one] { $count } байт
        [few] { $count } байти
        [many] { $count } байтів
       *[other] { $count } байтів
    }
unit-rate = { $size }/с
usage-of = { $used } з { $total }
free-of = вільно { $available } з { $total }
unit-celsius = { $value } °C
unit-ghz = { $value } ГГц
unit-mhz = { $value } МГц
unit-watts = { $value } Вт
unit-rpm = { $value } об/хв
unit-ms = { $value } мс
unit-seconds = { $value } с
unit-mbps = { $value } Мбіт/с
uptime-days =
    { $count ->
        [one] { $count } день { $time }
        [few] { $count } дні { $time }
        [many] { $count } днів { $time }
       *[other] { $count } днів { $time }
    }
process-count =
    { $count ->
        [one] { $count } процес
        [few] { $count } процеси
        [many] { $count } процесів
       *[other] { $count } процесів
    }
cpu-cores =
    { $count ->
        [one] { $count } ядро
        [few] { $count } ядра
        [many] { $count } ядер
       *[other] { $count } ядер
    }
services-failed =
    { $count ->
        [one] Збій { $count } служби
        [few] Збій { $count } служб
        [many] Збій { $count } служб
       *[other] Збій { $count } служб
    }

nav-system = Система
nav-performance = Продуктивність
page-processes = Процеси
page-services = Служби
page-startup = Автозапуск
device-cpu = ЦП
device-memory = Пам’ять
device-disk = Диск
device-gpu = ГП
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Мережа
gpu-asleep = Спить

search = Пошук
processes-empty-title = Немає процесів
processes-no-apps-title = Немає запущених програм
processes-no-match-title = Немає відповідних процесів
processes-empty-desc = Очікування системних показників
processes-no-apps-desc = Відкрийте програму або перемкніться на «Усі», щоб переглянути фонові процеси
processes-no-match-desc = Спробуйте іншу назву, команду або PID
arrangement-apps = Програми
arrangement-tree = Дерево
filter-all = Усі
processes-search-placeholder = Фільтр за назвою, командою, користувачем або PID…
column-name = Назва
column-pid = PID
process-stopped = Зупинено
action-details = Подробиці
action-continue = Продовжити
action-stop = Зупинити
action-copy-pid = Копіювати PID
toast-pid-copied = PID скопійовано
action-copy-command = Копіювати команду
toast-command-copied = Команду скопійовано
action-end-process = Завершити процес
action-kill-process = Завершити примусово

status-running = Працює
status-failed = Збій
status-inactive = Неактивні
services-unavailable = Служби недоступні
services-loading = Завантаження служб…
services-no-match-title = Відповідних служб немає
services-no-match-desc = Спробуйте скинути фільтр або пошуковий запит
scope-user = Користувач
services-show-failed = Показати зі збоєм
services-search-placeholder = Фільтр служб за юнітом або описом…
column-service = Служба
column-state = Стан
action-restart = Перезапустити
action-start = Запустити
action-disable-at-boot = Вимкнути автозапуск
action-enable-at-boot = Увімкнути автозапуск
action-view-full-log = Повний журнал…
action-copy-unit-name = Копіювати назву юніта
toast-unit-name-copied = Назву юніта скопійовано

details-no-process-title = Процес не вибрано
details-no-process-desc = Виберіть процес, щоб переглянути його активність, потоки й файли
details-tab-overview = Огляд
details-tab-threads = Потоки
details-tab-files = Файли
details-nice = Рівень пріоритету
details-unit = Юніт
details-command = Команда
priority-high = Високий
priority-normal = Звичайний
priority-low = Низький
priority-foreground = Основний
priority-background = Фоновий
details-priority = Пріоритет
details-loading-threads = Завантаження потоків…
details-no-threads = Немає потоків
details-loading-files = Завантаження відкритих файлів…
permission-denied = Відмовлено в доступі
details-files-denied = Не вдалося переглянути відкриті файли цього процесу
details-no-files = Немає відкритих файлів
details-loading-connections = Завантаження з’єднань…
details-sockets-denied = Не вдалося переглянути мережеві сокети цього процесу
details-no-sockets = Немає відкритих сокетів
socket-established = Встановлено
socket-listening = Очікує з’єднань
socket-time-wait = Очікування тайм-ауту
socket-close-wait = Очікування закриття
details-no-service-title = Службу не вибрано
details-no-service-desc = Виберіть службу, щоб переглянути її стан і журнали
action-disable = Вимкнути
action-enable = Увімкнути
details-main-pid = Головний PID
details-start-time = Час запуску
details-unit-file = Файл юніта
details-no-recent-logs = Немає нещодавніх записів журналу
details-recent-log = Нещодавній журнал
log-find-placeholder = Пошук у журналі…
action-copy-log = Копіювати журнал
toast-log-copied = Журнал скопійовано
log-title = Журнал

perf-utilization = Навантаження
perf-core = Ядро
perf-logical-processors = Логічні процесори
perf-speed = Частота
perf-temperature = Температура
perf-load-average = Середнє навантаження
perf-wait-pressure = Тиск очікування
perf-uptime = Час роботи
perf-top-processes = Найактивніші процеси
perf-swap = Підкачка
perf-in-use = Використовується
perf-cached = Кеш
perf-free = Вільно
perf-available = Доступно
perf-compressed-swap = Стиснута підкачка
perf-memory-pressure = Тиск пам’яті
perf-composition = Склад
disk-disconnected = Диск від’єднано
disk-read = Читання
disk-write = Запис
disk-read-speed = Швидкість читання
disk-write-speed = Швидкість запису
disk-active-time = Час активності
disk-capacity = Місткість
disk-type = Тип
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Час відгуку
disk-file-systems = Файлові системи
net-disconnected = Інтерфейс від’єднано
net-receiving = Отримання
net-sending = Надсилання
net-total-received = Усього отримано
net-total-sent = Усього надіслано
net-link-speed = Швидкість з’єднання
net-driver = Драйвер
net-hardware-address = Апаратна адреса
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = ГП недоступний
gpu-engines = Блоки
gpu-video-memory = Відеопам’ять
gpu-power = Потужність
gpu-clock = Частота
gpu-fan = Вентилятор
gpu-pci-slot = Слот PCI

range-1-minute = 1 хвилина
range-2-minutes = 2 хвилини
range-5-minutes = 5 хвилин
range-1-min = 1 хв
range-2-min = 2 хв
range-5-min = 5 хв
prefs-sampling = Опитування
prefs-performance-interval = Інтервал продуктивності
prefs-performance-interval-desc = Секунд між оновленнями на сторінках продуктивності
prefs-processes-interval = Інтервал процесів
prefs-processes-interval-desc = Секунд між оновленнями на сторінці «Процеси»
prefs-graph-history = Історія графіків
prefs-display = Відображення
prefs-binary-units = Двійкові одиниці
prefs-binary-units-desc = Рахувати розміри по 1024 (КіБ, МіБ, ГіБ) замість 1000
prefs-all-users = Процеси всіх користувачів
prefs-all-users-desc = Показувати процеси всіх користувачів системи
prefs-general = Загальні

startup-boot-time = Час завантаження
startup-add-app = Додати програму…
boot-firmware = Мікропрограма
boot-loader = Завантажувач
boot-kernel = Ядро
boot-session = Сеанс
startup-empty-title = Немає програм автозапуску
startup-empty-desc = Додані сюди програми запускаються автоматично разом із сеансом
startup-apps = Програми автозапуску
startup-slowest-services = Найповільніші служби завантаження
startup-search-apps-placeholder = Пошук встановлених програм…
startup-no-matching-apps = Немає відповідних програм
startup-add-dialog-title = Додати в автозапуск
