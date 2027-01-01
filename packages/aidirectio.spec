# Wraps what inside.sh has built. The libraries are found by rpm itself.
Name: aidirectio
Version: %{version}
Release: 1
Summary: Private AI at home, reachable from anywhere
License: GPL-3.0-only
URL: https://github.com/Frequency32/AIDirectio
ExclusiveArch: x86_64
Requires: iproute, /usr/bin/pkexec, /usr/bin/xdg-open, systemd
# The letters for Chinese, which not every system has.
Recommends: default-fonts-cjk-sans
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

%description
Installs and runs local AI closed off from every network, chats with it encrypted on the disk, and lets only your own
devices in.

%install
cp -a %{tree}/. %{buildroot}/

%preun
if [ "$1" = 0 ]; then
GOODBYE
fi

%posttrans
HELLO

%files
/usr/bin/aidirectio
/usr/libexec/aidirectio
/usr/share/applications/aidirectio.desktop
/usr/share/icons/hicolor/*/apps/aidirectio.png
/usr/share/polkit-1/actions/io.github.frequency32.aidirectio.policy
%license /usr/share/licenses/aidirectio
