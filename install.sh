#!/bin/bash
set -e

echo "Building Arc Archive Manager..."
cargo build --release -p arc-gui -p arc-cli

echo "Installing binaries to ~/.local/bin..."
mkdir -p ~/.local/bin
cp target/release/arc-gui ~/.local/bin/
cp target/release/arc-cli ~/.local/bin/arc

echo "Installing desktop entry to ~/.local/share/applications..."
mkdir -p ~/.local/share/applications
cp arc.desktop ~/.local/share/applications/

echo "Updating desktop database..."
if command -v update-desktop-database &> /dev/null; then
    update-desktop-database ~/.local/share/applications
fi

echo "Updating MIME database..."
if command -v update-mime-database &> /dev/null; then
    update-mime-database ~/.local/share/mime || true
fi

echo "Installation complete! You should now be able to find 'Arc Archive Manager' in your app launcher."
