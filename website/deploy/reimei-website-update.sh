#!/usr/bin/env bash
# Keeps a copy of the Reimei website up to date from GitHub.
#
# It downloads only the website folder of the repository into SITE_DIR and
# refreshes it each time it runs. Point the web server at  SITE_DIR/website .
# If GitHub cannot be reached, or the download looks wrong, the copy being
# served is left exactly as it is.
#
#   SITE_DIR   where the copy lives          (default /srv/reimei-site)
#   REPO       where it comes from           (default the Reimei repository)
#   BRANCH     which branch                  (default main)
set -euo pipefail

SITE_DIR="${SITE_DIR:-/srv/reimei-site}"
REPO="${REPO:-https://github.com/PGNGamer/Reimei.git}"
BRANCH="${BRANCH:-main}"

if [[ ! -d "${SITE_DIR}/.git" ]]; then
    echo "First run: downloading the website folder into ${SITE_DIR}"
    mkdir -p "$(dirname "${SITE_DIR}")"
    git clone --quiet --depth 1 --filter=blob:none --sparse --branch "${BRANCH}" "${REPO}" "${SITE_DIR}.new"
    git -C "${SITE_DIR}.new" sparse-checkout set website
    test -s "${SITE_DIR}.new/website/index.html"
    mv "${SITE_DIR}.new" "${SITE_DIR}"
    echo "Done. Serve ${SITE_DIR}/website"
    exit 0
fi

cd "${SITE_DIR}"
before="$(git rev-parse HEAD)"
git fetch --quiet --depth 1 origin "${BRANCH}"
after="$(git rev-parse FETCH_HEAD)"
if [[ "${before}" == "${after}" ]]; then
    echo "Already up to date (${after:0:7})"
    exit 0
fi
# Look at the new version before switching to it
if ! git cat-file -e "${after}:website/index.html" 2>/dev/null; then
    echo "The new version has no website/index.html; keeping the current one" >&2
    exit 1
fi
git reset --quiet --hard "${after}"
echo "Updated ${before:0:7} -> ${after:0:7}"
