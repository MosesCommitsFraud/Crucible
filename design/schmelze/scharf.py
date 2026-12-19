"""Scharfkantige Schriftzuege: Handschrift mit Klingenfeder nachgezogen und zu harten Kanten vereinfacht.
Fonts (Open Font License bzw. Apache) in fonts/."""
import numpy as np, pathlib, random
from math import *
from PIL import Image, ImageDraw, ImageFont
def raster(font,txt,size,ls,skew,rot,shift=None):
    f=ImageFont.truetype(f'fonts/{font}.ttf',size); x=300; W=int(size*len(txt)*1.1)+900;H=size*3
    im=Image.new('L',(W,H));
    for i,ch in enumerate(txt):
        g=Image.new('L',(W,H)); ImageDraw.Draw(g).text((x,size*.8+(shift[i]*size if shift else 0)),ch,font=f,fill=255); im=Image.fromarray(np.maximum(np.array(im),np.array(g))); x+=f.getlength(ch)+ls*size
    k=tan(radians(skew));c,s=cos(radians(-rot)),sin(radians(-rot)); cx,cy=W/2,H/2
    # Rueckwaertsabbildung: erst drehen, dann scheren
    A=np.array([[1,-k],[0,1]])@np.array([[c,-s],[s,c]]); A=np.linalg.inv(np.array([[cos(radians(rot)),sin(radians(rot))],[-sin(radians(rot)),cos(radians(rot))]])@np.array([[1,-k],[0,1]]))
    o=np.array([cx,cy])-A@np.array([cx,cy])
    return np.array(im.transform((W,H),Image.AFFINE,(A[0,0],A[0,1],o[0],A[1,0],A[1,1],o[1]),Image.BICUBIC))>127
def sh(b,dx,dy):
    o=np.zeros_like(b);H,W=b.shape
    o[max(0,dy):H+min(0,dy),max(0,dx):W+min(0,dx)]=b[max(0,-dy):H+min(0,-dy),max(0,-dx):W+min(0,-dx)]; return o
def nib(b,L,ang):
    """Minkowski-Summe mit schraeger Klinge der Laenge L"""
    o=b.copy()
    for t in np.arange(-L/2,L/2+1,1.5): o|=sh(b,int(round(t*cos(radians(ang)))),int(round(-t*sin(radians(ang)))))
    return o
def trace(b):
    b=np.pad(b,1); nx={}
    H,W=b.shape;
    def add(p,q): nx.setdefault(p,[]).append(q)
    for y,x in zip(*np.where(b&~sh(b,0,1))): add((x,y),(x+1,y))
    for y,x in zip(*np.where(b&~sh(b,0,-1))): add((x+1,y+1),(x,y+1))
    for y,x in zip(*np.where(b&~sh(b,1,0))): add((x,y+1),(x,y))
    for y,x in zip(*np.where(b&~sh(b,-1,0))): add((x+1,y),(x+1,y+1))
    L=[]
    while nx:
        s=p=next(iter(nx)); l=[]; d=None
        while True:
            l.append((int(p[0]),int(p[1]))); c=nx[p]; q=c.pop()
            if not c: del nx[p]
            p=q
            if p==s: break
        L.append(l)
    return L
def dp(p,e):
    p=np.array(p,float); n=len(p); i0=int(np.argmin(p[:,0]+p[:,1])); p=np.roll(p,-i0,0); far=int(np.argmax(((p-p[0])**2).sum(1)))
    def rec(a,b,keep):
        st=[(a,b)]
        while st:
            a,b=st.pop()
            if b-a<2: continue
            q=P_[a+1:b];d=P_[b%n]-P_[a];l=hypot(*d) or 1;h=abs(d[0]*(q[:,1]-P_[a][1])-d[1]*(q[:,0]-P_[a][0]))/l;m=int(h.argmax())
            if h[m]>e: k=a+1+m; keep.add(k); st+=[(a,k),(k,b)]
    P_=np.vstack([p,p[:1]]); keep={0,far}; rec(0,far,keep); rec(far,n,keep); return P_[sorted(keep)]
area=lambda p:abs(sum(p[i-1][0]*p[i][1]-p[i][0]*p[i-1][1] for i in range(len(p))))/2
def out(name,b,e,hole=900,w=1000):
    L=[dp(l,e) for l in trace(b)]; L=[l for l in L if len(l)>2 and area(l)>hole]
    a=np.vstack(L);x0,y0=a.min(0);x1,y1=a.max(0);k=w/(x1-x0)
    d=''.join('M'+'L'.join(f'{(x-x0)*k:.1f} {(y-y0)*k:.1f}' for x,y in l)+'Z' for l in L)
    pathlib.Path(name+'.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{(y1-y0)*k:.0f}" viewBox="0 0 {w} {(y1-y0)*k:.1f}"><path fill-rule="evenodd" fill="#f5f0ec" d="{d}"/></svg>'); print(name,sum(map(len,L)),'Punkte')
def blood(txt,size,seed,n=5,amp=.03,ls=.012):
    """Anton, jeder Buchstabe in wenige schraege Scherben gebrochen"""
    f=ImageFont.truetype('fonts/Anton-Regular.ttf',size); r=random.Random(seed); H=size*2; W=int(size*len(txt)*.6)+400; ys,xs=np.mgrid[0:H,0:W]; o=np.zeros((H,W),bool); x=150; top=int(size*.42); hh=int(size*.9)
    for ch in txt:
        g=Image.new('L',(W,H)); ImageDraw.Draw(g).text((x,size*.2),ch,font=f,fill=255); b=np.array(g)>127
        cuts=sorted(r.uniform(top,top+hh) for _ in range(n-1)); sl=r.choice([-1,1])*tan(radians(r.uniform(12,26))); t=ys+(xs-x)*sl
        e=[-1e9]+cuts+[1e9]; d=r.choice([-1,1])
        for a,c in zip(e,e[1:]): o|=sh(b,int(d*r.uniform(.3,1)*amp*size),0)&(t>=a)&(t<c); d=-d
        x+=f.getlength(ch)+ls*size
    return o
if __name__=='__main__':
    S=420
    out('A',nib(raster('LovedbytheKing','CRUCIBLE',int(S*1.2),.012,16,7),54,22),8)
    out('B',nib(raster('NothingYouCouldDo','CRuCiBLe',S,-.07,12,7),56,40),6)
    out('C',nib(raster('SedgwickAveDisplay-Regular','CRuCiBLe',int(S*1.1),-.015,12,7),14,40),8)
    out('D',blood('CRUCIBLE',S,11),4,hole=200)
    out('D2',blood('CRUCIBLE',S,5,n=4,amp=.04),4,hole=200)
    out('D3',blood('CRUCIBLE',S,23,n=3,amp=.045),4,hole=200)
    n=['A','B','C','D','D2','D3']
    pathlib.Path('f.html').write_text('<body style="margin:0;background:#121010;color:#888;display:grid;grid-template-columns:repeat(3,1fr);gap:30px 50px;padding:30px;font:14px Segoe UI">'+''.join(f'<div>{i}<br><img src="{i}.svg" width=520><br><br><img src="{i}.svg" width=120> &nbsp; <img src="{i}.svg" width=70></div>' for i in n))
