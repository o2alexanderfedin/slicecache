set -e; . /shared/env.sh; cd ~/work/slicecache
git fetch -q; git checkout -q --detach origin/feature/phase-04-libp2p-peer-exchange; git rev-parse --short HEAD
