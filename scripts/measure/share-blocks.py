#!/usr/bin/env python3
# Measurement script: share equal 4 KiB blocks at equal offsets between two target folders (macOS, APFS).
# Do not run it while a build uses either folder. usage: share-blocks.py REF OTHER [--apply]
import os,sys,ctypes
ref,oth=sys.argv[1:3]; links={}; apply='--apply' in sys.argv; B=4096
L=ctypes.CDLL(None,use_errno=True)
def tree(t):
    d={};seen=set()
    for r,_,fs in os.walk(t):
        for f in fs:
            q=os.path.join(r,f); st=os.lstat(q)
            if os.path.islink(q): continue
            links.setdefault(st.st_ino,[]).append(q)
            if st.st_ino in seen: continue
            seen.add(st.st_ino); d[os.path.relpath(q,t)]=q
    return d
A,O=tree(ref),tree(oth); tot=same=nomatch=0; done=0
for k,q in O.items():
    n=os.path.getsize(q); tot+=n
    p=A.get(k)
    if not p or n==0: nomatch+=n; continue
    a=open(p,'rb').read(); b=open(q,'rb').read()
    diff=[i for i in range(0,n,B) if a[i:i+B]!=b[i:i+B]]
    s=n-sum(min(B,n-i) for i in diff); same+=s
    if apply and s>n//4:
        st=os.stat(q); tmp=q+'.blk~'
        if L.clonefile(p.encode(),tmp.encode(),0)!=0: raise OSError(ctypes.get_errno(),tmp)
        os.chmod(tmp,st.st_mode|0o200)
        with open(tmp,'r+b') as w:
            for i in diff: w.seek(i); w.write(b[i:i+B])
            w.truncate(n)
        assert open(tmp,'rb').read()==b
        os.chmod(tmp,st.st_mode); os.utime(tmp,ns=(st.st_atime_ns,st.st_mtime_ns))
        names=links[st.st_ino]; assert len(names)==st.st_nlink,(q,names)
        os.rename(tmp,q)
        for o in names:
            if o!=q: os.link(q,o+'.ln~'); os.rename(o+'.ln~',o)
        done+=s
M=1<<20
print(f"{os.path.basename(os.path.dirname(oth)) or oth}: total {tot//M} MiB, shareable {same//M} ({100*same//max(tot,1)}%), no file with that name {nomatch//M}"+(f", applied {done//M}" if apply else ''))
