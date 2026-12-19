from icon3 import *
import wort,fit
L=[('Grund',''.join(fit.curve(x) for x in flow()),'#f5f0ec')]
box='<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{v}">{b}</svg>'
P_=lambda n,d,c:f'<path id="{n}" d="{d}" fill="{c}"/>'
b=P_('Straenge',L[0][1],'#f5f0ec')
tg=[(120,270),(112,244),(100,212)]
for i,(fa,ta) in enumerate(tg): b+=P_(f'Zunge{i+1}',fit.curve(tongue(i,fa,ta)),'#c62a1c')
b+=P_('Guss',fit.curve(S0),'#c62a1c')
for n,(c,l) in zip(['Glut','Hitze','Kern'],L4): b+=P_(n,fit.curve(layer(*l)),c)
open('fig-schichten.svg','w').write(box.format(w=256,h=256,v='0 0 256 256',b=b))
fa=flow(ends=[322,297,266])
open('fig-baender.svg','w').write(box.format(w=256,h=256,v='0 0 256 256',b=''.join(P_(n,fit.curve(fa[i]),c) for n,i,c in [('Aussen',0,'#dc2f22'),('Innen',2,'#f27a50'),('Mitte',1,'#f5f0ec')])))
# Wortmarke: rucible + Punkt; C kommt aus dem Zeichen
ws,w=wort.word('rucible');b=''
for k,(ch,x,ps) in enumerate(ws):
    d=''.join(ps)
    if ch=='c': # Kappe enthaelt Boegen
        i=ps[0].rindex('M'); cap=ps[0][i:]; m=re.match(r'M([\d.-]+) ([\d.-]+)a([\d.]+)',cap); cx=float(m[1])+float(m[3]);cy=float(m[2]);r_=float(m[3]); d=ps[0][:i]+path(arc((cx,cy),r_,0,359,90))
    if 'h' in d:
        def rect(m):
            x0,y0,wd,hg=map(float,m.groups()); return path([(x0,y0),(x0+wd,y0),(x0+wd,y0+hg),(x0,y0+hg)])
        d=re.sub(r'M([\d.-]+) ([\d.-]+)h([\d.-]+)a.*?v([\d.-]+)a.*?Z',rect,d)
    d=fit.curve(d); d=re.sub(r'(?<![\d.])(-?[\d.]+) (-?[\d.]+)',lambda m:f'{float(m[1])+x:.2f} {float(m[2])+70:.2f}',d)
    b+=P_(f'{k}{ch}',d,'#f5f0ec')
    if ch=='i': b+=f'<circle id="Punkt" cx="{x+23}" cy="{70-34}" r="23" fill="#ee5233"/>'
open('fig-wort.svg','w').write(box.format(w=f'{w:.0f}',h=224,v=f'0 0 {w:.0f} 224',b=b))
import os
for n in ('schichten','baender','wort'): s=open(f'fig-{n}.svg').read(); print(n,len(s),s.count('C'),'Segmente')
