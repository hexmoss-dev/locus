# English strings for Locus.

translator-credits = translator-credits
about-summary = Watch resources and end processes
window-title = System Monitor

shortcuts-navigation = Navigation
shortcuts-switch-pages = Switch Pages
shortcuts-search-processes-or-services = Search Processes or Services
shortcuts-search-processes = Search Processes
preferences = Preferences
menu-actions = Actions
menu-view = View
menu-go = Go
menu-refresh = Refresh
menu-add-startup-app = Add Startup App…

signal-permission-denied = Cannot signal { $name }: permission denied
signal-not-running = { $name } is no longer running
signal-killed = Killed { $name }
signal-ended = Ended { $name }
signal-stopped = Stopped { $name }
signal-continued = Continued { $name }
signal-sent = Signaled { $name }

confirm-kill-process-title = Kill Process?
confirm-kill-process-body = Forcefully killing { $name } may lose unsaved work.
action-kill = Kill
confirm-end-process-title = End Process?
confirm-end-process-body = Send a termination signal to { $name }?
action-end = End
action-cancel = Cancel
confirm-remove-startup-title = Remove Startup App?
confirm-remove-startup-body = { $name } will no longer start automatically with your session.
action-remove = Remove

toast-priority-updated = Priority updated
toast-priority-denied = Permission denied changing priority
toast-policy-updated = Scheduling policy updated
toast-policy-denied = Permission denied changing scheduling policy
toast-service-updated = Updated service: { $unit }
log-no-entries = No log entries found.

unit-percent = { $value }%
size-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }
unit-rate = { $size }/s
usage-of = { $used } of { $total }
free-of = { $available } free of { $total }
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
        [one] { $count } day { $time }
       *[other] { $count } days { $time }
    }
process-count =
    { $count ->
        [one] { $count } process
       *[other] { $count } processes
    }
cpu-cores =
    { $count ->
        [one] { $count } core
       *[other] { $count } cores
    }
services-failed =
    { $count ->
        [one] { $count } service failed
       *[other] { $count } services failed
    }

nav-system = System
nav-performance = Performance
page-processes = Processes
page-services = Services
page-startup = Startup
device-cpu = CPU
device-memory = Memory
device-disk = Disk
device-gpu = GPU
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Network
gpu-asleep = Asleep

search = Search
processes-empty-title = No Processes
processes-no-apps-title = No Running Apps
processes-no-match-title = No Matching Processes
processes-empty-desc = Waiting for system readings
processes-no-apps-desc = Open an app or switch to All to view background processes
processes-no-match-desc = Try a different name, command, or PID
arrangement-apps = Apps
arrangement-tree = Tree
filter-all = All
processes-search-placeholder = Filter by name, command, user, or PID…
column-name = Name
column-pid = PID
process-stopped = Stopped
action-details = Details
action-continue = Continue
action-stop = Stop
action-copy-pid = Copy PID
toast-pid-copied = PID copied
action-copy-command = Copy Command
toast-command-copied = Command copied
action-end-process = End Process
action-kill-process = Kill Process

status-running = Running
status-failed = Failed
status-inactive = Inactive
services-unavailable = Services Unavailable
services-loading = Loading Services…
services-no-match-title = No Matching Services
services-no-match-desc = Try clearing the filter or search query
scope-user = User
services-show-failed = Show Failed
services-search-placeholder = Filter services by unit or description…
column-service = Service
column-state = State
action-restart = Restart
action-start = Start
action-disable-at-boot = Disable at Boot
action-enable-at-boot = Enable at Boot
action-view-full-log = View Full Log…
action-copy-unit-name = Copy Unit Name
toast-unit-name-copied = Unit name copied

details-no-process-title = No Process Selected
details-no-process-desc = Select a process to inspect its activity, threads, and files
details-tab-overview = Overview
details-tab-threads = Threads
details-tab-files = Files
details-nice = Nice
details-unit = Unit
details-command = Command
priority-high = High
priority-normal = Normal
priority-low = Low
priority-foreground = Foreground
priority-background = Background
details-priority = Priority
details-loading-threads = Loading Threads…
details-no-threads = No Threads
details-loading-files = Loading Open Files…
permission-denied = Permission Denied
details-files-denied = Cannot inspect open files for this process
details-no-files = No Open Files
details-loading-connections = Loading Connections…
details-sockets-denied = Cannot inspect network sockets for this process
details-no-sockets = No Open Sockets
socket-established = Established
socket-listening = Listening
socket-time-wait = Time wait
socket-close-wait = Close wait
details-no-service-title = No Service Selected
details-no-service-desc = Select a service to view its status and logs
action-disable = Disable
action-enable = Enable
details-main-pid = Main PID
details-start-time = Start Time
details-unit-file = Unit File
details-no-recent-logs = No recent log entries
details-recent-log = Recent Log
log-find-placeholder = Find in log…
action-copy-log = Copy Log
toast-log-copied = Log copied
log-title = Log

perf-utilization = Utilization
perf-core = Core
perf-logical-processors = Logical Processors
perf-speed = Speed
perf-temperature = Temperature
perf-load-average = Load Average
perf-wait-pressure = Wait Pressure
perf-uptime = Uptime
perf-top-processes = Top Processes
perf-swap = Swap
perf-in-use = In Use
perf-cached = Cached
perf-free = Free
perf-available = Available
perf-compressed-swap = Compressed Swap
perf-memory-pressure = Memory Pressure
perf-composition = Composition
disk-disconnected = Disk Disconnected
disk-read = Read
disk-write = Write
disk-read-speed = Read Speed
disk-write-speed = Write Speed
disk-active-time = Active Time
disk-capacity = Capacity
disk-type = Type
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Response Time
disk-file-systems = File Systems
net-disconnected = Interface Disconnected
net-receiving = Receiving
net-sending = Sending
net-total-received = Total Received
net-total-sent = Total Sent
net-link-speed = Link Speed
net-driver = Driver
net-hardware-address = Hardware Address
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU Unavailable
gpu-engines = Engines
gpu-video-memory = Video Memory
gpu-power = Power
gpu-clock = Clock
gpu-fan = Fan
gpu-pci-slot = PCI Slot

range-1-minute = 1 minute
range-2-minutes = 2 minutes
range-5-minutes = 5 minutes
range-1-min = 1 min
range-2-min = 2 min
range-5-min = 5 min
prefs-sampling = Sampling
prefs-performance-interval = Performance Interval
prefs-performance-interval-desc = Seconds between updates on performance pages
prefs-processes-interval = Processes Interval
prefs-processes-interval-desc = Seconds between updates on the Processes page
prefs-graph-history = Graph History
prefs-display = Display
prefs-binary-units = Binary Units
prefs-binary-units-desc = Count sizes in 1024s (KiB, MiB, GiB) instead of 1000s
prefs-all-users = All Users' Processes
prefs-all-users-desc = Show processes owned by every user on the system
prefs-general = General

startup-boot-time = Boot Time
startup-add-app = Add App…
boot-firmware = Firmware
boot-loader = Loader
boot-kernel = Kernel
boot-session = Session
startup-empty-title = No Startup Apps
startup-empty-desc = Apps added here start automatically with your session
startup-apps = Startup Apps
startup-slowest-services = Slowest Boot Services
startup-search-apps-placeholder = Search installed apps…
startup-no-matching-apps = No Matching Apps
startup-add-dialog-title = Add Startup App
