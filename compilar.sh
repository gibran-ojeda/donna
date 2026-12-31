#!/bin/sh
# ./compilar.sh  ->  deja donna.exe, donna-cli.exe y donna-mcp.exe en dist/
set -e
cd "$(dirname "$0")"
docker build -q -t donna-build - < Dockerfile
docker run --rm \
  -v "$PWD:/tech/donna" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
  -v donna-compilado:/compilado -v donna-cargo:/usr/local/cargo/registry \
  donna-build sh -ec '
    cargo build --release --locked
    mkdir -p dist
    cp /compilado/x86_64-pc-windows-gnu/release/donna*.exe dist/
    chown -R '"$(id -u):$(id -g)"' dist Cargo.lock'
