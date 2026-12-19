#!/usr/bin/env python3
# Measurement script, read only: How much of target folders can share 4 KiB blocks, under different ways to pair files?
# With GROUPS=file.json ({"crate_or_test_name": "group"}) it counts by group; a name that is not in it is third-party.
# usage: equal-blocks.py NAME=TARGET ...   (the first one is the reference; later ones may use all before them)
import json,os,sys,re,hashlib,time
from collections import defaultdict,Counter
from multiprocessing import Pool
B=4096
def blocks(p):
    out=[]
    try:
        with open(p,'rb',buffering=1<<20) as f:
            while True:
                b=f.read(B)
                if not b: break
                out.append(int.from_bytes(hashlib.blake2b(b,digest_size=8).digest(),'little'))
    except OSError: return p,None
    return p,out
def stem(rel):
    # file name with no cargo hashes: libfoo-0123456789abcdef.rlib -> libfoo.rlib ; incremental/foo-hash/s-x/y -> inc/foo/y
    parts=rel.split(os.sep)
    if 'incremental' in parts:
        i=parts.index('incremental'); crate=parts[i+1].rsplit('-',1)[0]; return 'inc/'+crate+'/'+parts[-1]
    n=re.sub(r'-[0-9a-f]{16}','',parts[-1])
    m=re.match(r'(.+?)\.(.+\.rcgu\.o)$',n)
    if m: n=m[1]+'.'+re.sub(r'^[0-9a-z]+','*',m[2])+'' 
    return n
def crate(rel):
    parts=rel.split(os.sep)
    for d in ('incremental','build'):
        if d in parts[:-1]: return parts[parts.index(d)+1].rsplit('-',1)[0].replace('-','_')
    n=re.sub(r'-[0-9a-f]{16}.*','',parts[-1]).split('.')[0].replace('-','_')
    return n
GROUPS=json.load(open(os.environ['GROUPS'])) if 'GROUPS' in os.environ else None
def group(rel):
    c=crate(rel)
    return GROUPS.get(c) or (GROUPS.get(c[3:]) if c.startswith('lib') else None) or 'third-party'
def main():
    seen=set(); files=[]
    for a in sys.argv[1:]:
        name,t=a.split('=',1)
        for r,_,fs in os.walk(t):
            for f in fs:
                q=os.path.join(r,f)
                try: st=os.lstat(q)
                except OSError: continue
                if os.path.islink(q) or not st.st_size or (st.st_dev,st.st_ino) in seen: continue
                seen.add((st.st_dev,st.st_ino)); files.append((name,os.path.relpath(q,t),q,st.st_size,st.st_mtime))
    order={a.split('=',1)[0]:i for i,a in enumerate(sys.argv[1:])}
    files.sort(key=lambda x:(order[x[0]],x[4]))
    with Pool() as p: H=dict(p.imap_unordered(blocks,[f[2] for f in files],chunksize=64))
    allb=set(); idx=defaultdict(list); byrel={}; F=[]
    res=defaultdict(Counter)
    for name,rel,q,size,mt in files:
        h=H[q]
        if h is None: continue
        kind='incremental' if 'incremental' in rel.split(os.sep) else 'other'
        if GROUPS: kind=('inc ' if kind=='incremental' else '')+group(rel)
        R=res[(name,kind)]; R['files']+=1; R['total']+=size
        # same path as the reference
        g=byrel.get(rel)
        if g: R['same_path']+=sum(B for x,y in zip(h,H[g]) if x==y)
        # best one file with the same stem, seen before
        k=stem(rel); c=Counter()
        for i,x in enumerate(h):
            for fid in idx.get((k,i,x),()): c[fid]+=1
        if c: R['stem']+=min(size,c.most_common(1)[0][1]*B)
        fid=len(F); F.append(q)
        for i,x in enumerate(h):
            l=idx[(k,i,x)]
            l.append(fid)
            if len(l)>12: l.pop(0)
        # any block seen before, any place
        for x in h:
            if x in allb: R['any']+=B
            else: allb.add(x)
        if name==sys.argv[1].split('=',1)[0] or rel not in byrel: byrel.setdefault(rel,q)
        if time.time()-mt>7*86400: R['older_7d']+=size
    print(f"{'folder':10}{'kind':20}{'files':>7}{'MiB':>8}{'same path':>11}{'best by name':>14}{'any block':>11}{'>7 days old':>13}")
    for (n,k),R in res.items():
        M=1<<20; f=lambda x:f"{R[x]//M} ({100*R[x]//max(1,R['total'])}%)"
        print(f"{n:10}{k:20}{R['files']:>7}{R['total']//M:>8}{f('same_path'):>11}{f('stem'):>14}{f('any'):>11}{f('older_7d'):>13}")
if __name__=='__main__': main()
