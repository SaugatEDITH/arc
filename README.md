# Arc — Linux Archive Manager

A fast, native Linux archive manager with both CLI and GUI.  
Supports: tar.gz · tar.bz2 · tar.xz · tar.zst · tar.lz4 · tar · zip · gz · bz2 · xz · zst

## Workspace layout

```
arc/
├── arc-core/   Pure Rust library — detection, compress, extract, list
├── arc-cli/    CLI binary  (arc compress / extract / list / test / info)
└── arc-gui/    GTK4 + libadwaita GUI
```

## Build

```bash
# CLI only (no GTK needed)
cargo build -p arc-cli --release

# GUI (requires GTK4 + libadwaita dev packages)
# Ubuntu/Debian: sudo apt install libgtk-4-dev libadwaita-1-dev
cargo build -p arc-gui --release
```

## CLI usage

```bash
arc compress -o archive.tar.gz ./folder1 file.txt
arc compress -o backup.zip -l 9 ./docs
arc extract  archive.tar.gz -d ./output
arc list     archive.tar.xz
arc test     archive.zip
arc info     archive.tar.zst
```
