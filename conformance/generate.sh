#!/usr/bin/env sh
# Regenerates conformance/fixtures from genl/matice itself. Run through `scripts/kit parity
# regenerate`, which uses the PHP image pinned in parity.toml.
#
# The generator calls error_log() when @translations wants a generated file that is missing;
# those lines go to stderr and are not part of any fixture.
set -eu
cd "$(dirname "$0")/php"
composer install --no-interaction --no-progress --quiet
php generate.php 2>/dev/null
