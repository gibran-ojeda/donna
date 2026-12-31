#!/bin/sh
# Desde WSL: ./revisar.sh  ->  aplica las reglas de CONTRIBUTING.md. Si algo falla, no se integra.
set -e
cd "$(dirname "$0")"
docker build -q -t emily-build - < Dockerfile
docker run --rm \
  -v "$PWD:/tech/emily" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
  -v emily-compilado:/compilado -v emily-cargo:/usr/local/cargo/registry \
  emily-build sh -ec '
    echo "== formato";   cargo fmt --check
    echo "== calidad";   cargo clippy --release --locked --all-targets -- -D warnings
    echo "== librerías"; cargo deny check
    echo "== pruebas";   cargo test --release --locked --lib --no-run 2>&1 | tee /tmp/pruebas.log
    mkdir -p dist
    cp "$(sed -n "s/.*Executable.*(\(.*\.exe\)).*/\1/p" /tmp/pruebas.log)" dist/pruebas.exe
    chown -R '"$(id -u):$(id -g)"' dist'
./dist/pruebas.exe
echo "Todo en orden."
