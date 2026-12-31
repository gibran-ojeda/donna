#!/bin/bash
# ./revisar.sh  ->  aplica las reglas de CONTRIBUTING.md y deja el resultado en reportes/.
# ./revisar.sh documentos revisa solo los commits y los secretos: basta si no cambió nada más.
# En GitHub (CI=true) y en Linux no hay voces de Windows en español: se saltan las pruebas que transcriben y, con ellas, la cobertura.
set -eo pipefail
cd "$(dirname "$0")"
command -v powershell.exe > /dev/null || CI=true
COBERTURA_MINIMA=80
DUPLICADO_MAXIMO=3
GITLEAKS=ghcr.io/gitleaks/gitleaks:v8.30.1
NODE=node:26.12.1-trixie-slim
COMMIT='^(feat|fix|docs|style|refactor|perf|test|chore|revert|build|ci)(\([a-z0-9][a-z0-9_ -]*\))?: .{10,100}$'
# Se mide la lógica. Lo que habla con Windows o dibuja no se compila aquí: se prueba a mano.
SIN_COBERTURA='(registry|rustc|tinyasr)'

en_docker() {
  docker run --rm -v "$PWD:/tech/donna" -v "$PWD/../tinyasr:/tech/tinyasr:ro" \
    -v donna-compilado:/compilado -v donna-cargo:/usr/local/cargo/registry donna-build "$@"
}

revisar() {
  echo "== commits"
  # Desde que existen estas reglas; los merges los nombra GitHub.
  local reglas
  reglas=$(git log --diff-filter=A --format=%H -- revisar.sh | tail -1)
  if git log --no-merges "$reglas..HEAD" --format=%s | grep -vE "$COMMIT"; then
    echo "Esos asuntos no siguen el formato."
    return 1
  fi

  echo "== secretos"
  docker run --rm -v "$PWD:/repo:ro" "$GITLEAKS" git /repo --no-banner --redact
  git ls-files | grep -E '^(transcripciones|reportes)/|\.wav$' && return 1

  if [ "$1" = documentos ]; then
    echo "Todo en orden: solo se revisaron commits y secretos."
    return
  fi

  echo "== duplicado"
  docker run --rm -v "$PWD/src:/src:ro" "$NODE" npx --yes jscpd@4.0.5 /src --threshold "$DUPLICADO_MAXIMO" --reporters console

  mkdir -p dist
  [ -n "$CI" ] || powershell.exe -NoProfile -ExecutionPolicy Bypass -File pruebas/voces.ps1 dist/voces
  docker build -q -t donna-build - < Dockerfile
  en_docker bash -eo pipefail -c '
    echo "== formato";   cargo fmt --check
    echo "== calidad";   cargo clippy --release --locked --all-targets -- -D warnings
    echo "== librerías"; cargo deny check

    echo "== pruebas"
    if [ -n "$3" ]; then
      cargo test --release --locked --lib --target x86_64-unknown-linux-gnu --target-dir /compilado/cobertura
      exit
    fi
    # Solo se mide Donna: medir también tinyasr haría lentísimo el modelo.
    printf "%s\n" "#!/bin/sh" "exec \"\$@\" -C instrument-coverage" > /tmp/medir
    chmod +x /tmp/medir
    export RUSTC_WORKSPACE_WRAPPER=/tmp/medir LLVM_PROFILE_FILE=/tmp/c.profraw
    linux="--release --locked --lib --target x86_64-unknown-linux-gnu --target-dir /compilado/cobertura"
    cargo test $linux -- --include-ignored
    prueba=$(cargo test $linux --no-run --message-format json 2>/dev/null | sed -n "s/.*\"executable\":\"\([^\"]*\)\".*/\1/p" | tail -1)

    echo "== cobertura"
    llvm=$(dirname "$(find "$(rustc --print sysroot)" -name llvm-cov)")
    "$llvm/llvm-profdata" merge -sparse /tmp/c.profraw -o /tmp/c.profdata
    "$llvm/llvm-cov" report "$prueba" -instr-profile=/tmp/c.profdata --ignore-filename-regex="$1" | tee /tmp/c.txt
    awk -v m="$2" "/^TOTAL/ { v = \$10 + 0; ok = v >= m; print \"Líneas cubiertas: \" v \"% (mínimo \" m \"%)\" } END { exit !ok }" /tmp/c.txt
  ' _ "$SIN_COBERTURA" "$COBERTURA_MINIMA" "${CI:-}"
  echo "Todo en orden."
}

mkdir -p reportes
rama=$(git branch --show-current | tr / -)
reporte="reportes/$(date +%Y-%m-%d-%H%M%S)-${rama:-sin-rama}.txt"
echo "Reporte: $reporte"
# En un subproceso con su propio -e: dentro de una tubería, el fallo de un paso debe detener el resto.
(set -eo pipefail; revisar "$@") 2>&1 | tee "$reporte"
