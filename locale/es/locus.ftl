# Spanish translation for Locus.

translator-credits = sachesi
about-summary = Supervisar recursos y finalizar procesos
window-title = Monitor del sistema

shortcuts-navigation = Navegación
shortcuts-switch-pages = Cambiar de página
shortcuts-search-processes-or-services = Buscar procesos o servicios
shortcuts-search-processes = Buscar procesos
preferences = Preferencias
menu-actions = Acciones
menu-view = Ver
menu-go = Ir
menu-refresh = Actualizar
menu-add-startup-app = Añadir aplicación al inicio…

signal-permission-denied = No se puede enviar señal a { $name }: permiso denegado
signal-not-running = { $name } ya no está en ejecución
signal-killed = Se forzó el cierre de { $name }
signal-ended = Se finalizó { $name }
signal-stopped = Se detuvo { $name }
signal-continued = Se reanudó { $name }
signal-sent = Señal enviada a { $name }

confirm-kill-process-title = ¿Forzar el cierre del proceso?
confirm-kill-process-body = Forzar el cierre de { $name } puede provocar la pérdida de trabajo sin guardar.
action-kill = Forzar cierre
confirm-end-process-title = ¿Finalizar proceso?
confirm-end-process-body = ¿Enviar una señal de finalización a { $name }?
action-end = Finalizar
action-cancel = Cancelar
confirm-remove-startup-title = ¿Quitar aplicación del inicio?
confirm-remove-startup-body = { $name } ya no se iniciará automáticamente con su sesión.
action-remove = Quitar

toast-priority-updated = Prioridad actualizada
toast-priority-denied = Permiso denegado al cambiar la prioridad
toast-policy-updated = Política de planificación actualizada
toast-policy-denied = Permiso denegado al cambiar la política de planificación
toast-service-updated = Servicio actualizado: { $unit }
log-no-entries = No se encontraron entradas de registro.

unit-percent = { $value }%
size-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }
unit-rate = { $size }/s
usage-of = { $used } de { $total }
free-of = { $available } libres de { $total }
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
        [one] { $count } día { $time }
       *[other] { $count } días { $time }
    }
process-count =
    { $count ->
        [one] { $count } proceso
       *[other] { $count } procesos
    }
cpu-cores =
    { $count ->
        [one] { $count } núcleo
       *[other] { $count } núcleos
    }
services-failed =
    { $count ->
        [one] { $count } servicio con fallo
       *[other] { $count } servicios con fallo
    }

nav-system = Sistema
nav-performance = Rendimiento
page-processes = Procesos
page-services = Servicios
page-startup = Inicio
device-cpu = CPU
device-memory = Memoria
device-disk = Disco
device-gpu = GPU
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Red
gpu-asleep = En reposo

search = Buscar
processes-empty-title = Sin procesos
processes-no-apps-title = No hay aplicaciones en ejecución
processes-no-match-title = Ningún proceso coincide
processes-empty-desc = Esperando lecturas del sistema
processes-no-apps-desc = Abra una aplicación o cambie a Todos para ver procesos en segundo plano
processes-no-match-desc = Pruebe otro nombre, comando o PID
arrangement-apps = Aplicaciones
arrangement-tree = Árbol
filter-all = Todos
processes-search-placeholder = Filtrar por nombre, comando, usuario o PID…
column-name = Nombre
column-pid = PID
process-stopped = Detenido
action-details = Detalles
action-continue = Continuar
action-stop = Detener
action-copy-pid = Copiar PID
toast-pid-copied = PID copiado
action-copy-command = Copiar comando
toast-command-copied = Comando copiado
action-end-process = Finalizar proceso
action-kill-process = Forzar cierre del proceso

status-running = En ejecución
status-failed = Fallido
status-inactive = Inactivo
services-unavailable = Servicios no disponibles
services-loading = Cargando servicios…
services-no-match-title = Ningún servicio coincide
services-no-match-desc = Pruebe a limpiar el filtro o la búsqueda
scope-user = Usuario
services-show-failed = Mostrar fallidos
services-search-placeholder = Filtrar servicios por unidad o descripción…
column-service = Servicio
column-state = Estado
action-restart = Reiniciar
action-start = Iniciar
action-disable-at-boot = Desactivar al arrancar
action-enable-at-boot = Activar al arrancar
action-view-full-log = Ver registro completo…
action-copy-unit-name = Copiar nombre de unidad
toast-unit-name-copied = Nombre de unidad copiado

details-no-process-title = Ningún proceso seleccionado
details-no-process-desc = Seleccione un proceso para inspeccionar su actividad, hilos y archivos
details-tab-overview = Resumen
details-tab-threads = Hilos
details-tab-files = Archivos
details-nice = Nice
details-unit = Unidad
details-command = Comando
priority-high = Alta
priority-normal = Normal
priority-low = Baja
priority-foreground = Primer plano
priority-background = Segundo plano
details-priority = Prioridad
details-loading-threads = Cargando hilos…
details-no-threads = Sin hilos
details-loading-files = Cargando archivos abiertos…
permission-denied = Permiso denegado
details-files-denied = No se pueden inspeccionar los archivos abiertos de este proceso
details-no-files = Sin archivos abiertos
details-loading-connections = Cargando conexiones…
details-sockets-denied = No se pueden inspeccionar los sockets de red de este proceso
details-no-sockets = Sin sockets abiertos
socket-established = Establecido
socket-listening = A la escucha
socket-time-wait = Time wait
socket-close-wait = Close wait
details-no-service-title = Ningún servicio seleccionado
details-no-service-desc = Seleccione un servicio para ver su estado y registros
action-disable = Desactivar
action-enable = Activar
details-main-pid = PID principal
details-start-time = Hora de inicio
details-unit-file = Archivo de unidad
details-no-recent-logs = Sin entradas recientes en el registro
details-recent-log = Registro reciente
log-find-placeholder = Buscar en el registro…
action-copy-log = Copiar registro
toast-log-copied = Registro copiado
log-title = Registro

perf-utilization = Uso
perf-core = Núcleo
perf-logical-processors = Procesadores lógicos
perf-speed = Velocidad
perf-temperature = Temperatura
perf-load-average = Carga media
perf-wait-pressure = Presión de espera
perf-uptime = Tiempo activo
perf-top-processes = Procesos principales
perf-swap = Intercambio
perf-in-use = En uso
perf-cached = En caché
perf-free = Libre
perf-available = Disponible
perf-compressed-swap = Intercambio comprimido
perf-memory-pressure = Presión de memoria
perf-composition = Composición
disk-disconnected = Disco desconectado
disk-read = Lectura
disk-write = Escritura
disk-read-speed = Velocidad de lectura
disk-write-speed = Velocidad de escritura
disk-active-time = Tiempo activo
disk-capacity = Capacidad
disk-type = Tipo
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Tiempo de respuesta
disk-file-systems = Sistemas de archivos
net-disconnected = Interfaz desconectada
net-receiving = Recibiendo
net-sending = Enviando
net-total-received = Total recibido
net-total-sent = Total enviado
net-link-speed = Velocidad de enlace
net-driver = Controlador
net-hardware-address = Dirección física
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU no disponible
gpu-engines = Motores
gpu-video-memory = Memoria de vídeo
gpu-power = Potencia
gpu-clock = Frecuencia
gpu-fan = Ventilador
gpu-pci-slot = Ranura PCI

range-1-minute = 1 minuto
range-2-minutes = 2 minutos
range-5-minutes = 5 minutos
range-1-min = 1 min
range-2-min = 2 min
range-5-min = 5 min
prefs-sampling = Muestreo
prefs-performance-interval = Intervalo de rendimiento
prefs-performance-interval-desc = Segundos entre actualizaciones en las páginas de rendimiento
prefs-processes-interval = Intervalo de procesos
prefs-processes-interval-desc = Segundos entre actualizaciones en la página Procesos
prefs-graph-history = Historial del gráfico
prefs-display = Visualización
prefs-binary-units = Unidades binarias
prefs-binary-units-desc = Calcular tamaños en potencias de 1024 (KiB, MiB, GiB) en lugar de 1000
prefs-all-users = Procesos de todos los usuarios
prefs-all-users-desc = Mostrar procesos pertenecientes a todos los usuarios del sistema
prefs-general = General

startup-boot-time = Tiempo de arranque
startup-add-app = Añadir aplicación…
boot-firmware = Firmware
boot-loader = Gestor de arranque
boot-kernel = Núcleo
boot-session = Sesión
startup-empty-title = Sin aplicaciones al inicio
startup-empty-desc = Las aplicaciones añadidas aquí se inician automáticamente con su sesión
startup-apps = Aplicaciones al inicio
startup-slowest-services = Servicios más lentos al arrancar
startup-search-apps-placeholder = Buscar aplicaciones instaladas…
startup-no-matching-apps = Ninguna aplicación coincide
startup-add-dialog-title = Añadir aplicación al inicio
