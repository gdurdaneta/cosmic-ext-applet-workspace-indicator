name := 'cosmic-ext-applet-workspace-indicator'
export APPID := 'dev.Gera.CosmicWorkspaceIndicator'

[private]
default:
    @just --list

clean:
    cargo clean

fmt:
    cargo fmt

check *args: fmt
    cargo clippy --all-features {{args}} -- -W clippy::pedantic

run *args:
    cargo run {{args}}

build-release:
    cargo build --release

install: build-release
    sudo cp target/release/{{name}} /usr/bin/
    sudo cp res/*.desktop /usr/share/applications/
    sudo update-desktop-database /usr/share/applications/

uninstall:
    sudo rm -f /usr/bin/{{name}}
    sudo rm -f /usr/share/applications/dev.Gera.CosmicWorkspaceIndicator.desktop
    sudo update-desktop-database /usr/share/applications/
