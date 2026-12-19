"""Geometrie fuer das Strang-Zeichen: Baender in Polarkoordinaten, im Guss weiterlaufend."""
from math import *
C=(128,128)
def P(r,a,c=C): return (c[0]+r*cos(radians(a)),c[1]+r*sin(radians(a)))
def ss(t): t=max(0,min(1,t)); return t*t*(3-2*t)
def lerp(a,b,t): return a+(b-a)*t
def path(pts,close=True): return 'M'+'L'.join(f'{x:.2f} {y:.2f}' for x,y in pts)+('Z' if close else '')
def arc(c,r,a,b,n=24): return [P(r,lerp(a,b,k/n),c) for k in range(n+1)]
R,r,A0=108,40,32
M=(R+r)/2; W=(R-r)/2; H=P(M,A0)
ENDS=[322,299,270]
def edges(i,a,n=3,gap=16,start=48,full=300):
    t=ss((a-A0-start)/(full-A0-start)); g=gap*t; th=((R-r)-(n-1)*g)/n; top=R-i*(th+g)
    return top,top-th
def strand_tip(i,a1,ends=ENDS,**k):
    """Aussen- und Innenkante von a1 bis zur runden Spitze"""
    N=90; an=[lerp(a1,ends[i],j/N) for j in range(N+1)]
    o=[P(edges(i,a,**k)[0],a) for a in an]; q=[P(edges(i,a,**k)[1],a) for a in an]
    m=P(sum(edges(i,ends[i],**k))/2,ends[i]); h=(edges(i,ends[i],**k)[0]-edges(i,ends[i],**k)[1])/2
    return o,arc(m,h,ends[i],ends[i]+180),q
def body():
    """Gesamtform ohne Schlitze: Aussenkante, Kopf, Innenkante"""
    return None
def flow(ends=ENDS,a1=86,eye=1.0,**k):
    """Drei Baender, die im Guss weiterlaufen: aussen umschliesst den Kopf, Mitte wird zum Auge, innen laeuft aus."""
    N=40; an=[lerp(a1,A0,j/N) for j in range(N+1)]
    b1=[P(edges(0,a1)[1],a) for a in an]+[P(lerp(M and edges(0,a1)[1]-M,W,ss(j/60)**.9),lerp(A0,A0-180,j/60),H) for j in range(1,61)]
    b2=[P(lerp(edges(1,a1)[1],r,ss(j/N)),an[j]) for j in range(N+1)]
    out=[P(R,a) for a in an]+arc(H,W,A0,A0-180,60)
    inn=[P(r,a) for a in an]
    res=[]
    for i,(hi,lo) in enumerate([(out,b1),(b1,b2),(b2,inn)]):
        o,c,q=strand_tip(i,a1,ends,**k)
        # Ring: Spitze -> Innenkante zurueck -> durch den Guss -> Aussenkante
        res.append(path(o+c+q[::-1]+lo+hi[::-1]))
    return res
def silhouette(a1=86):
    return path([P(R,a1)]+[P(R,lerp(a1,A0,j/30)) for j in range(31)]+arc(H,W,A0,A0-180,60)+[P(r,lerp(A0,a1,j/30)) for j in range(31)])
def layer(inset,tail,power=1.0):
    """Isotherme: Guss nach innen versetzt, laeuft nach hinten spitz aus (tail = Winkel der Spitze)"""
    w=W-inset;N=70;an=[lerp(A0,tail,j/N) for j in range(N+1)]
    f=lambda a:w*(1-((a-A0)/(tail-A0))**power) if a<tail else 0
    return path([P(M+f(a),a) for a in an]+[P(M-f(a),a) for a in an][::-1]+arc(H,w,A0+180,A0,60)[::1]) if False else path([P(M+f(a),a) for a in an]+[P(M-f(a),a) for a in an][::-1]+arc(H,w,A0-180,A0,60))
