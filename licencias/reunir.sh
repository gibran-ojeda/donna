#!/bin/sh
# Junta los textos de licencia de todo lo que va dentro del .exe y de los modelos. Lo usa empaquetar.sh.
set -e
echo "Donna incluye lo siguiente. Los créditos de los modelos están en NOTICE."
printf '\n==== tinyasr ====\n\n'
cat ../tinyasr/LICENSE
printf '\n==== Silero VAD ====\n\n'
cat licencias/silero-vad.txt
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal --prefix none --format '{p}|{l}|{r}' > /tmp/arbol
sed 's/ ([^)]*)//g' /tmp/arbol | sort -u | grep -vE '^(donna|tinyasr) ' | while IFS='|' read -r nombre licencia origen; do
  printf '\n==== %s (%s) ====\n%s\n\n' "$nombre" "$licencia" "$origen"
  carpeta=$(echo "$nombre" | sed 's/ v/-/')
  # Hay librerías que no traen el texto en su paquete: quedan su licencia y su origen.
  find /usr/local/cargo/registry/src/*/"$carpeta" -type f \
    \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' -o -path '*/fonts/*.txt' \) -exec cat {} +
done
