#!/usr/bin/env bash
# Derlenmiş solis.exe'den Microsoft Store paketini (target/store/solis.msix) yapar.
# Windows SDK ister. Kimlik bilgileri Partner Center'daki "Product identity" sayfasından gelir;
# verilmezse yalnızca denemeye yarayan bir kimlik kullanılır. STORE_ARCH, solis.exe'nin
# derlendiği işlemcidir: x64 ya da arm64.
set -euo pipefail
cd "$(dirname "$0")/.."
name="${STORE_NAME:-Solis.Deneme}"
publisher="${STORE_PUBLISHER:-CN=Solis Deneme}"
publisher_name="${STORE_PUBLISHER_NAME:-Solis Deneme}"
title="${STORE_TITLE:-Solis}"
arch="${STORE_ARCH:-x64}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
sdk="$(ls -d "/c/Program Files (x86)/Windows Kits/10/bin/"10.*/x64 | sort -V | tail -1)"
out=target/store
rm -rf "$out"
mkdir -p "$out/paket"
cp target/release/solis.exe LICENSE THIRD-PARTY.txt "$out/paket/"
cp -r store/Assets "$out/paket/"
sed -e "s|{NAME}|$name|; s|{PUBLISHER}|$publisher|; s|{PUBLISHER_NAME}|$publisher_name|; s|{TITLE}|$title|g; s|{VERSION}|$version|; s|{ARCH}|$arch|" \
  store/AppxManifest.xml > "$out/paket/AppxManifest.xml"
export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*'
cd "$out"
"$sdk/makepri.exe" createconfig /cf priconfig.xml /dq en /pv 10.0.0 /o
# Kaynaklar tek dosyada kalsın; ayrı ayrı bölünmüş hali yalnızca paket demetleri içindir.
sed -i '/<packaging>/,/<\/packaging>/d' priconfig.xml
"$sdk/makepri.exe" new /pr paket /cf priconfig.xml /mn paket\\AppxManifest.xml /of paket\\resources.pri /o
"$sdk/makeappx.exe" pack /d paket /p solis.msix /o
