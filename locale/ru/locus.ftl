# Russian translation for Locus.

translator-credits = sachesi
about-summary = Следите за ресурсами и завершайте процессы
window-title = Системный монитор

shortcuts-navigation = Навигация
shortcuts-switch-pages = Переключение страниц
shortcuts-search-processes-or-services = Поиск процессов и служб
shortcuts-search-processes = Поиск процессов
preferences = Параметры
menu-actions = Действия
menu-view = Вид
menu-go = Переход
menu-refresh = Обновить
menu-add-startup-app = Добавить в автозапуск…

signal-permission-denied = Не удалось отправить сигнал { $name }: недостаточно прав
signal-not-running = { $name } уже не запущен
signal-killed = Принудительно завершено: { $name }
signal-ended = Завершено: { $name }
signal-stopped = Остановлено: { $name }
signal-continued = Возобновлено: { $name }
signal-sent = Отправлен сигнал: { $name }

confirm-kill-process-title = Завершить процесс принудительно?
confirm-kill-process-body = Принудительное завершение { $name } может привести к потере несохранённых данных.
action-kill = Завершить принудительно
confirm-end-process-title = Завершить процесс?
confirm-end-process-body = Отправить сигнал завершения процессу { $name }?
action-end = Завершить
action-cancel = Отмена
confirm-remove-startup-title = Убрать приложение из автозапуска?
confirm-remove-startup-body = { $name } больше не будет запускаться автоматически при входе в сеанс.
action-remove = Убрать

toast-priority-updated = Приоритет обновлён
toast-priority-denied = Недостаточно прав для изменения приоритета
toast-policy-updated = Политика планирования обновлена
toast-policy-denied = Недостаточно прав для изменения политики планирования
toast-service-updated = Служба обновлена: { $unit }
log-no-entries = Записей в журнале не найдено.

unit-percent = { $value } %
size-bytes =
    { $count ->
        [one] { $count } байт
        [few] { $count } байта
        [many] { $count } байт
       *[other] { $count } байт
    }
unit-rate = { $size }/с
usage-of = { $used } из { $total }
free-of = свободно { $available } из { $total }
unit-celsius = { $value } °C
unit-ghz = { $value } ГГц
unit-mhz = { $value } МГц
unit-watts = { $value } Вт
unit-rpm = { $value } об/мин
unit-ms = { $value } мс
unit-seconds = { $value } с
unit-mbps = { $value } Мбит/с
uptime-days =
    { $count ->
        [one] { $count } день { $time }
        [few] { $count } дня { $time }
        [many] { $count } дней { $time }
       *[other] { $count } дней { $time }
    }
process-count =
    { $count ->
        [one] { $count } процесс
        [few] { $count } процесса
        [many] { $count } процессов
       *[other] { $count } процессов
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
        [one] Сбой { $count } службы
        [few] Сбой { $count } служб
        [many] Сбой { $count } служб
       *[other] Сбой { $count } служб
    }

nav-system = Система
nav-performance = Производительность
page-processes = Процессы
page-services = Службы
page-startup = Автозапуск
device-cpu = ЦП
device-memory = Память
device-disk = Диск
device-gpu = ГП
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Сеть
gpu-asleep = Спит

search = Поиск
processes-empty-title = Процессов нет
processes-no-apps-title = Нет запущенных приложений
processes-no-match-title = Нет подходящих процессов
processes-empty-desc = Ожидание данных системы
processes-no-apps-desc = Откройте приложение или переключитесь на «Все», чтобы увидеть фоновые процессы
processes-no-match-desc = Попробуйте другое имя, команду или PID
arrangement-apps = Приложения
arrangement-tree = Дерево
filter-all = Все
processes-search-placeholder = Фильтр по имени, команде, пользователю или PID…
column-name = Имя
column-pid = PID
process-stopped = Остановлен
action-details = Подробности
action-continue = Продолжить
action-stop = Остановить
action-copy-pid = Скопировать PID
toast-pid-copied = PID скопирован
action-copy-command = Скопировать команду
toast-command-copied = Команда скопирована
action-end-process = Завершить процесс
action-kill-process = Завершить принудительно

status-running = Работает
status-failed = Сбой
status-inactive = Неактивные
services-unavailable = Службы недоступны
services-loading = Загрузка служб…
services-no-match-title = Подходящих служб нет
services-no-match-desc = Попробуйте очистить фильтр или поисковый запрос
scope-user = Пользователь
services-show-failed = Показать сбойные
services-search-placeholder = Фильтр служб по юниту или описанию…
column-service = Служба
column-state = Состояние
action-restart = Перезапустить
action-start = Запустить
action-disable-at-boot = Отключить при загрузке
action-enable-at-boot = Включить при загрузке
action-view-full-log = Открыть полный журнал…
action-copy-unit-name = Скопировать имя юнита
toast-unit-name-copied = Имя юнита скопировано

details-no-process-title = Процесс не выбран
details-no-process-desc = Выберите процесс, чтобы посмотреть его активность, потоки и файлы
details-tab-overview = Обзор
details-tab-threads = Потоки
details-tab-files = Файлы
details-nice = Уровень приоритета
details-unit = Юнит
details-command = Команда
priority-high = Высокий
priority-normal = Обычный
priority-low = Низкий
priority-foreground = Обычный режим
priority-background = Фоновый режим
details-priority = Приоритет
details-loading-threads = Загрузка потоков…
details-no-threads = Потоков нет
details-loading-files = Загрузка открытых файлов…
permission-denied = Доступ запрещён
details-files-denied = Невозможно просмотреть открытые файлы этого процесса
details-no-files = Открытых файлов нет
details-loading-connections = Загрузка соединений…
details-sockets-denied = Невозможно просмотреть сетевые сокеты этого процесса
details-no-sockets = Открытых сокетов нет
socket-established = Установлено
socket-listening = Ожидает соединений
socket-time-wait = Ожидание закрытия (TIME_WAIT)
socket-close-wait = Ожидание закрытия (CLOSE_WAIT)
details-no-service-title = Служба не выбрана
details-no-service-desc = Выберите службу, чтобы посмотреть её состояние и журнал
action-disable = Отключить
action-enable = Включить
details-main-pid = Основной PID
details-start-time = Время запуска
details-unit-file = Файл юнита
details-no-recent-logs = Недавних записей в журнале нет
details-recent-log = Недавний журнал
log-find-placeholder = Поиск в журнале…
action-copy-log = Скопировать журнал
toast-log-copied = Журнал скопирован
log-title = Журнал

perf-utilization = Загрузка
perf-core = Ядро
perf-logical-processors = Логические процессоры
perf-speed = Частота
perf-temperature = Температура
perf-load-average = Средняя нагрузка
perf-wait-pressure = Ожидание ресурсов
perf-uptime = Время работы
perf-top-processes = Наиболее активные процессы
perf-swap = Подкачка
perf-in-use = Используется
perf-cached = Кэш
perf-free = Свободно
perf-available = Доступно
perf-compressed-swap = Сжатая подкачка
perf-memory-pressure = Нехватка памяти
perf-composition = Состав
disk-disconnected = Диск отключён
disk-read = Чтение
disk-write = Запись
disk-read-speed = Скорость чтения
disk-write-speed = Скорость записи
disk-active-time = Время активности
disk-capacity = Объём
disk-type = Тип
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Время отклика
disk-file-systems = Файловые системы
net-disconnected = Интерфейс отключён
net-receiving = Приём
net-sending = Отправка
net-total-received = Всего получено
net-total-sent = Всего отправлено
net-link-speed = Скорость соединения
net-driver = Драйвер
net-hardware-address = Аппаратный адрес
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = Видеокарта недоступна
gpu-engines = Блоки
gpu-video-memory = Видеопамять
gpu-power = Мощность
gpu-clock = Частота
gpu-fan = Вентилятор
gpu-pci-slot = Слот PCI

range-1-minute = 1 минута
range-2-minutes = 2 минуты
range-5-minutes = 5 минут
range-1-min = 1 мин
range-2-min = 2 мин
range-5-min = 5 мин
prefs-sampling = Опрос
prefs-performance-interval = Интервал производительности
prefs-performance-interval-desc = Секунды между обновлениями на страницах производительности
prefs-processes-interval = Интервал процессов
prefs-processes-interval-desc = Секунды между обновлениями на странице «Процессы»
prefs-graph-history = История графиков
prefs-display = Отображение
prefs-binary-units = Двоичные единицы
prefs-binary-units-desc = Считать размеры по 1024 (КиБ, МиБ, ГиБ) вместо 1000
prefs-all-users = Процессы всех пользователей
prefs-all-users-desc = Показывать процессы всех пользователей системы
prefs-general = Общие

startup-boot-time = Время загрузки
startup-add-app = Добавить приложение…
boot-firmware = Прошивка
boot-loader = Загрузчик
boot-kernel = Ядро
boot-session = Сеанс
startup-empty-title = Нет приложений в автозапуске
startup-empty-desc = Добавленные сюда приложения запускаются автоматически при входе в сеанс
startup-apps = Приложения автозапуска
startup-slowest-services = Самые медленные службы при загрузке
startup-search-apps-placeholder = Поиск установленных приложений…
startup-no-matching-apps = Подходящих приложений нет
startup-add-dialog-title = Добавить в автозапуск
