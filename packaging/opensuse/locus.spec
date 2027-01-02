%global app_id org.hexmoss.Locus

Name:           locus
Version:        0.6.2
Release:        0
Summary:        Watch resources and end processes

# Own crate: GPL-3.0-or-later; statically linked crate licenses included.
License:        (0BSD OR Apache-2.0 OR MIT) AND (Apache-2.0 OR Apache-2.0 WITH LLVM-exception OR MIT) AND (Apache-2.0 OR GPL-2.0-only) AND (Apache-2.0 OR LGPL-2.1-or-later OR MIT) AND (Apache-2.0 OR MIT) AND (Apache-2.0 OR MIT OR Zlib) AND BSD-2-Clause AND BSD-3-Clause AND GPL-3.0-or-later AND ISC AND MIT AND (MIT OR Unlicense) AND Unicode-3.0 AND Zlib
URL:            https://github.com/hexmoss-dev/locus
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz
# Offline vendored crate sources produced for each tagged release.
Source1:        %{url}/releases/download/v%{version}/%{name}-%{version}-vendor.tar.xz

# Matches the architectures supported by the meridian runtime packages.
ExclusiveArch:  x86_64 aarch64 riscv64

BuildRequires:  AppStream
BuildRequires:  cargo
BuildRequires:  desktop-file-utils
BuildRequires:  gcc
BuildRequires:  hicolor-icon-theme
BuildRequires:  memory-constraints
BuildRequires:  rust >= 1.92
BuildRequires:  pkgconfig(fontconfig)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(xkbcommon)

# Locus runs in a meridian session and spawns meridian-picture-loader for
# sandboxed icon decoding; ash loads libvulkan.so.1 dynamically at run time.
Requires:       meridian
Requires:       meridian-picture-loader
Requires:       libvulkan.so.1()(64bit)
Requires:       hicolor-icon-theme >= 0.17

%description
Locus is the system monitor of the Meridian desktop, written in Rust. It lists
running apps and processes with their processor, memory, disk, and GPU usage,
and lets you end, kill, stop, continue, and adjust the priority of processes. It
also manages system and user systemd services with log inspection, configures
session startup apps with boot timing breakdowns, and graphs CPU, memory, disks,
network interfaces, and GPUs.

Everything except services is read from /proc and /sys, and processes are read
only while a page that shows them is visible.

%prep
%autosetup -n %{name}-%{version} -b 1
# Upstream crates occasionally ship executable source files whose #![...]
# attributes trip brp-mangle-shebangs when copied into debugsource.
find vendor -type f \( -name '*.rs' -o -name '*.c' -o -name '*.h' \) -perm /111 -exec chmod -x {} +

%build
# Limit concurrent thin-LTO debuginfo=1 rustc links by available worker memory.
%limit_build -m 6144
export CARGO_BUILD_JOBS="%{_smp_build_ncpus}"
export CARGO_HOME="$PWD/.cargo-home"
export LIBEXECDIR="%{_libexecdir}"
# Undo -flto=auto from optflags so C archives built by cc-rs link cleanly with rustc.
export CFLAGS="%{optflags} -fno-lto"
export CXXFLAGS="%{optflags} -fno-lto"
# Line-table debuginfo preserves -debuginfo/-debugsource packages with half the link memory.
export RUSTFLAGS="-C debuginfo=1 -C strip=none -C link-arg=-Wl,-z,relro,-z,now"
%if 0%{?_cargo_target_dir:1}
export CARGO_TARGET_DIR="%{_cargo_target_dir}"
%endif
cargo build --release --offline --locked

%install
%if 0%{?_cargo_target_dir:1}
target="%{_cargo_target_dir}/release"
%else
target="target/release"
%endif
install -Dpm 0755 "$target/locus" %{buildroot}%{_bindir}/locus

install -Dpm 0644 data/%{app_id}.desktop \
  %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dpm 0644 data/%{app_id}.metainfo.xml \
  %{buildroot}%{_datadir}/metainfo/%{app_id}.metainfo.xml
install -Dpm 0644 data/icons/hicolor/scalable/apps/%{app_id}.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
install -Dpm 0644 data/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg \
  %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

# English strings are compiled in; tag runtime Fluent catalogs with %%lang.
: > %{name}.lang
for catalog in locale/*/locus.ftl; do
  lang=$(basename "$(dirname "$catalog")")
  [ "$lang" = "en-US" ] && continue
  rpm_lang="${lang//-/_}"
  install -Dpm 0644 "$catalog" "%{buildroot}%{_datadir}/locale/${lang}/locus.ftl"
  echo "%%lang(${rpm_lang}) %{_datadir}/locale/${lang}/locus.ftl" >> %{name}.lang
done
sort -u -o %{name}.lang %{name}.lang

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
appstreamcli validate --no-net %{buildroot}%{_datadir}/metainfo/%{app_id}.metainfo.xml
test -x %{buildroot}%{_bindir}/locus

%files -f %{name}.lang
%license LICENSE
%doc README.md
%{_bindir}/locus
%{_datadir}/applications/%{app_id}.desktop
%{_datadir}/metainfo/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

%changelog
* Fri Jan 01 2027 sachesi <xsachesi@pm.me> - 0.6.2-0
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.12.1 with zbus 6.12
- Add openSUSE OBS and Arch AUR packaging

* Thu Dec 31 2026 sachesi <xsachesi@pm.me> - 0.6.1-0
- Package locus 0.6.1 for openSUSE OBS
