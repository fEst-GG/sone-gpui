#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
app_id=io.github.fEst-GG.sone

desktop-file-validate "$root/data/$app_id.desktop"

# The app id is fixed by the maintainer and contains a hyphen and uppercase
# letters, which AppStream flags; every other issue fails the check.
issues=$(appstreamcli validate --no-net "$root/data/$app_id.metainfo.xml" 2>&1 || true)
echo "$issues"
if echo "$issues" | grep -E '^[EWIP]:' | grep -vE 'cid-rdns-contains-hyphen|cid-contains-uppercase-letter' | grep .; then
    exit 1
fi
