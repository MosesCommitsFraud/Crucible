"""Runen-Schriftzuege: nur Senkrechte und Schraegen, jede Form ein Polygon. Hoehe 100."""
import pathlib
def chev(x0,x1,y0,ym,y1,he,a):
    """Winkel mit Spitze bei x1. he: senkrechte Staerke an den Enden, a: waagerechte Staerke an der Spitze"""
    s=1 if x1>x0 else -1
    return [(x0,y0),(x1,ym),(x0,y1),(x0,y1-he),(x1-s*a,ym),(x0,y0+he)]
def bar(p,q,h0,h1): return [(p[0],p[1]-h0/2),(q[0],q[1]-h1/2),(q[0],q[1]+h1/2),(p[0],p[1]+h0/2)]
def stem(x,w,st,sb,y0=0,y1=100,wb=None):
    """Stamm mit schraegen Schnitten oben (st) und unten (sb), unten Breite wb"""
    wb=w if wb is None else wb; return [(x,y0+max(0,st)),(x+w,y0+max(0,-st)),(x+wb,y1-max(0,sb)),(x,y1-max(0,-sb))]
def word(w=20,h=25,a=21,st=8,sb=8,gap=9,W=50,e='stamm',c='spitz',he=None,wb=None,leg=None,voll=False):
    he=he or h; L=[]; leg=leg or h
    S=lambda: stem(0,w,st,sb,wb=wb)
    if c=='spitz': C=[chev(W,0,0,50,100,he,a)]
    else: C=[[(W,0),(0,36),(0,64),(W,100),(W,100-he),(a*.92,58),(a*.92,42),(W,he)]]
    hb=h*.82; m=W+2
    def ST(top,bot):
        """Stamm, dessen Enden genau der anschliessenden Schraege folgen (Steigung top/bot)"""
        return [(0,0 if top is not None else max(0,st)),(w,top*w if top is not None else max(0,-st)),(wb or w,100-(bot*w if bot is not None else sb)),(0,100)]
    R=[ST(28/m,None),chev(0,m,0,28,56,hb,a),bar((w*.55,52),(W+4,100-leg/2),h,leg)]
    sl=(30-h/2)/W
    U=[[(0,max(0,st)),(w,max(0,-st)),(w,70+h/2+sl*w),(0,70+h/2)],bar((0,70),(W,100-h/2),h,h),[(W-w,max(0,st)),(W,max(0,-st)),(W,100),(W-w,100-sl*w)]]
    I=[S()]
    B=[ST(25/(m-3),27/(m+2)),chev(0,m-3,0,25,51,hb,a),chev(0,m+2,46,73,100,hb,a)]
    r=.30
    Lz=[ST(None,r),bar((0,100-h/2),(W-3,100-h/2-r*(W-3)),h,he)]
    if e=='stamm': E=[ST(r,r),bar((0,h/2),(W-2,h/2+r*(W-2)),h,he),chev(0,W-6,50-hb*.5,50,50+hb*.5,hb*.5,W),bar((0,100-h/2),(W-2,100-h/2-r*(W-2)),h,he)]
    else: E=[chev(W-5,0,0,26,52,he*.62,a),chev(W,0,48,74,100,he*.62,a)]
    if voll: # Innenraeume von R und B schliessen
        B=[[(0,0),(m-3,25),(36,49),(m+2,73),(0,100)]]; R+=[[(0,0),(m,28),(0,56)],[(w*.5,44),(31,56-31*28/m),(W+4,100-leg),(W+4,100),(w,60)]]
    x=0;out=[]
    k={'C':(C,W),'R':(R,W+3),'U':(U,W),'I':(I,w),'B':(B,W+3),'L':(Lz,W-3),'E':(E,W-2)}
    adj={'CR':-2,'RU':0,'UC':0,'CI':-2,'IB':0,'BL':0,'LE':-6 if e!='stamm' else -2}
    t='CRUCIBLE'
    for i,ch in enumerate(t):
        ps,wd=k[ch]; out+=[[(px+x,py) for px,py in p] for p in ps]; x+=wd+gap+adj.get(t[i:i+2],0)
    return out,x-gap
def clip(poly,f):
    o=[]
    for i,q in enumerate(poly):
        p=poly[i-1]; a,b=f(p),f(q)
        if (a>=0)!=(b>=0): t=a/(a-b); o.append((p[0]+(q[0]-p[0])*t,p[1]+(q[1]-p[1])*t))
        if b>=0: o.append(q)
    return o
def ori(p): return p if sum(p[i-1][0]*p[i][1]-p[i][0]*p[i-1][1] for i in range(len(p)))>0 else p[::-1]
def save(n,ps,W,H=100,y0=0):
    k=1000/W; d=''.join('M'+'L'.join(f'{x*k:.2f} {(y-y0)*k:.2f}' for x,y in ori(p))+'Z' for p in ps if len(p)>2)
    pathlib.Path(n+'.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="{H*k:.1f}" viewBox="0 0 1000 {H*k:.1f}"><path fill="#f5f0ec" d="{d}"/></svg>')
if __name__=='__main__':
    from scharf import *
    out('schrift-A',nib(nib(raster('CaesarDressing-Regular','CRUCIBLE',462,.03,0,0),16,0),10,90),6,hole=150)
    ps,W=word(w=19,h=23,a=20,W=54); save('schrift-B',ps,W)
    ps,W=word(w=15,h=16,a=24,he=3,wb=4,st=-12,sb=0,gap=11,e='eps',leg=3); save('schrift-C',ps,W)
    ps,W=word(w=24,h=27,a=25,gap=5,W=58,st=6,sb=6,c='kante',voll=True); save('schrift-D',ps,W)
    ps,W=word(w=20,h=24,a=21,e='eps',gap=8,W=55)
    f=lambda p:(58-p[0]*.045)-p[1]; g=1.7; dx=3.5
    up=[clip(p,lambda q:f(q)-g) for p in ps]; lo=[[(x+dx,y) for x,y in clip(p,lambda q:-f(q)-g)] for p in ps]; save('schrift-E',up+lo,W+dx)
    ps,W=word(w=11,h=14,a=12,gap=15,W=46,st=7,sb=7,e='eps'); save('schrift-F',ps,W)
    n='ABCDEF'
    pathlib.Path('f.html').write_text('<body style="margin:0;background:#121010;color:#888;display:grid;grid-template-columns:repeat(2,1fr);gap:26px;padding:26px;font:14px Segoe UI">'+''.join(f'<div>{i}<br><img src="schrift-{i}.svg" width=700> <img src="schrift-{i}.svg" width=110></div>' for i in n))
