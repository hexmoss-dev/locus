# Locus build and install tasks.
#
# `build` needs cargo; `install` only copies what is already in target/release,
# so the two can run as different users sharing this directory. The prefix is
# fixed at build time for translations, so pass the same one to both:
#
#   just build
#   sudo just install              (prefix /usr/local)
#   just prefix=$HOME/.local build install

set shell := ["bash", "-euo", "pipefail", "-c"]

app_id := "io.github.meridian_de.locus"
crate := "locus"
prefix := env("PREFIX", "/usr/local")
destdir := env("DESTDIR", "")
bindir := destdir + prefix + "/bin"
datadir := destdir + prefix + "/share"
localedir := prefix + "/share/locale"
release := "target/release"
pot_dir := "target/pot"
bugs := "https://github.com/meridian-de/locus/issues"
version := `sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1`

default:
    @just --list

# Release build.
build:
    LOCUS_LOCALEDIR={{localedir}} cargo build --release --locked

# Debug build.
build-debug:
    cargo build --locked

# Compile every translation catalog into target/locale for running uninstalled.
catalogs:
    for lang in $(cat po/LINGUAS); do mkdir -p target/locale/$lang/LC_MESSAGES; msgfmt -o target/locale/$lang/LC_MESSAGES/{{crate}}.mo po/$lang.po; done

# Run the debug build uninstalled with translations from target/locale.
run *args: catalogs
    LOCUS_LOCALEDIR=$PWD/target/locale cargo build --locked
    target/debug/{{crate}} {{args}}

# Formatting, clippy, desktop entry, metainfo, and translation catalogs.
check:
    cargo fmt --check
    cargo clippy --all-targets --locked -- -D warnings
    desktop-file-validate data/{{app_id}}.desktop
    appstreamcli validate --no-net data/{{app_id}}.metainfo.xml
    for lang in $(cat po/LINGUAS); do msgfmt --check -o /dev/null po/$lang.po; done

# Unit tests.
test:
    cargo test --locked

# Advisories, licenses, and sources of dependencies.
deny:
    cargo deny check

# Benchmark reading cost against 500 spawned processes.
bench:
    cargo test --release --locked bench:: -- --ignored --nocapture

# Regenerate po/locus.pot from Rust sources, desktop entry, and metainfo.
pot:
    mkdir -p {{pot_dir}}
    # xgettext has no Rust mode; the C lexer copes once lifetimes ('a, 'static) are stripped.
    rm -rf {{pot_dir}}/src && cp -r src {{pot_dir}}/src
    find {{pot_dir}}/src -name '*.rs' -exec sed -i -E "s/'([A-Za-z_][A-Za-z0-9_]*)([^'A-Za-z0-9_]|$)/\1\2/g" {} +
    xgettext --from-code=UTF-8 --package-name={{crate}} --package-version={{version}} \
        --msgid-bugs-address={{bugs}} \
        --language=C --keyword= --keyword=gettext --keyword=ngettext:1,2 \
        --flag=gettext:1:no-c-format --flag=ngettext:1:no-c-format --flag=ngettext:2:no-c-format \
        --add-comments=Translators --sort-by-file --directory={{pot_dir}} -o po/{{crate}}.pot $(cd {{pot_dir}} && find src -name '*.rs' | sort)
    xgettext -j --from-code=UTF-8 --package-name={{crate}} --package-version={{version}} --msgid-bugs-address={{bugs}} --language=Desktop --sort-by-file -o po/{{crate}}.pot data/{{app_id}}.desktop
    xgettext -j --from-code=UTF-8 --package-name={{crate}} --package-version={{version}} --msgid-bugs-address={{bugs}} --sort-by-file -o po/{{crate}}.pot data/{{app_id}}.metainfo.xml

# Merge the current template into every po/<lang>.po.
po: pot
    for lang in $(cat po/LINGUAS); do msgmerge --update --backup=none --quiet po/$lang.po po/{{crate}}.pot; done
    for lang in $(cat po/LINGUAS); do msgfmt --statistics -o /dev/null po/$lang.po; done

# Install the release build. Does not build: run `just build` first.
install:
    @test -x {{release}}/{{crate}} || { echo "error: {{release}}/{{crate}} missing; run 'just build' first" >&2; exit 1; }
    install -Dm755 {{release}}/{{crate}} "{{bindir}}/{{crate}}"
    msgfmt --desktop --template=data/{{app_id}}.desktop -d po -o - | install -Dm644 /dev/stdin "{{datadir}}/applications/{{app_id}}.desktop"
    msgfmt --xml --template=data/{{app_id}}.metainfo.xml -d po -o - | install -Dm644 /dev/stdin "{{datadir}}/metainfo/{{app_id}}.metainfo.xml"
    install -Dm644 data/icons/hicolor/scalable/apps/{{app_id}}.svg "{{datadir}}/icons/hicolor/scalable/apps/{{app_id}}.svg"
    install -Dm644 data/icons/hicolor/symbolic/apps/{{app_id}}-symbolic.svg "{{datadir}}/icons/hicolor/symbolic/apps/{{app_id}}-symbolic.svg"
    for lang in $(cat po/LINGUAS); do msgfmt -o - po/$lang.po | install -Dm644 /dev/stdin "{{datadir}}/locale/$lang/LC_MESSAGES/{{crate}}.mo"; done
    # A staged install (DESTDIR) leaves cache updates to the package manager's triggers.
    [ -n "{{destdir}}" ] || update-desktop-database -q "{{datadir}}/applications" || true
    [ -n "{{destdir}}" ] || gtk4-update-icon-cache -qtf "{{datadir}}/icons/hicolor" || gtk-update-icon-cache -qtf "{{datadir}}/icons/hicolor" || true
    @echo "installed to {{prefix}}"

# Remove what install put in place, with the same prefix.
uninstall:
    rm -f "{{bindir}}/{{crate}}"
    rm -f "{{datadir}}/applications/{{app_id}}.desktop" "{{datadir}}/metainfo/{{app_id}}.metainfo.xml"
    rm -f "{{datadir}}/icons/hicolor/scalable/apps/{{app_id}}.svg" "{{datadir}}/icons/hicolor/symbolic/apps/{{app_id}}-symbolic.svg"
    for lang in $(cat po/LINGUAS); do rm -f "{{datadir}}/locale/$lang/LC_MESSAGES/{{crate}}.mo"; done
    update-desktop-database -q "{{datadir}}/applications" || true
    gtk4-update-icon-cache -qtf "{{datadir}}/icons/hicolor" || gtk-update-icon-cache -qtf "{{datadir}}/icons/hicolor" || true

# Remove build artifacts.
clean:
    cargo clean
