#!/bin/sh
# Desde WSL: ./compilar.sh  ->  deja emily.exe y emily-cli.exe en dist/
set -e
cd "$(dirname "$0")"
docker build -q -t emily-build - < Dockerfile
docker run --rm \
  -v "$PWD:/tech/emily" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
  -v emily-compilado:/compilado -v emily-cargo:/usr/local/cargo/registry \
  emily-build sh -ec '
    cargo build --release --locked
    mkdir -p dist
    cp /compilado/x86_64-pc-windows-gnu/release/emily.exe /compilado/x86_64-pc-windows-gnu/release/emily-cli.exe dist/
    chown -R '"$(id -u):$(id -g)"' dist Cargo.lock'
