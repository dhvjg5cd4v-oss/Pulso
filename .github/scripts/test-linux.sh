#!/usr/bin/env bash
set -euo pipefail

scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
export XDG_CONFIG_HOME="$scratch/config" XDG_DATA_HOME="$scratch/data"
export PULSO_PREFIX="$scratch/programas locais"
tar -xzf dist/Pulso-*-Linux-x86_64.tar.gz -C "$scratch"
"$scratch/Pulso/Instalar-linux.sh"
installed="$PULSO_PREFIX/bin/pulso"
"$installed" --version
"$installed" status
test -f "$XDG_DATA_HOME/applications/pulso.desktop"

mkdir -p "$scratch/bin"
cat > "$scratch/bin/mangohud" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
test "${MANGOHUD_CONFIG+x}" = ''
test "$MANGOHUD_CONFIGFILE" = "$XDG_CONFIG_HOME/pulso/MangoHud.conf"
grep -qx 'fps' "$MANGOHUD_CONFIGFILE"
exec "$@"
MOCK
chmod +x "$scratch/bin/mangohud"
PATH="$scratch/bin:$PATH" MANGOHUD_CONFIG="fps=0" "$installed" run -- bash -c 'test "$1" = "argumento com espaços"' bash 'argumento com espaços'
PATH="$scratch/bin:$PATH" MANGOHUD_CONFIG="fps=0" "$installed" run --vulkan -- bash -ec '
    test "$MANGOHUD" = 1
    test "${MANGOHUD_CONFIG+x}" = ""
    test "$MANGOHUD_CONFIGFILE" = "$XDG_CONFIG_HOME/pulso/MangoHud.conf"
    test "$1" = "argumento Vulkan com espaços"
' bash 'argumento Vulkan com espaços'

if command -v xvfb-run >/dev/null; then
    status=0
    LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a timeout 6s "$installed" --demo || status=$?
    test "$status" -eq 124
fi
