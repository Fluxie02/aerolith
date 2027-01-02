#!/bin/sh
# Builds AEROLITH and installs it, for those who do not use the PKGBUILD.
set -eu

usage() {
    cat <<'END'
Usage: install.sh [--prefix /usr/local|/usr] [--no-build] [--uninstall]

  --prefix DIR   where to install (default /usr/local)
  --no-build     install the binary that is already built
  --uninstall    remove what this script installed

Build as your normal user; sudo is asked for only to copy the files.
With DESTDIR set, files go below it and sudo is not used.
END
}

prefix=/usr/local
build=yes
remove=no
while [ "$#" -gt 0 ]; do
    case $1 in
        --prefix)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            prefix=$2
            shift
            ;;
        --no-build) build=no ;;
        --uninstall) remove=yes ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            usage >&2
            exit 2
            ;;
    esac
    shift
done
case $prefix in
    /usr | /usr/local) ;;
    *)
        echo "The prefix must be /usr/local or /usr: login screens and systemd look nowhere else." >&2
        exit 2
        ;;
esac

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
wm=$(dirname -- "$here")
dest=${DESTDIR:-}

# Never overwrite or delete files that the package manager owns.
if [ -z "$dest" ] && command -v pacman >/dev/null 2>&1 &&
    pacman -Qoq "$prefix/bin/aerolith-wm" >/dev/null 2>&1; then
    echo "$prefix/bin/aerolith-wm belongs to a package. Use pacman instead." >&2
    exit 1
fi

sudo=
if [ -z "$dest" ] && [ "$(id -u)" -ne 0 ]; then
    sudo=sudo
fi

bin=$dest$prefix/bin
sessions=$dest$prefix/share/wayland-sessions
units=$dest$prefix/lib/systemd/user
portals=$dest$prefix/share/xdg-desktop-portal
doc=$dest$prefix/share/doc/aerolith
pam=$dest/etc/pam.d/aerolith

if [ "$remove" = yes ]; then
    $sudo rm -f "$bin/aerolith-wm" "$bin/aerolith-session" "$sessions/aerolith.desktop" \
        "$units/aerolith-session.target" "$portals/aerolith-portals.conf" \
        "$doc/aerolith.example.toml" "$doc/CONFIG.md"
    $sudo rmdir "$doc" 2>/dev/null || true
    other=/usr
    [ "$prefix" = /usr ] && other=/usr/local
    if [ -e "$dest$other/bin/aerolith-wm" ]; then
        echo "Kept $pam: another copy is installed in $other."
    elif [ -e "$pam" ]; then
        if cmp -s "$pam" "$here/pam.d/aerolith"; then
            $sudo rm -f "$pam"
        else
            echo "Kept $pam: it was changed."
        fi
    fi
    echo "AEROLITH was removed. Your settings in ~/.config/aerolith are kept."
    exit 0
fi

target=${CARGO_TARGET_DIR:-$wm/target}
if [ "$build" = yes ]; then
    if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
        echo "Run this as your normal user, not with sudo." >&2
        exit 1
    fi
    # Takes longer to build and runs a little faster, as in the PKGBUILD.
    (
        cd "$wm"
        export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
        CARGO_TARGET_DIR="$target" cargo build --release --locked -p aerolith-wm
    )
fi
binary=$target/release/aerolith-wm
[ -x "$binary" ] || { echo "Not built yet: $binary is missing." >&2; exit 1; }

# Login screens do not always have /usr/local/bin in their PATH.
desktop=$(mktemp)
trap 'rm -f "$desktop"' EXIT
if [ "$prefix" = /usr ]; then
    cp "$here/aerolith.desktop" "$desktop"
else
    sed "s|^\(\(Try\)\{0,1\}Exec=\)aerolith-session|\1$prefix/bin/aerolith-session|" \
        "$here/aerolith.desktop" >"$desktop"
fi

$sudo install -Dm755 "$binary" "$bin/aerolith-wm"
$sudo install -Dm755 "$here/aerolith-session" "$bin/aerolith-session"
$sudo install -Dm644 "$desktop" "$sessions/aerolith.desktop"
$sudo install -Dm644 "$here/aerolith-session.target" "$units/aerolith-session.target"
$sudo install -Dm644 "$here/aerolith-portals.conf" "$portals/aerolith-portals.conf"
$sudo install -Dm644 "$wm/crates/config/aerolith.example.toml" "$doc/aerolith.example.toml"
$sudo install -Dm644 "$wm/docs/CONFIG.md" "$doc/CONFIG.md"
if [ -e "$pam" ] && ! cmp -s "$pam" "$here/pam.d/aerolith"; then
    echo "Kept your $pam."
else
    $sudo install -Dm644 "$here/pam.d/aerolith" "$pam"
fi

if [ -z "$dest" ]; then
    echo "Installed. Log out and choose AEROLITH on the login screen,"
    echo "or run aerolith-session on a virtual terminal."
fi
