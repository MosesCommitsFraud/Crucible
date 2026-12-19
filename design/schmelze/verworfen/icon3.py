from icon2 import *
def conic(id,stops,frm=90):
    """Verlauf entlang der Straenge. stops: (Winkel im Uhrzeigersinn ab 'rechts', Farbe)"""
    return stops
def cband(d,stops,idn,extra=''):
    g=','.join(f'{c} {a+10:.1f}deg' for a,c in stops)
    return f'<clipPath id="{idn}"><path d="{d}"/></clipPath><g {extra}><g clip-path="url(#{idn})"><foreignObject x="0" y="0" width="256" height="256"><div xmlns="http://www.w3.org/1999/xhtml" style="width:256px;height:256px;background:conic-gradient(from 80deg at 128px 128px,{g})"/></foreignObject></g></g>'
f=flow(ends=[322,297,266])
# Stops: Winkel ab A0 (Kopf) bis Spitze
def adern(name,ca,cb,cc,bg=HEAT): icon(name,'',cband(f[0],ca,'ka')+cband(f[2],cc,'kc')+cband(f[1],cb,'kb','filter="url(#s2)"'),bg=bg)
adern('a1-adern',[(32,'#8f1710'),(75,'#c62a1c'),(130,'#ee5233'),(185,'#f9a07a'),(235,'#f5f0ec'),(330,'#f5f0ec')],
 [(32,'#fff1e6'),(70,'#ffd2b5'),(120,'#f9a07a'),(170,'#f7c3a6'),(220,'#f5f0ec'),(330,'#f5f0ec')],
 [(32,'#dc2f22'),(90,'#ee5233'),(140,'#f27a50'),(200,'#f5f0ec'),(330,'#f5f0ec')])
adern('a2-adern-heiss',[(32,'#a81d14'),(110,'#dc2f22'),(220,'#ee5233'),(322,'#f27a50')],
 [(32,'#fff6ee'),(90,'#ffd9c2'),(170,'#f9a07a'),(230,'#f5f0ec'),(330,'#f5f0ec')],
 [(32,'#ee5233'),(120,'#f27a50'),(266,'#ffd2b5')])
# Zungen: Farbe klettert spitz in jedem Strang hoch
def tongue(i,full_a,tip_a,hug=0):
    an=[lerp(78,tip_a,j/80) for j in range(81)]; o=[];q=[]
    for a in an:
        t,b=edges(i,a); s=1-ss((a-full_a)/(tip_a-full_a));
        if hug==0: o.append(P(t+.4,a)); q.append(P(lerp(t,b-.4,s),a))
        else: o.append(P(lerp(b,t+.4,s),a)); q.append(P(b-.4,a))
    return path(o+q[::-1])
sil=''.join(flow()); S0=silhouette()
def schichten(name,lay,tg,bg=HEAT,base='#f5f0ec'):
    b=f'<clipPath id="cl"><path d="{sil}"/></clipPath><g clip-path="url(#cl)">'+p(sil,base)
    b+=p(S0,tg[0][0])+''.join(p(tongue(i,fa,ta),c) for c,L in tg for i,(fa,ta) in enumerate(L))
    b+=''.join(p(layer(*l),c) for c,l in lay)+'</g>'
    icon(name,'',b,bg=bg)
L4=[('#ee5233',(7,150,1.5)),('#f9a07a',(14,118,1.35)),('#fff1e6',(21.5,84,1.2))]
schichten('b1-schichten',L4,[('#c62a1c',[(120,270),(112,244),(100,212)])])
schichten('b2-schichten-lang',L4,[('#c62a1c',[(150,312),(140,287),(130,256)]),('#ee5233',[(88,215),(88,190),(88,165)])])
icon('c1-drei-toene','',p(f[0],'#dc2f22')+p(f[2],'#f27a50')+p(f[1],'#f5f0ec','filter="url(#s2)"'),bg=HEAT)
''' heisser Kern
icon('c2-kern','',cband(f[0],[(32,'#a81d14'),(120,'#dc2f22'),(322,'#ee5233')],'ka')+cband(f[2],[(32,'#ee5233'),(150,'#f27a50'),(266,'#f9a07a')],'kc')+p(f[1],'#f5f0ec','filter="url(#s2)"')+f'<circle cx="{H[0]-3.5:.1f}" cy="{H[1]-7:.1f}" r="8.5" fill="#ee5233"/>',bg=HEAT)
'''
n=sorted(glob.glob('[abc][0-9]-*.svg'))
pathlib.Path('t.html').write_text('<body style="margin:0;background:#f4f2ee;display:grid;grid-template-columns:repeat(3,420px);gap:24px;padding:24px;font:16px Inter,Segoe UI">'+''.join(f'<div><img src="{x}" width=360><br><img src="{x}" width=48> <img src="{x}" width=32> <img src="{x}" width=16> {x}</div>' for x in n),encoding='utf8')
