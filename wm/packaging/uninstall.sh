#!/bin/sh
# Removes what install.sh installed. Takes the same --prefix.
exec sh "$(dirname -- "$0")/install.sh" --uninstall "$@"
