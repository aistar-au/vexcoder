from math import sqrt
def fit(n1,t1,n2,t2):
    b=(t2/n2-t1/n1)/(n2-n1); return t1/n1-b*n1,b
D={'coder repack off':(7700,268.0,15800,824.0,500,8.25),'8B repack on':(8192,240.4,16384,762.9,4096,95.0),'8B repack off':(8192,281.5,16384,728.3,4096,113.2),'20B repack on':(8192,455.9,16384,1031.2,4096,207.0)}
for k,(n1,t1,n2,t2,n3,t3) in D.items():
    a,b=fit(n1,t1,n2,t2); inv=lambda T:(-a+sqrt(a*a+4*b*T))/(2*b)
    print(k,'a %.1f ms b %.2e'%(a*1e3,b*1e3),'check',n3,'%.0f vs %.0f s'%(a*n3+b*n3*n3,t3),'windows 60/120/300 s:',[int(inv(T)) for T in (60,120,300)],'T(32768) %.0f s'%(a*32768+b*32768**2))
print('coder K 96KiB; table; GiB = 13292481120 B file weights 12670.99 MiB')
W0,b0=12671.57,88.02
def need(C,S=1): return W0+S*C*96/1024+b0+C/1024+65
for C in (4096,8192,16384,32768,65536,131072,262144): print(C,'KV GiB %.2f'%(C*96/1024/1024),'need MiB %.0f GiB %.2f GB %.2f'%(need(C),need(C)/1024,need(C)*1048576/1e9))
for total,name in ((16,'16'),(32,'32'),(64,'64'),(128,'128')):
    for res in (2048,4096,'25%'):
        r=total*256 if res=='25%' else res
        for u,A in (('GiB',total*1024),('GB',total*1e9/1048576)):
            C=(A-r-W0-b0-65)*1024/97; print(total,u,'other use',res,'max window',max(0,min(262144,int(C//256*256))),end=' ; ')
    print()
for A in (13674,):
    for m in (0,256,512): print('limit',A,'reserve',m,int((A-m-W0-b0-65)*1024/97//256*256))
