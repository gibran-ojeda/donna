#!/bin/sh
# Después de compilar.sh: ./empaquetar.sh  ->  deja dist/Donna-<versión>-windows-x64.zip, listo para quien no compila.
set -e
cd "$(dirname "$0")"
sha256sum -c modelos.sha256
docker run --rm \
  -v "$PWD:/tech/donna" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
  -v donna-cargo:/usr/local/cargo/registry \
  donna-build sh -ec '
    version=$(sed -n "s/^version = \"\(.*\)\"/\1/p" Cargo.toml | head -1)
    mkdir -p /tmp/Donna/modelos
    cp dist/donna.exe dist/donna-cli.exe dist/donna-mcp.exe LICENSE NOTICE /tmp/Donna/
    sed "s/\$/\r/" notas/LEEME.txt > /tmp/Donna/LEEME.txt
    cp ../tinyasr/models/en-es-it-pt.tzf.gz ../tinyasr/models/silero_vad.onnx.gz ../tinyasr/models/tinylid.bin.gz \
      modelos/voxceleb_CAM++.onnx /tmp/Donna/modelos/
    sh licencias/reunir.sh > /tmp/Donna/LICENCIAS-DE-TERCEROS.txt
    cd /tmp
    rm -f /tech/donna/dist/Donna-*.zip
    zip -qr "/tech/donna/dist/Donna-$version-windows-x64.zip" Donna
    chown '"$(id -u):$(id -g)"' /tech/donna/dist/Donna-*.zip'
ls -l dist/Donna-*.zip
