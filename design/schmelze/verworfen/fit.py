"""Polylinien -> wenige kubische Beziers (Schneider), Ecken bleiben erhalten."""
import re
from math import *
def bez(b,t): s=1-t; return tuple(s**3*b[0][k]+3*s*s*t*b[1][k]+3*s*t*t*b[2][k]+t**3*b[3][k] for k in(0,1))
def unit(a,b): d=dist(a,b) or 1; return ((b[0]-a[0])/d,(b[1]-a[1])/d)
def gen(p,u,t1,t2):
    c=[[0,0],[0,0]];x=[0,0];a,z=p[0],p[-1]
    for q,t in zip(p,u):
        s=1-t;A=(t1[0]*3*s*s*t,t1[1]*3*s*s*t);B=(t2[0]*3*s*t*t,t2[1]*3*s*t*t)
        c[0][0]+=A[0]**2+A[1]**2;c[0][1]+=A[0]*B[0]+A[1]*B[1];c[1][1]+=B[0]**2+B[1]**2
        m=[q[k]-(a[k]*(s**3+3*s*s*t)+z[k]*(t**3+3*s*t*t)) for k in(0,1)]
        x[0]+=A[0]*m[0]+A[1]*m[1];x[1]+=B[0]*m[0]+B[1]*m[1]
    det=c[0][0]*c[1][1]-c[0][1]**2;L=dist(a,z)
    if abs(det)>1e-12: al=(x[0]*c[1][1]-x[1]*c[0][1])/det;be=(c[0][0]*x[1]-c[0][1]*x[0])/det
    else: al=be=0
    if al<1e-3*L or be<1e-3*L or al>3*L or be>3*L: al=be=L/3
    return (a,(a[0]+t1[0]*al,a[1]+t1[1]*al),(z[0]+t2[0]*be,z[1]+t2[1]*be),z)
def fit(p,t1,t2,e):
    if len(p)==2: L=dist(*p)/3; return [(p[0],(p[0][0]+t1[0]*L,p[0][1]+t1[1]*L),(p[1][0]+t2[0]*L,p[1][1]+t2[1]*L),p[1])]
    u=[0]
    for i in range(1,len(p)): u.append(u[-1]+dist(p[i],p[i-1]))
    u=[v/u[-1] for v in u]
    for _ in range(12):
        b=gen(p,u,t1,t2); er=[dist(bez(b,t),q) for t,q in zip(u,p)]; m=max(range(len(p)),key=lambda i:er[i])
        if er[m]<e: return [b]
        n=[]
        for t,q in zip(u,p):
            d=bez(b,t);d1=[3*((1-t)**2*(b[1][k]-b[0][k])+2*(1-t)*t*(b[2][k]-b[1][k])+t*t*(b[3][k]-b[2][k])) for k in(0,1)]
            d2=[6*((1-t)*(b[2][k]-2*b[1][k]+b[0][k])+t*(b[3][k]-2*b[2][k]+b[1][k])) for k in(0,1)]
            nu=sum((d[k]-q[k])*d1[k] for k in(0,1));de=sum(d1[k]**2+(d[k]-q[k])*d2[k] for k in(0,1));n.append(max(0,min(1,t-nu/de)) if abs(de)>1e-9 else t)
        u=n
    m=max(1,min(len(p)-2,m)); t=unit(p[m+1],p[m-1]); return fit(p[:m+1],t1,t,e)+fit(p[m:],(-t[0],-t[1]),t2,e)
def clean(p,eps=.02):
    o=[p[0]]
    for q in p[1:]:
        if dist(q,o[-1])>eps: o.append(q)
    if dist(o[0],o[-1])<=eps: o.pop()
    return o
def curve(d,e=.06,corner=24):
    """M..L..Z-Pfade umwandeln"""
    out=''
    for sub in re.findall(r'M([^MZ]+)Z?',d):
        p=clean([tuple(map(float,s.split())) for s in sub.split('L')]);n=len(p)
        turn=lambda i:abs((degrees(atan2(p[(i+1)%n][1]-p[i][1],p[(i+1)%n][0]-p[i][0])-atan2(p[i][1]-p[i-1][1],p[i][0]-p[i-1][0]))+180)%360-180)
        # Ecke: starke Drehung, oder Uebergang von langer Gerade
        c=[i for i in range(n) if turn(i)>corner] or [0]
        f=lambda v:f'{v:.2f}'.rstrip('0').rstrip('.')
        out+='M'+f(p[c[0]][0])+' '+f(p[c[0]][1])
        for a,b in zip(c,c[1:]+[c[0]+n]):
            s=[p[i%n] for i in range(a,b+1)]
            dev=max((abs((s[-1][0]-s[0][0])*(q[1]-s[0][1])-(s[-1][1]-s[0][1])*(q[0]-s[0][0]))/(dist(s[0],s[-1]) or 1) for q in s),default=0)
            if dev<.02 and dist(s[0],s[-1])>0: out+='L'+f(s[-1][0])+' '+f(s[-1][1]); continue
            for q in fit(s,unit(s[0],s[1]),unit(s[-1],s[-2]),e): out+='C'+' '.join(f(v) for k in q[1:] for v in k)
        out+='Z'
    return out
