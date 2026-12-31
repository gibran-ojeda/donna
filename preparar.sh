#!/bin/sh
# ./preparar.sh  ->  baja tinyasr (junto a esta carpeta) y los modelos, y comprueba que sean los de siempre.
set -e
cd "$(dirname "$0")"
TINYASR=c2e03f26442ab2e4b9e14c3919a85eede2f86d84
CAMPPLUS=acf623ad8ca746e50baa432255cf8fc57c669c45

if [ ! -d ../tinyasr ]; then
  git clone --filter=blob:none --no-checkout https://github.com/dkaraush/tinyasr.git ../tinyasr
  # Solo los modelos que usa Emily: todos juntos pesan más de 1 GB.
  git -C ../tinyasr sparse-checkout set --no-cone '/*' '!/web/' '!/models/*' \
    '/models/en-es-it-pt.tzf.gz' '/models/silero_vad.onnx.gz' '/models/tinylid.bin.gz'
  git -C ../tinyasr checkout -q "$TINYASR"
fi
if [ ! -f modelos/voxceleb_CAM++.onnx ]; then
  curl -fL --retry 3 --create-dirs -o modelos/voxceleb_CAM++.onnx \
    "https://huggingface.co/Wespeaker/wespeaker-voxceleb-campplus/resolve/$CAMPPLUS/voxceleb_CAM++.onnx"
fi
sha256sum -c modelos.sha256
