"""Aufrechte, kantige Schriftzuege."""
from scharf import *
def warp(b,amp,cell,seed):
    """Kanten leicht versetzen, wie von Hand in Metall geschnitten"""
    rng=np.random.default_rng(seed);H,W=b.shape
    def fld():
        g=(rng.random((H//cell+3,W//cell+3))*255).astype('uint8'); return np.array(Image.fromarray(g).resize(((W//cell+3)*cell,(H//cell+3)*cell),Image.BILINEAR))[:H,:W]/255.-.5
    ys,xs=np.mgrid[0:H,0:W]; X=np.clip(xs+fld()*2*amp,0,W-1).astype(int);Y=np.clip(ys+fld()*2*amp,0,H-1).astype(int); return b[Y,X]
S=420; R=lambda f,t,s=1,ls=0: raster(f,t,int(S*s),ls,0,0)
J={
'1 Anton gehauen':(warp(R('Anton-Regular','CRUCIBLE',1,.012),11,46,3),7),
'2 Caesar Dressing schwer':(nib(nib(R('CaesarDressing-Regular','CRUCIBLE',1.1,.03),16,0),10,90),6),
'3 Pirata One':(R('PirataOne-Regular','Crucible',1.2,.0),3),
'4 Manufacturing Consent':(R('ManufacturingConsent-Regular','Crucible',1.1),2.5),
'5 Stalinist One':(warp(R('StalinistOne-Regular','CRUCIBLE',.8,-.02),6,50,2),6),
'6 Scribble gerade':(nib(R('LovedbytheKing','CRUCIBLE',1.25,.02),54,28),8),
'7 Scribble gerade klein':(nib(R('CoveredByYourGrace','CRuCiBLe',1.15,.03),34,32),8),
'8 Protest Guerrilla':(R('ProtestGuerrilla-Regular','CRUCIBLE',1,.01),5),
'9 New Rocker':(R('NewRocker-Regular','Crucible',1.1,.0),5),
'10 Germania gehauen':(warp(R('GermaniaOne-Regular','Crucible',1.2,.01),8,50,5),7),
'11 Kenia':(R('Kenia-Regular','Crucible',1.2,.0),4),
'12 Blaka':(R('Blaka-Regular','Crucible',1.2,.0),4)}
if __name__=='__main__':
    h=''
    for n,(b,e) in J.items(): k='g'+n.split()[0]; out(k,b,e,hole=150); h+=f'<div>{n}<br><img src="{k}.svg" style="max-width:500px;max-height:150px"> <img src="{k}.svg" width=90></div>'
    pathlib.Path('f.html').write_text('<body style="margin:0;background:#121010;color:#888;display:grid;grid-template-columns:repeat(3,1fr);gap:24px 20px;padding:24px;font:14px Segoe UI">'+h)
