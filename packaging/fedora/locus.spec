%global app_id org.hexmoss.Locus
# Line-table debuginfo preserves -debuginfo/-debugsource packages with half the link memory.
%global rustflags_debuginfo 1

Name:           locus
# The release workflow and Copr set Version to the tag they build.
Version:        0.6.2
Release:        1%{?dist}
Summary:        Watch resources and end processes

# Own crate: GPL-3.0-or-later.
# Statically linked dependency breakdown is installed in LICENSE.dependencies.
License:        (0BSD OR Apache-2.0 OR MIT) AND (Apache-2.0 OR Apache-2.0 WITH LLVM-exception OR MIT) AND (Apache-2.0 OR GPL-2.0-only) AND (Apache-2.0 OR LGPL-2.1-or-later OR MIT) AND (Apache-2.0 OR MIT) AND (Apache-2.0 OR MIT OR Zlib) AND BSD-2-Clause AND BSD-3-Clause AND GPL-3.0-or-later AND ISC AND MIT AND (MIT OR Unlicense) AND Unicode-3.0 AND Zlib
URL:            https://github.com/hexmoss-dev/locus
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz
# Offline vendored crate sources produced for each tagged release.
Source1:        %{url}/releases/download/v%{version}/%{name}-%{version}-vendor.tar.xz

# Matches the architectures supported by the meridian runtime packages.
ExclusiveArch:  x86_64 aarch64 riscv64

BuildRequires:  appstream
BuildRequires:  cargo-rpm-macros >= 24
BuildRequires:  desktop-file-utils
BuildRequires:  gcc
BuildRequires:  rust >= 1.92
BuildRequires:  pkgconfig(fontconfig)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(xkbcommon)

# Locus runs in a meridian session and spawns meridian-picture-loader for
# sandboxed icon decoding; ash loads libvulkan.so.1 dynamically at run time.
Requires:       meridian
Requires:       meridian-picture-loader%{?_isa}
Requires:       vulkan-loader%{?_isa}
Requires:       hicolor-icon-theme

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
%cargo_prep -v vendor
# Upstream crates occasionally ship executable source files whose #![...]
# attributes trip brp-mangle-shebangs when copied into debugsource.
find vendor -type f \( -name '*.rs' -o -name '*.c' -o -name '*.h' \) -perm /111 -exec chmod -x {} +

%build
%{cargo_build}

%cargo_license_summary
%{cargo_license} > LICENSE.dependencies
%cargo_vendor_manifest
chmod 0644 LICENSE.dependencies cargo-vendor.txt

%install
install -Dpm 0755 target/rpm/locus %{buildroot}%{_bindir}/locus

install -Dpm 0644 data/%{app_id}.desktop \
  %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dpm 0644 data/%{app_id}.metainfo.xml \
  %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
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
# Clear inherited setgid or default ACL bits on staged directories.
find %{buildroot} -type d -exec chmod 00755 {} +

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
appstreamcli validate --no-net --pedantic %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
test -x %{buildroot}%{_bindir}/locus

%files -f %{name}.lang
%license LICENSE
%license LICENSE.dependencies
%license cargo-vendor.txt
%doc README.md
%{_bindir}/locus
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

%changelog
* Fri Jan 01 2027 sachesi <xsachesi@pm.me> - 0.6.2-1
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.12.1 with zbus 6.12
- Add openSUSE OBS and Arch AUR packaging

* Wed Dec 30 2026 sachesi <xsachesi@pm.me> - 0.6.1-1
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.11.2

* Wed Dec 30 2026 sachesi <xsachesi@pm.me> - 0.6.0-1
- Publish Actions, View, and Go menus to the global menu bar with Preferences in the application menu
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.11.0 with zbus 6.11

* Tue Dec 29 2026 sachesi <xsachesi@pm.me> - 0.5.4-1
- Detect non-PCI platform GPUs, skip firmware framebuffers, and read CPU temperature from labeled hwmon channels or ARM thermal zones
- Dismiss active process and service search bars on Escape and validate autostart desktop IDs
- Bound journalctl, process detail, socket table, and GPU file descriptor reads and use unaligned reads with a Drop guard in getifaddrs
- Cache GPU tables and absent sensors, memoize the closed details panel, and skip unused graph fill allocations
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.10.0 with zbus 6.9

* Sat Dec 26 2026 sachesi <xsachesi@pm.me> - 0.5.3-1
- Cap /proc cmdline and environ reads and bound scanned process threads and file descriptors
- Deduplicate fdinfo reads in process details and let idle blocking worker threads exit
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.9.0

* Thu Dec 24 2026 sachesi <xsachesi@pm.me> - 0.5.2-1
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.8.3

* Thu Dec 24 2026 sachesi <xsachesi@pm.me> - 0.5.1-1
- Scroll process and service tables under a unified floating toolbar and column header band
- Keep sidebar and details panel content rendered during the closing slide animation
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.8.2

* Thu Dec 24 2026 sachesi <xsachesi@pm.me> - 0.5.0-1
- Move settings writes and startup I/O off the UI thread, reuse systemd bus connections, and cut table and chart overhead
- Switch application ID to org.hexmoss.Locus and show the localized System Monitor name
- Build against meridian-toolkit, meridian-desktop, and meridian-i18n 0.8.1

* Tue Dec 22 2026 sachesi <xsachesi@pm.me> - 0.4.0-1
- Filter Apps tab to desktop applications, expand Tree by default, and adopt satin icon
- Release 0.4.0 against meridian-toolkit 0.7.0 crates

* Fri Dec 18 2026 sachesi <xsachesi@pm.me> - 0.3.6-1
- Float narrow view switchers in the bottom bar and mark active search buttons
- Release 0.3.6 against meridian-toolkit 0.6.1 crates

* Thu Dec 17 2026 sachesi <xsachesi@pm.me> - 0.3.5-1
- Round the segmented memory bar track as a continuous squircle across corner tiers
- Release 0.3.5 against Meridian 0.6.0

* Wed Dec 16 2026 sachesi <xsachesi@pm.me> - 0.3.4-1
- Release 0.3.4 against Meridian 0.5.0

* Wed Dec 16 2026 sachesi <xsachesi@pm.me> - 0.3.3-1
- Release 0.3.3 against Meridian 0.4.0

* Mon Dec 14 2026 sachesi <xsachesi@pm.me> - 0.3.2-1
- Release 0.3.2 against Meridian 0.3.0
- Read /proc and /sys files larger than 4 KiB to EOF without spinning

* Sun Dec 13 2026 sachesi <xsachesi@pm.me> - 0.3.1-1
- Release 0.3.1 against Meridian toolkit 0.2.1
- Switch application ID to io.github.meridian_de.locus
- Migrate localization to Meridian Fluent catalogs

* Sun Dec 13 2026 sachesi <xsachesi@pm.me> - 0.3.0-1
- Release 0.3.0 against meridian-toolkit and meridian-desktop 0.2.0
- Complete Russian and Ukrainian translations and scope per-process reads

* Sat Dec 12 2026 sachesi <xsachesi@pm.me> - 0.2.0-1
- Build with cargo-rpm-macros against meridian-toolkit and meridian-desktop
- Bundle dependency license summary and vendored crate manifest
- Require meridian, meridian-picture-loader, and vulkan-loader at runtime
