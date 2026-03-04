#!/usr/bin/env bash
set -euo pipefail

mkdir -p ~/.local/bin/
mkdir -p ${XDG_DATA_HOME:-~/.local/share}/{applications,icons/hicolor/scalable/apps}/

cp ./cosmic-ext-applet-workspace-indicator ~/.local/bin/
cp ./*.desktop ${XDG_DATA_HOME:-~/.local/share}/applications/
