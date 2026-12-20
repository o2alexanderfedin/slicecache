# rate or "off"; each machine limits what it sends and adds 1 ms
sudo tc qdisc del dev eth0 root 2>/dev/null
[ "$1" = off ] || sudo tc qdisc add dev eth0 root netem rate $1 delay 1ms limit 10000
tc qdisc show dev eth0 | head -1
