# Brazilian Portuguese translation for Locus.

translator-credits = sachesi
about-summary = Monitorar recursos e encerrar processos
window-title = Monitor do sistema

shortcuts-navigation = Navegação
shortcuts-switch-pages = Alternar páginas
shortcuts-search-processes-or-services = Pesquisar processos ou serviços
shortcuts-search-processes = Pesquisar processos
preferences = Preferências
menu-actions = Ações
menu-view = Visualizar
menu-go = Ir
menu-refresh = Atualizar
menu-add-startup-app = Adicionar app à inicialização…

signal-permission-denied = Não foi possível enviar sinal para { $name }: permissão negada
signal-not-running = { $name } não está mais em execução
signal-killed = { $name } encerrado à força
signal-ended = { $name } encerrado
signal-stopped = { $name } pausado
signal-continued = { $name } retomado
signal-sent = Sinal enviado para { $name }

confirm-kill-process-title = Matar processo?
confirm-kill-process-body = Encerrar { $name } à força pode causar perda de trabalho não salvo.
action-kill = Matar
confirm-end-process-title = Encerrar processo?
confirm-end-process-body = Enviar um sinal de encerramento para { $name }?
action-end = Encerrar
action-cancel = Cancelar
confirm-remove-startup-title = Remover app da inicialização?
confirm-remove-startup-body = { $name } não será mais iniciado automaticamente com sua sessão.
action-remove = Remover

toast-priority-updated = Prioridade atualizada
toast-priority-denied = Permissão negada ao alterar a prioridade
toast-policy-updated = Política de escalonamento atualizada
toast-policy-denied = Permissão negada ao alterar a política de escalonamento
toast-service-updated = Serviço atualizado: { $unit }
log-no-entries = Nenhuma entrada de registro encontrada.

unit-percent = { $value }%
size-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }
unit-rate = { $size }/s
usage-of = { $used } de { $total }
free-of = { $available } livres de { $total }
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
        [one] { $count } dia { $time }
       *[other] { $count } dias { $time }
    }
process-count =
    { $count ->
        [one] { $count } processo
       *[other] { $count } processos
    }
cpu-cores =
    { $count ->
        [one] { $count } núcleo
       *[other] { $count } núcleos
    }
services-failed =
    { $count ->
        [one] { $count } serviço com falha
       *[other] { $count } serviços com falha
    }

nav-system = Sistema
nav-performance = Desempenho
page-processes = Processos
page-services = Serviços
page-startup = Inicialização
device-cpu = CPU
device-memory = Memória
device-disk = Disco
device-gpu = GPU
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Rede
gpu-asleep = Em suspensão

search = Pesquisar
processes-empty-title = Nenhum processo
processes-no-apps-title = Nenhum app em execução
processes-no-match-title = Nenhum processo correspondente
processes-empty-desc = Aguardando leituras do sistema
processes-no-apps-desc = Abra um app ou mude para Todos para ver processos em segundo plano
processes-no-match-desc = Tente outro nome, comando ou PID
arrangement-apps = Apps
arrangement-tree = Árvore
filter-all = Todos
processes-search-placeholder = Filtrar por nome, comando, usuário ou PID…
column-name = Nome
column-pid = PID
process-stopped = Pausado
action-details = Detalhes
action-continue = Continuar
action-stop = Pausar
action-copy-pid = Copiar PID
toast-pid-copied = PID copiado
action-copy-command = Copiar comando
toast-command-copied = Comando copiado
action-end-process = Encerrar processo
action-kill-process = Matar processo

status-running = Em execução
status-failed = Com falha
status-inactive = Inativo
services-unavailable = Serviços indisponíveis
services-loading = Carregando serviços…
services-no-match-title = Nenhum serviço correspondente
services-no-match-desc = Tente limpar o filtro ou a pesquisa
scope-user = Usuário
services-show-failed = Mostrar com falha
services-search-placeholder = Filtrar serviços por unidade ou descrição…
column-service = Serviço
column-state = Estado
action-restart = Reiniciar
action-start = Iniciar
action-disable-at-boot = Desativar na inicialização
action-enable-at-boot = Ativar na inicialização
action-view-full-log = Ver registro completo…
action-copy-unit-name = Copiar nome da unidade
toast-unit-name-copied = Nome da unidade copiado

details-no-process-title = Nenhum processo selecionado
details-no-process-desc = Selecione um processo para inspecionar sua atividade, threads e arquivos
details-tab-overview = Visão geral
details-tab-threads = Threads
details-tab-files = Arquivos
details-nice = Nice
details-unit = Unidade
details-command = Comando
priority-high = Alta
priority-normal = Normal
priority-low = Baixa
priority-foreground = Primeiro plano
priority-background = Segundo plano
details-priority = Prioridade
details-loading-threads = Carregando threads…
details-no-threads = Sem threads
details-loading-files = Carregando arquivos abertos…
permission-denied = Permissão negada
details-files-denied = Não é possível inspecionar arquivos abertos deste processo
details-no-files = Nenhum arquivo aberto
details-loading-connections = Carregando conexões…
details-sockets-denied = Não é possível inspecionar sockets de rede deste processo
details-no-sockets = Nenhum socket aberto
socket-established = Estabelecido
socket-listening = Escutando
socket-time-wait = Time wait
socket-close-wait = Close wait
details-no-service-title = Nenhum serviço selecionado
details-no-service-desc = Selecione um serviço para ver seu estado e registros
action-disable = Desativar
action-enable = Ativar
details-main-pid = PID principal
details-start-time = Hora de início
details-unit-file = Arquivo da unidade
details-no-recent-logs = Nenhuma entrada recente de registro
details-recent-log = Registro recente
log-find-placeholder = Localizar no registro…
action-copy-log = Copiar registro
toast-log-copied = Registro copiado
log-title = Registro

perf-utilization = Utilização
perf-core = Núcleo
perf-logical-processors = Processadores lógicos
perf-speed = Velocidade
perf-temperature = Temperatura
perf-load-average = Carga média
perf-wait-pressure = Pressão de espera
perf-uptime = Tempo ativo
perf-top-processes = Principais processos
perf-swap = Swap
perf-in-use = Em uso
perf-cached = Em cache
perf-free = Livre
perf-available = Disponível
perf-compressed-swap = Swap compactado
perf-memory-pressure = Pressão de memória
perf-composition = Composição
disk-disconnected = Disco desconectado
disk-read = Leitura
disk-write = Gravação
disk-read-speed = Velocidade de leitura
disk-write-speed = Velocidade de gravação
disk-active-time = Tempo ativo
disk-capacity = Capacidade
disk-type = Tipo
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Tempo de resposta
disk-file-systems = Sistemas de arquivos
net-disconnected = Interface desconectada
net-receiving = Recebendo
net-sending = Enviando
net-total-received = Total recebido
net-total-sent = Total enviado
net-link-speed = Velocidade do link
net-driver = Driver
net-hardware-address = Endereço físico
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU indisponível
gpu-engines = Motores
gpu-video-memory = Memória de vídeo
gpu-power = Potência
gpu-clock = Frequência
gpu-fan = Ventoinha
gpu-pci-slot = Slot PCI

range-1-minute = 1 minuto
range-2-minutes = 2 minutos
range-5-minutes = 5 minutos
range-1-min = 1 min
range-2-min = 2 min
range-5-min = 5 min
prefs-sampling = Amostragem
prefs-performance-interval = Intervalo de desempenho
prefs-performance-interval-desc = Segundos entre atualizações nas páginas de desempenho
prefs-processes-interval = Intervalo de processos
prefs-processes-interval-desc = Segundos entre atualizações na página Processos
prefs-graph-history = Histórico dos gráficos
prefs-display = Exibição
prefs-binary-units = Unidades binárias
prefs-binary-units-desc = Contar tamanhos em múltiplos de 1024 (KiB, MiB, GiB) em vez de 1000
prefs-all-users = Processos de todos os usuários
prefs-all-users-desc = Mostrar processos pertencentes a todos os usuários do sistema
prefs-general = Geral

startup-boot-time = Tempo de inicialização
startup-add-app = Adicionar app…
boot-firmware = Firmware
boot-loader = Carregador
boot-kernel = Kernel
boot-session = Sessão
startup-empty-title = Nenhum app na inicialização
startup-empty-desc = Os apps adicionados aqui iniciam automaticamente com sua sessão
startup-apps = Apps na inicialização
startup-slowest-services = Serviços mais lentos na inicialização
startup-search-apps-placeholder = Pesquisar apps instalados…
startup-no-matching-apps = Nenhum app correspondente
startup-add-dialog-title = Adicionar app à inicialização
