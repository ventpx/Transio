# The caller passes only positional arguments. No file paths are evaluated as code.
set -eu
parent=$1 package=$2 exe=$3 restart=$4 expected=$5 version=$6
PATH=/usr/bin:/bin:/usr/sbin:/sbin
export PATH
i=0
while kill -0 "$parent" 2>/dev/null; do
    i=$((i + 1))
    [ "$i" -le 600 ] || exit 1
    sleep 0.1
done

if [ "$exe" = /usr/bin/transio ]; then
    # Authorization is handled by the desktop's polkit agent.
    trap 'if [ "$restart" = 1 ]; then "$exe" & fi' EXIT
    [ "$(sha256sum < "$package" | cut -d' ' -f1)" = "$expected" ]
    [ "$(dpkg-deb -f "$package" Package)" = transio ]
    [ "$(dpkg-deb -f "$package" Version)" = "$version" ]
    pkexec /usr/bin/apt-get install -y --no-remove "$package"
    exit 0
fi

app=${exe%/Contents/MacOS/Transio}
[ "${app##*/}" = Transio.app ]
work=$(mktemp -d "${app%/*}/.transio-update.XXXXXXXX")
cleanup() {
    if [ -d "$work/previous.app" ] && [ ! -e "$app" ]; then
        mv "$work/previous.app" "$app" || return
    fi
    if [ -d "$work/image" ]; then
        hdiutil detach "$work/image" >/dev/null 2>&1 || true
        rmdir "$work/image" 2>/dev/null || true
    fi
    rm -rf "$work/new.app"
    rmdir "$work" 2>/dev/null || true
    if [ "$restart" = 1 ]; then open "$app"; fi
}
trap cleanup EXIT
[ "$(shasum -a 256 < "$package" | cut -d' ' -f1)" = "$expected" ]
hdiutil attach -readonly -nobrowse -mountpoint "$work/image" "$package"
ditto "$work/image/Transio.app" "$work/new.app"
codesign --verify --deep --strict "$work/new.app"
info="$work/new.app/Contents/Info.plist"
[ "$(plutil -extract CFBundleIdentifier raw "$info")" = com.ventpx.Transio ]
[ "$(plutil -extract CFBundleShortVersionString raw "$info")" = "$version" ]
mv "$app" "$work/previous.app"
mv "$work/new.app" "$app"
rm -rf "$work/previous.app"
