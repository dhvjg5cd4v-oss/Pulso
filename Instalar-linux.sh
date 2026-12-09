#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
prefix=${PULSO_PREFIX:-"$HOME/.local"}
applications=${XDG_DATA_HOME:-"$HOME/.local/share"}/applications
destination=$prefix/bin/pulso

if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
    printf '%s\n' 'Este pacote requer Linux x86_64.' >&2
    exit 1
fi
if [[ $destination != /* || $applications != /* || $destination == *$'\n'* || $destination == *$'\r'* ]]; then
    printf '%s\n' 'Use um caminho absoluto sem quebras de linha para a instalação.' >&2
    exit 1
fi
install -Dm755 "$root/pulso" "$destination"
mkdir -p "$applications"

# The desktop specification requires quoting spaces and escaping field codes and shell characters.
entry=${destination//\\/\\\\\\\\}
entry=${entry//\%/%%}
entry=${entry//\"/\\\\\"}
entry=${entry//\$/\\\\\$}
entry=${entry//\`/\\\\\`}
cat > "$applications/pulso.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Pulso
Comment=Monitor de desempenho para jogos
Exec="$entry"
Icon=utilities-system-monitor
Terminal=false
Categories=Game;Utility;
DESKTOP

printf 'Pulso instalado em %s\n' "$destination"
