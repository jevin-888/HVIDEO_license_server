#!/bin/bash
set -eu
for path in \
  /tmp/license-server-source-package-20261108 \
  /tmp/license-server-cloud-source-20261108.tar.gz \
  /tmp/license-server-package-source-20261108.sh \
  /tmp/license-server-source-20261108; do
  case "$path" in
    /tmp/license-server-source-package-20261108|/tmp/license-server-cloud-source-20261108.tar.gz|/tmp/license-server-package-source-20261108.sh|/tmp/license-server-source-20261108) ;;
    *) exit 1 ;;
  esac
done
rm -rf -- \
  /tmp/license-server-source-package-20261108 \
  /tmp/license-server-cloud-source-20261108.tar.gz \
  /tmp/license-server-package-source-20261108.sh \
  /tmp/license-server-source-20261108
echo 'Removed only this source export staging directory and transfer files.'
