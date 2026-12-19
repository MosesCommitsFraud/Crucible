from geo import *
import pathlib,re
src=pathlib.Path('../figma/icon-schmelze.svg').read_text(encoding='utf8')
T=re.search(r'<path d="([^"]+)" fill=',src)[1]; TS=re.search(r'<path d="([^"]+)" stroke=',src)[1]
def lg(id,v,stops): return f'<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{v[0]}" y1="{v[1]}" x2="{v[2]}" y2="{v[3]}">'+''.join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a[0] if a else 1}"/>' for o,c,*a in stops)+'</linearGradient>'
def icon(name,defs,body,bg='',k=1.5,dx=7.5,dy=-3):
    s=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#262322"/><stop offset="1" stop-color="#121010"/></linearGradient>
<radialGradient id="gl" cx=".5" cy="0" r=".85"><stop stop-color="#fff" stop-opacity=".07"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
<linearGradient id="bo" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".16"/><stop offset="1" stop-color="#fff" stop-opacity=".03"/></linearGradient>
<radialGradient id="heat" gradientUnits="userSpaceOnUse" cx="195" cy="180" r="130"><stop stop-color="#dc2f22" stop-opacity=".34"/><stop offset="1" stop-color="#dc2f22" stop-opacity="0"/></radialGradient>
<clipPath id="tc"><path d="{T}"/></clipPath>
<filter id="sh" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="4" stdDeviation="4" flood-color="#000" flood-opacity=".45"/></filter>
<filter id="s2" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="1.5" stdDeviation="2.5" flood-color="#3a0500" flood-opacity=".45"/></filter>
{defs}</defs><path d="{T}" fill="url(#bg)"/><path d="{T}" fill="url(#gl)"/>
<g clip-path="url(#tc)"><g transform="translate({256-128*k+dx*k} {256-128*k+dy*k}) scale({k})">{bg}<g filter="url(#sh)">{body}</g></g></g>
<path d="{TS}" fill="none" stroke="url(#bo)" stroke-width="3"/></svg>'''
    pathlib.Path(f'{name}.svg').write_text(s,encoding='utf8')
f=flow()
HEAT='<rect x="-100" y="-100" width="500" height="500" fill="url(#heat)"/>'
p=lambda d,fill,x='':f'<path d="{d}" fill="{fill}" {x}/>'
# 1 Adern: jeder Strang eigene Temperatur, laeuft im Guss weiter
v=(96,70,170,215)
icon('1-adern',lg('a',(70,60,190,225),[(0,'#f5f0ec'),(.35,'#f27a50'),(.7,'#dc2f22'),(1,'#a81d14')])+lg('b',(90,60,200,170),[(0,'#f5f0ec'),(.5,'#ffd9c2'),(1,'#f9a07a')])+lg('c',(110,80,150,175),[(0,'#f5f0ec'),(.5,'#f27a50'),(1,'#dc2f22')]),
 p(f[0],'url(#a)')+p(f[2],'url(#c)')+p(f[1],'url(#b)','filter="url(#s2)"'))
# 2 Flach: drei Farben ohne Verlauf
icon('2-drei-toene','',p(f[0],'#dc2f22')+p(f[2],'#f27a50')+p(f[1],'#f5f0ec'))
# 3 Isothermen
g=edges
slit=''.join(flow())
icon('3-schichten',lg('a',(128,20,128,190),[(0,'#f5f0ec'),(.55,'#ecdcd2'),(1,'#c62a1c')])+f'<clipPath id="cl"><path d="{slit}" clip-rule="nonzero"/></clipPath>',
 f'<g clip-path="url(#cl)">'+p(slit,'#f5f0ec')+p(layer(-3,225,1.6),'#b9b2ad')+p(layer(0,205,1.5),'#c62a1c')+p(layer(7,172,1.4),'#ee5233')+p(layer(15,138,1.3),'#f9a07a')+p(layer(23,98,1.2),'#fff1e6')+'</g>')
# 4 Funken: Spitzen loesen sich in Tropfen auf
def sparks():
    o=''
    for i,(ds) in enumerate([[(335,.86),(347,.62),(357,.4)],[(313,.8),(326,.5)],[(287,.72),(301,.42)]]):
        top,bot=edges(i,ENDS[i]); m=(top+bot)/2;h=(top-bot)/2
        for a,s in ds: x,y=P(m,a); o+=f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{h*s:.2f}" fill="COL{i}"/>'
    return o
E2=[300,282,256]; f2=flow(ends=E2)
def sp(cols):
    o=''
    for i,ds in enumerate([[(E2[0]+14,.86),(E2[0]+27,.66),(E2[0]+38,.44)],[(E2[1]+17,.8),(E2[1]+32,.5)],[(E2[2]+23,.72),(E2[2]+42,.42)]]):
        top,bot=edges(i,E2[i]); m=(top+bot)/2;h=(top-bot)/2
        for a,s in ds: x,y=P(m,a); o+=f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{h*s:.2f}" fill="{cols[i]}"/>'
    return o
icon('4-funken',lg('a',(70,60,190,225),[(0,'#f5f0ec'),(.35,'#f27a50'),(.7,'#dc2f22'),(1,'#a81d14')])+lg('b',(90,60,200,170),[(0,'#f5f0ec'),(.5,'#ffd9c2'),(1,'#f9a07a')])+lg('c',(110,80,150,175),[(0,'#f5f0ec'),(.5,'#f27a50'),(1,'#dc2f22')]),
 p(f2[0],'url(#a)')+p(f2[2],'url(#c)')+p(f2[1],'url(#b)','filter="url(#s2)"')+sp(['#f27a50','#f5f0ec','#dc2f22']),bg=HEAT)
# 5 Umgekehrt: Glut in den Straengen, Guss hell
icon('5-weissglut',lg('a',(60,60,200,190),[(0,'#a81d14'),(.5,'#dc2f22'),(1,'#f27a50')])+lg('b',(90,60,215,160),[(0,'#dc2f22'),(.45,'#f27a50'),(.8,'#ffd9c2'),(1,'#fff6ee')])+lg('c',(120,60,130,170),[(0,'#f27a50'),(1,'#ee5233')]),
 p(f[0],'url(#a)')+p(f[2],'url(#c)')+p(f[1],'url(#b)','filter="url(#s2)"'),bg=HEAT)
# 6 jede Bahn eigene Farbe + Glut auf Kachel
icon('6-farbbahnen',lg('a',(60,60,200,200),[(0,'#ee5233'),(1,'#b3211a')])+lg('b',(90,60,215,160),[(0,'#f5f0ec'),(1,'#f5f0ec')])+lg('c',(120,60,130,170),[(0,'#f9a07a'),(1,'#f27a50')]),
 p(f[0],'url(#a)')+p(f[2],'url(#c)')+p(f[1],'url(#b)','filter="url(#s2)"'),bg=HEAT)
import glob
n=sorted(glob.glob('[0-9]-*.svg'))
pathlib.Path('t.html').write_text('<body style="margin:0;background:#f4f2ee;display:grid;grid-template-columns:repeat(3,420px);gap:24px;padding:24px;font:16px Inter,Segoe UI">'+''.join(f'<div><img src="{x}" width=360><br><img src="{x}" width=48> <img src="{x}" width=32> <img src="{x}" width=16> {x}</div>' for x in n),encoding='utf8')
