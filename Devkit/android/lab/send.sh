set -euo pipefail
name=${1:?usage: bash send.sh name scene ...}
shift
[[ "$name" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && $# -gt 0 ]] || exit 2
out="${LAB_OUT:-${LANE_DIR:?}/phone-lab}"
dir="${FW_HANDOVER:?}/phone"
mkdir -p "$dir"
for file in "$dir/$name".{apk,req,json,txt} "$HOME/farm/night/results/$name".{json,txt}; do
    [[ ! -e "$file" ]] || { echo "Name already in use: $name" >&2; exit 1; }
done
cp "$out/lab.apk" "$dir/$name.apk"
printf '%s\n' "$*" > "$dir/$name.tmp"
mv "$dir/$name.tmp" "$dir/$name.req"
echo "$dir/$name.req"
