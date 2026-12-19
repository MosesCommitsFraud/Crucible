"""Eigener Schriftzug: Buchstaben als Baender, die sich zum freien Ende in Straenge teilen."""
from geo import *
import pathlib
T=46; X=150; Rm=X/2-T/2; G=8.5
def line(a,b,n=40): return [(lerp(a[0],b[0],j/n),lerp(a[1],b[1],j/n)) for j in range(n+1)]
def join(*s):
    o=list(s[0])
    for k in s[1:]: o+=k[1:]
    return o
def ribbon(c,split,stag,T=T,n=3,side=1,gap=G):
    """c: Mittellinie, beginnt am freien Ende. split: Laenge, ueber die sich die Straenge vereinen. stag: Kuerzung je Strang"""
    L=[0]
    for i in range(1,len(c)): L.append(L[-1]+dist(c[i],c[i-1]))
    nrm=[]
    for i in range(len(c)):
        a=c[max(0,i-1)];b=c[min(len(c)-1,i+1)];d=dist(a,b);nrm.append((side*(b[1]-a[1])/d,-side*(b[0]-a[0])/d))
    def at(s,off):
        i=max(0,min(len(c)-2,next((k for k in range(len(L)-1) if L[k+1]>=s),len(L)-2)));t=(s-L[i])/(L[i+1]-L[i])
        x=lerp(c[i][0],c[i+1][0],t);y=lerp(c[i][1],c[i+1][1],t);nx=lerp(nrm[i][0],nrm[i+1][0],t);ny=lerp(nrm[i][1],nrm[i+1][1],t);m=hypot(nx,ny);return (x+nx/m*off,y+ny/m*off)
    d='';E=L[-1]
    for k in range(n):
        def e(s):
            g=gap*(1-ss((s-split*.12)/(split*.88)))-.5*ss((s-split*.12)/(split*.88)); th=(T-(n-1)*g)/n; top=T/2-k*(th+g); return top,top-th
        N=110; ss_=[lerp(stag[k],E,j/N) for j in range(N+1)]
        o=[at(s,e(s)[0]) for s in ss_];q=[at(s,e(s)[1]) for s in ss_]
        m=((o[0][0]+q[0][0])/2,(o[0][1]+q[0][1])/2);h=dist(o[0],q[0])/2;a0=degrees(atan2(o[0][1]-m[1],o[0][0]-m[0]))
        # Kappe auf der Aussenseite
        t=(o[0][0]-o[2][0],o[0][1]-o[2][1]);mid=P(h,a0+90,m);sg=1 if (mid[0]-m[0])*t[0]+(mid[1]-m[1])*t[1]>0 else -1
        d+=path(o[::-1]+arc(m,h,a0,a0+180*sg,16)+q)
    return d
rr=lambda x,y,w,h,r=0:f'M{x+r} {y}h{w-2*r}a{r} {r} 0 0 1 {r} {r}v{h-2*r}a{r} {r} 0 0 1 {-r} {r}h{-(w-2*r)}a{r} {r} 0 0 1 {-r} {-r}v{-(h-2*r)}a{r} {r} 0 0 1 {r} {-r}Z'
A=66; t2=T/2; c=(X/2,X/2)
def let(ch):
    """Pfade, Breite"""
    if ch=='r': # freies Ende: Bogen rechts
        return [ribbon(join(arc(c,Rm,322,180,70),line((t2,X/2),(t2,X))),190,[0,12,30],side=-1)],128
    if ch=='u': return [ribbon(join(line((t2,0+12),(t2,X/2)),arc(c,Rm,180,0,80),line((X-t2,X/2),(X-t2,0))),178,[-12,4,22][::1],side=-1),rr(X-T,0,T,X)],X
    if ch=='c': return [ribbon(arc(c,Rm,318,44,120),215,[0,16,38],side=-1)+P_c(c,44)],138
    if ch=='i': return [rr(0,0,T,X)],T
    if ch=='b': return [ribbon(join(line((t2,-A+6),(t2,X/2)),arc(c,Rm,180,-180,160)),104,[-6,10,28],side=-1)],X
    if ch=='l': return [ribbon(line((t2,-A+6),(t2,X),120),175,[-6,10,28],side=-1)],T
    if ch=='e': return [ribbon(join(arc(c,Rm,42,360,140),line((X-t2,X/2),(X-t2,X/2+12),4)),128,[0,16,36],side=1),rr(T*.6,X/2-14,X-T*.6-6,26,.01)],X
def P_c(c,a): x,y=P(Rm,a,c); return f'M{x-t2} {y}a{t2} {t2} 0 1 1 {T} 0a{t2} {t2} 0 1 1 {-T} 0Z'
def word(s,sp=13):
    x=0;out=[]
    for ch in s:
        ps,w=let(ch); out.append((ch,x,ps)); x+=w+sp
    return out,x-sp
def mark_d(): return ''.join(flow(ends=[322,297,266]))
def svg(name,fg='#f5f0ec',dot='#ee5233',cmark=True):
    ws,w=word('rucible' if cmark else 'crucible'); k=1.0; s='';x0=0
    if cmark: # Zeichen als C, Grundlinie gleich, Hoehe = Oberlaenge
        k=(X+A)/216; s=f'<g transform="translate({-20*k} {-A-20*k}) scale({k})"><path d="{mark_d()}" fill="{fg}"/></g>'; x0=205*k+10
    for ch,x,ps in ws:
        s+=f'<g transform="translate({x0+x:.2f} 0)">'+''.join(f'<path d="{d}" fill="{fg}"/>' for d in ps)+(f'<circle cx="{t2}" cy="{-34}" r="{t2}" fill="{dot}"/>' if ch=='i' else '')+'</g>'
    open(name,'w',encoding='utf8').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="-10 {-A-10} {x0+w+20:.1f} {X+A+20}">{s}</svg>')
if __name__=='__main__':
    svg('w1.svg'); svg('w2.svg',cmark=False); svg('w3.svg',fg='#121010')
    pathlib.Path('w.html').write_text('<body style="margin:0;background:#161413;padding:40px"><img src="w1.svg" width=1100><br><br><br><img src="w2.svg" width=1000><br><br><div style="background:#f5f0ec;padding:20px"><img src="w3.svg" width=340> &nbsp;<img src="w3.svg" width=160>&nbsp; <img src="w3.svg" width=90></div>',encoding='utf8')
