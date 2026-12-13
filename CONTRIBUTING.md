# Contributing

Bugs and ideas go to the [issue tracker](https://github.com/meridian-de/locus/issues);
security problems do not, see [SECURITY.md](SECURITY.md).

Before a change goes in:

- `just check` and `just test` pass. CI runs both on Fedora 44, along with `cargo deny check`
  and RPM spec validation, for every push and pull request.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):
  `fix:`, `feat:`, `perf:`, `docs:` and so on, with a subject that says what changed for
  someone using Locus.
- Every string the user sees goes through `gettext`. `just po` updates the catalogs in
  `po/`, and a change that adds strings brings their translations along where it can.

## Where things are

    build.rs                   rebuilds when LOCUS_LOCALEDIR changes
    src/main.rs                locale setup, About and Shortcuts metadata, and Program startup
    src/config.rs              application ID, gettext package name, and compiled locale path
    src/app.rs                 LocusApp state, background sampling, D-Bus actions, and dialogs
    src/settings.rs            KeyFile persistence under $XDG_CONFIG_HOME/io.github.meridian_de.locus/
    src/state.rs               ring-buffered metric history, active page, sorting, and messages
    src/sampler.rs             /proc and /sys readings on a worker thread, with rate counters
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

    just run            # debug build with translations from target/locale
    just check          # fmt, clippy -D warnings, desktop/metainfo validators, PO checks
    just test           # unit and AppDriver tests
    just deny           # advisories, licenses, and sources of dependencies
    just bench          # reading cost against a load of 500 processes

The parser tests run on fixtures; the sampler and details tests also read the running
machine's `/proc` and signal a short-lived `sleep` child.

User-visible strings use `{name}` placeholders filled in with `str::replace`; a string in a
`gettext` call stays on one line so `xgettext` extracts the exact literal. `just pot`
regenerates `po/locus.pot` from the Rust sources, the desktop entry, and the metainfo, and
`just po` merges it into every `po/<lang>.po`. A new language is a new line in `po/LINGUAS`
plus its `.po` file. `just install` compiles the catalogs and merges desktop and metainfo
translations with `msgfmt`.
