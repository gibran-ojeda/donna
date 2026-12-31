#!/bin/sh
# Después de compilar.sh: ./empaquetar.sh  ->  deja dist/Emily-<versión>-windows-x64.zip, listo para quien no compila.
set -e
cd "$(dirname "$0")"
sha256sum -c modelos.sha256
docker run --rm \
  -v "$PWD:/tech/emily" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
  -v emily-cargo:/usr/local/cargo/registry \
  emily-build sh -ec '
    version=$(sed -n "s/^version = \"\(.*\)\"/\1/p" Cargo.toml | head -1)
    mkdir -p /tmp/Emily/modelos
    cp dist/emily.exe dist/emily-cli.exe dist/emily-mcp.exe LICENSE NOTICE /tmp/Emily/
    sed "s/\$/\r/" notas/LEEME.txt > /tmp/Emily/LEEME.txt
    cp ../tinyasr/models/en-es-it-pt.tzf.gz ../tinyasr/models/silero_vad.onnx.gz ../tinyasr/models/tinylid.bin.gz \
      modelos/voxceleb_CAM++.onnx /tmp/Emily/modelos/
    sh licencias/reunir.sh > /tmp/Emily/LICENCIAS-DE-TERCEROS.txt
    cd /tmp
    rm -f /tech/emily/dist/Emily-*.zip
    zip -qr "/tech/emily/dist/Emily-$version-windows-x64.zip" Emily
    chown '"$(id -u):$(id -g)"' /tech/emily/dist/Emily-*.zip'
ls -l dist/Emily-*.zip
