A="orb -m slicecache-a bash"; B="orb -m slicecache-b bash"; R=/shared/runs.jsonl; : > $R
$A /shared/release.sh; $A /shared/install.sh; $B /shared/install.sh
$A /shared/net.sh off; $B /shared/net.sh off
$A /shared/fresh.sh; $A /shared/build.sh a-fill >> $R
for i in 1 2 3; do
  $B /shared/build.sh b-none none >> $R
  for rate in off 1gbit 100mbit; do
    $A /shared/net.sh $rate; $B /shared/net.sh $rate
    $B /shared/fresh.sh wait; $B /shared/build.sh b-peer-$rate >> $R
  done
  $B /shared/build.sh b-local >> $R
done
$A /shared/net.sh off; $B /shared/net.sh off; echo done
