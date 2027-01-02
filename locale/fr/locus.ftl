# French translation for Locus.

translator-credits = sachesi
about-summary = Surveiller les ressources et terminer des processus
window-title = Moniteur système

shortcuts-navigation = Navigation
shortcuts-switch-pages = Changer de page
shortcuts-search-processes-or-services = Rechercher des processus ou des services
shortcuts-search-processes = Rechercher des processus
preferences = Préférences
menu-actions = Actions
menu-view = Affichage
menu-go = Aller
menu-refresh = Actualiser
menu-add-startup-app = Ajouter une application au démarrage…

signal-permission-denied = Impossible d’envoyer un signal à { $name } : permission refusée
signal-not-running = { $name } ne s’exécute plus
signal-killed = { $name } forcé à quitter
signal-ended = { $name } terminé
signal-stopped = { $name } mis en pause
signal-continued = { $name } repris
signal-sent = Signal envoyé à { $name }

confirm-kill-process-title = Forcer l’arrêt du processus ?
confirm-kill-process-body = Forcer l’arrêt de { $name } peut entraîner la perte de travail non enregistré.
action-kill = Forcer l’arrêt
confirm-end-process-title = Terminer le processus ?
confirm-end-process-body = Envoyer un signal de fin à { $name } ?
action-end = Terminer
action-cancel = Annuler
confirm-remove-startup-title = Retirer l’application du démarrage ?
confirm-remove-startup-body = { $name } ne démarrera plus automatiquement avec votre session.
action-remove = Retirer

toast-priority-updated = Priorité mise à jour
toast-priority-denied = Permission refusée pour modifier la priorité
toast-policy-updated = Politique d’ordonnancement mise à jour
toast-policy-denied = Permission refusée pour modifier la politique d’ordonnancement
toast-service-updated = Service mis à jour : { $unit }
log-no-entries = Aucune entrée de journal trouvée.

unit-percent = { $value } %
size-bytes =
    { $count ->
        [one] { $count } octet
       *[other] { $count } octets
    }
unit-rate = { $size }/s
usage-of = { $used } sur { $total }
free-of = { $available } libres sur { $total }
unit-celsius = { $value } °C
unit-ghz = { $value } GHz
unit-mhz = { $value } MHz
unit-watts = { $value } W
unit-rpm = { $value } tr/min
unit-ms = { $value } ms
unit-seconds = { $value } s
unit-mbps = { $value } Mb/s
uptime-days =
    { $count ->
        [one] { $count } jour { $time }
       *[other] { $count } jours { $time }
    }
process-count =
    { $count ->
        [one] { $count } processus
       *[other] { $count } processus
    }
cpu-cores =
    { $count ->
        [one] { $count } cœur
       *[other] { $count } cœurs
    }
services-failed =
    { $count ->
        [one] { $count } service en échec
       *[other] { $count } services en échec
    }

nav-system = Système
nav-performance = Performances
page-processes = Processus
page-services = Services
page-startup = Démarrage
device-cpu = Processeur
device-memory = Mémoire
device-disk = Disque
device-gpu = GPU
link-wifi = Wi-Fi
link-ethernet = Ethernet
link-network = Réseau
gpu-asleep = En veille

search = Rechercher
processes-empty-title = Aucun processus
processes-no-apps-title = Aucune application en cours
processes-no-match-title = Aucun processus correspondant
processes-empty-desc = En attente des mesures système
processes-no-apps-desc = Ouvrez une application ou passez à Tous pour voir les processus en arrière-plan
processes-no-match-desc = Essayez un autre nom, une autre commande ou un autre PID
arrangement-apps = Applications
arrangement-tree = Arborescence
filter-all = Tous
processes-search-placeholder = Filtrer par nom, commande, utilisateur ou PID…
column-name = Nom
column-pid = PID
process-stopped = En pause
action-details = Détails
action-continue = Reprendre
action-stop = Suspendre
action-copy-pid = Copier le PID
toast-pid-copied = PID copié
action-copy-command = Copier la commande
toast-command-copied = Commande copiée
action-end-process = Terminer le processus
action-kill-process = Forcer l’arrêt du processus

status-running = Actif
status-failed = En échec
status-inactive = Inactif
services-unavailable = Services indisponibles
services-loading = Chargement des services…
services-no-match-title = Aucun service correspondant
services-no-match-desc = Essayez d’effacer le filtre ou la recherche
scope-user = Utilisateur
services-show-failed = Afficher les échecs
services-search-placeholder = Filtrer les services par unité ou description…
column-service = Service
column-state = État
action-restart = Redémarrer
action-start = Démarrer
action-disable-at-boot = Désactiver au démarrage
action-enable-at-boot = Activer au démarrage
action-view-full-log = Voir le journal complet…
action-copy-unit-name = Copier le nom d’unité
toast-unit-name-copied = Nom d’unité copié

details-no-process-title = Aucun processus sélectionné
details-no-process-desc = Sélectionnez un processus pour inspecter son activité, ses threads et ses fichiers
details-tab-overview = Vue d’ensemble
details-tab-threads = Threads
details-tab-files = Fichiers
details-nice = Courtoisie
details-unit = Unité
details-command = Commande
priority-high = Haute
priority-normal = Normale
priority-low = Basse
priority-foreground = Premier plan
priority-background = Arrière-plan
details-priority = Priorité
details-loading-threads = Chargement des threads…
details-no-threads = Aucun thread
details-loading-files = Chargement des fichiers ouverts…
permission-denied = Permission refusée
details-files-denied = Impossible d’inspecter les fichiers ouverts de ce processus
details-no-files = Aucun fichier ouvert
details-loading-connections = Chargement des connexions…
details-sockets-denied = Impossible d’inspecter les sockets réseau de ce processus
details-no-sockets = Aucun socket ouvert
socket-established = Établi
socket-listening = En écoute
socket-time-wait = Time wait
socket-close-wait = Close wait
details-no-service-title = Aucun service sélectionné
details-no-service-desc = Sélectionnez un service pour afficher son état et ses journaux
action-disable = Désactiver
action-enable = Activer
details-main-pid = PID principal
details-start-time = Heure de démarrage
details-unit-file = Fichier d’unité
details-no-recent-logs = Aucune entrée récente dans le journal
details-recent-log = Journal récent
log-find-placeholder = Rechercher dans le journal…
action-copy-log = Copier le journal
toast-log-copied = Journal copié
log-title = Journal

perf-utilization = Utilisation
perf-core = Cœur
perf-logical-processors = Processeurs logiques
perf-speed = Fréquence
perf-temperature = Température
perf-load-average = Charge moyenne
perf-wait-pressure = Pression d’attente
perf-uptime = Temps de fonctionnement
perf-top-processes = Processus principaux
perf-swap = Échange
perf-in-use = Utilisée
perf-cached = En cache
perf-free = Libre
perf-available = Disponible
perf-compressed-swap = Échange compressé
perf-memory-pressure = Pression mémoire
perf-composition = Composition
disk-disconnected = Disque déconnecté
disk-read = Lecture
disk-write = Écriture
disk-read-speed = Vitesse de lecture
disk-write-speed = Vitesse d’écriture
disk-active-time = Temps d’activité
disk-capacity = Capacité
disk-type = Type
disk-type-hdd = HDD
disk-type-ssd = SSD
disk-response-time = Temps de réponse
disk-file-systems = Systèmes de fichiers
net-disconnected = Interface déconnectée
net-receiving = Réception
net-sending = Envoi
net-total-received = Total reçu
net-total-sent = Total envoyé
net-link-speed = Débit de liaison
net-driver = Pilote
net-hardware-address = Adresse matérielle
net-ipv4 = IPv4
net-ipv6 = IPv6
gpu-unavailable = GPU indisponible
gpu-engines = Moteurs
gpu-video-memory = Mémoire vidéo
gpu-power = Puissance
gpu-clock = Fréquence
gpu-fan = Ventilateur
gpu-pci-slot = Emplacement PCI

range-1-minute = 1 minute
range-2-minutes = 2 minutes
range-5-minutes = 5 minutes
range-1-min = 1 min
range-2-min = 2 min
range-5-min = 5 min
prefs-sampling = Échantillonnage
prefs-performance-interval = Intervalle de performances
prefs-performance-interval-desc = Secondes entre les mises à jour sur les pages de performances
prefs-processes-interval = Intervalle des processus
prefs-processes-interval-desc = Secondes entre les mises à jour sur la page Processus
prefs-graph-history = Historique des graphiques
prefs-display = Affichage
prefs-binary-units = Unités binaires
prefs-binary-units-desc = Compter les tailles par 1024 (KiB, MiB, GiB) au lieu de 1000
prefs-all-users = Processus de tous les utilisateurs
prefs-all-users-desc = Afficher les processus appartenant à tous les utilisateurs du système
prefs-general = Général

startup-boot-time = Temps de démarrage
startup-add-app = Ajouter une application…
boot-firmware = Micrologiciel
boot-loader = Chargeur d’amorçage
boot-kernel = Noyau
boot-session = Session
startup-empty-title = Aucune application au démarrage
startup-empty-desc = Les applications ajoutées ici démarrent automatiquement avec votre session
startup-apps = Applications au démarrage
startup-slowest-services = Services les plus lents au démarrage
startup-search-apps-placeholder = Rechercher les applications installées…
startup-no-matching-apps = Aucune application correspondante
startup-add-dialog-title = Ajouter une application au démarrage
