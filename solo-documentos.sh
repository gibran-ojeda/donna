#!/bin/sh
# git diff --name-only ... | ./solo-documentos.sh  ->  dice "si" si ningún archivo de la lista entra al programa ni al .zip.
# Se listan los documentos, no el código: un archivo nuevo o que no se conoce siempre compila.
# src/guia.md, notas/LEEME.txt, LICENSE, NOTICE y licencias/ parecen documentos, pero sí llegan a quien usa Donna.
archivos=$(cat)
if [ -n "$archivos" ] && ! printf '%s\n' "$archivos" |
  grep -qvE '^(README(\.en)?|CONTRIBUTING|AGENTS|CLAUDE)\.md$|^notas/plan\.md$|^notas/versiones/[^/]+\.md$'; then
  echo si
else
  echo no
fi
