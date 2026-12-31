#!/bin/sh
# Desde WSL: ./compilar.sh  ->  deja emily.exe, emily-cli.exe y pruebas.exe en dist/
set -e
cd "$(dirname "$0")"
docker build -q -t emily-build - < Dockerfile
docker run --rm \
  -v "$PWD:/tech/emily" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
  -v emily-compilado:/compilado -v emily-cargo:/usr/local/cargo/registry \
  emily-build sh -ec '
    cargo build --release
    cargo test --release --no-run 2>&1 | tee /tmp/pruebas.log
    mkdir -p dist
    cp /compilado/x86_64-pc-windows-gnu/release/emily.exe /compilado/x86_64-pc-windows-gnu/release/emily-cli.exe dist/
    cp "$(sed -n "s/.*Executable.*(\(.*\.exe\)).*/\1/p" /tmp/pruebas.log)" dist/pruebas.exe
    chown -R '"$(id -u):$(id -g)"' dist Cargo.lock'
