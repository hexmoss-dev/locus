# Contributing

Bugs and ideas go to the [issue tracker](https://github.com/hexmoss-dev/locus/issues);
security problems do not, see [SECURITY.md](SECURITY.md).

Before a change goes in:

- `just check` and `just test` pass. CI runs both on Fedora 44, along with `cargo deny check`
  and RPM spec validation, for every push and pull request.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):
  `fix:`, `feat:`, `perf:`, `docs:` and so on, with a subject that says what changed for
  someone using Locus.
- Every string the user sees goes through `tr!` and lives in `locale/en-US/locus.ftl`,
  with matching translations in `locale/ru/locus.ftl` and `locale/uk/locus.ftl`.
  `tests/catalog.rs` checks message parity, variable names, and unused keys.

## Where things are

    src/main.rs                numeric locale setup, About and Shortcuts metadata, and Program startup
    src/config.rs              application ID
    src/i18n.rs                Fluent catalog and tr! macro backed by meridian-i18n
    locale/                    Fluent message catalogs (en-US built in, ru and uk installed)
    tests/catalog.rs           catalog syntax, key/variable parity, and plural tests
    src/app.rs                 LocusApp state, background sampling, settings, and message dispatch
    src/app/processes.rs       process table updates, details refresh, signaling, and priority actions
    src/app/services.rs        systemd service listing, details/log refresh, and unit actions
    src/app/startup.rs         startup app listing, toggles, and Add App dialog state
    src/app/view.rs            main body layout, shortcuts, and confirmation alerts
    src/settings.rs            KeyFile persistence under $XDG_CONFIG_HOME/org.hexmoss.Locus/
    src/state.rs               ring-buffered metric history, active page, sorting, and messages
    src/sampler.rs             /proc and /sys readings on a worker thread, with rate counters
    src/sampler/devices.rs     disk, network, sensor, and statvfs hardware helpers
    src/sampler/io_read.rs     bounded zero-allocation /proc and /sys file readers
    src/sampler/processes.rs   per-process sampling, GPU client tracking, and app matching
    src/procfs.rs              pure parsers for /proc files
    src/gpu.rs                 graphics cards under /sys/class/drm and PCI/AMD device names
    src/systemd.rs             systemd over D-Bus: services, unit actions, boot times, and logs
    src/autostart.rs           XDG autostart directories and per-user desktop entry overrides
    src/process_details.rs     per-process threads, open files, sockets, priority, and pidfd signaling
    src/format.rs              locale-aware percentages, binary/decimal sizes, rates, and durations
    src/bench.rs               CPU time and allocation benchmark against 500 spawned processes
    src/ui/sidebar.rs          navigation sidebar and framed live sparkline device rows
    src/ui/processes.rs        sortable process table, Apps/Tree/All modes, and row context menu
    src/ui/services.rs         system and user systemd services table, filters, and context menu
    src/ui/startup.rs          autostart switches, boot breakdown, slowest services, and Add App dialog
    src/ui/performance.rs      CPU, Memory, Disk, Network, and GPU pages
    src/ui/details.rs          trailing details sidebar for processes and services, plus full log modal
    src/ui/preferences.rs      update intervals, graph range, binary units, and user-process filter
    src/ui/graph.rs            GPU-drawn line and area charts and sparklines
    src/ui/palette.rs          light and dark device colors and heat-cell tinting
    src/ui/widgets.rs          stat cards, heat cells, segment bars, range controls, and file system rows

Nothing in `sampler.rs`, `gpu.rs`, `procfs.rs`, `systemd.rs`, or `process_details.rs`
depends on the UI layer. A `Sampler` runs on a blocking worker thread and returns a
`Snapshot` of plain values. One reading runs at a time, and `LocusApp` schedules the next
tick from the active page's update interval. While the window is suspended, `LocusApp`
keeps taking cheap system readings for graph continuity and skips process reads and view
rebuilds until the window resumes.

Processes are signaled through a `pidfd` after verifying that the process holding the PID
still has the start time recorded when it was listed, so a reused PID is never signaled.

## Running

    just run            # debug build with translations from locale/
    just check          # fmt, clippy -D warnings, desktop and metainfo validators
    just test           # unit, catalog, and AppDriver tests
    just deny           # advisories, licenses, and sources of dependencies
    just bench          # reading cost against a load of 500 processes

The parser tests run on fixtures; the sampler and details tests also read the running
machine's `/proc` and signal a short-lived `sleep` child.

User-visible strings use Fluent catalogs under `locale/<lang>/locus.ftl` through the `tr!`
macro in `src/i18n.rs`. English (`locale/en-US/locus.ftl`) is compiled into the binary as
the fallback, and translated `.ftl` files are installed under `share/locale/<lang>/locus.ftl`.
Desktop entry and AppStream metainfo translations live inline in
`data/org.hexmoss.Locus.desktop` and `data/org.hexmoss.Locus.metainfo.xml`.
