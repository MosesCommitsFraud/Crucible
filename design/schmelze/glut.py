"""Schmelze: Form unveraendert, Farbe laeuft die Straenge entlang (duenn = rot, dick = gluehend)."""
import re,pathlib
from math import *
src=pathlib.Path('../figma/icon-schmelze.svg').read_text(encoding='utf8')
T=re.search(r'<path d="([^"]+)" fill=',src)[1]; TS=re.search(r'<path d="([^"]+)" stroke=',src)[1]
F=max(re.findall(r'<path d="([^"]+)"',src.split('id="Form"')[1]),key=len)
CX,CY=265.75,252.1; h=(CX+74*1.3*cos(radians(32)),CY+74*1.3*sin(radians(32)))
def icon(n,stops,core,glow,heat):
    g=','.join(f'{c} {a+10}deg' for a,c in stops)
    rs=lambda s:''.join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o,c,a in s)
    s=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#262322"/><stop offset="1" stop-color="#121010"/></linearGradient>
<radialGradient id="gl" cx=".5" cy="0" r=".85"><stop stop-color="#fff" stop-opacity=".07"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
<linearGradient id="bo" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".16"/><stop offset="1" stop-color="#fff" stop-opacity=".03"/></linearGradient>
<radialGradient id="ht" gradientUnits="userSpaceOnUse" cx="{h[0]:.1f}" cy="{h[1]:.1f}" r="{heat[1]}"><stop stop-color="#ee5233" stop-opacity="{heat[0]}"/><stop offset=".5" stop-color="#dc2f22" stop-opacity="{heat[0]*.35}"/><stop offset="1" stop-color="#c62a1c" stop-opacity="0"/></radialGradient>
<radialGradient id="co" gradientUnits="userSpaceOnUse" cx="{h[0]+core[2]:.1f}" cy="{h[1]+core[3]:.1f}" r="{core[1]}">{rs(core[0])}</radialGradient>
<clipPath id="tc"><path d="{T}"/></clipPath><clipPath id="fc"><path d="{F}"/></clipPath>
<filter id="sh" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="6" stdDeviation="6" flood-color="#000" flood-opacity=".45"/></filter>
<filter id="bl" x="-60%" y="-60%" width="220%" height="220%"><feGaussianBlur stdDeviation="{glow[1]}"/></filter>
</defs><path d="{T}" fill="url(#bg)"/><path d="{T}" fill="url(#gl)"/><g clip-path="url(#tc)"><rect width="512" height="512" fill="url(#ht)"/>
<g filter="url(#bl)" opacity="{glow[0]}"><path d="{F}" fill="url(#gm)"/></g>
<radialGradient id="gm" gradientUnits="userSpaceOnUse" cx="{h[0]:.1f}" cy="{h[1]:.1f}" r="150"><stop stop-color="#ff7a45"/><stop offset="1" stop-color="#ff7a45" stop-opacity="0"/></radialGradient>
<g filter="url(#sh)"><g clip-path="url(#fc)"><foreignObject width="512" height="512"><div xmlns="http://www.w3.org/1999/xhtml" style="width:512px;height:512px;background:conic-gradient(from 80deg at {CX}px {CY}px,{g})"/></foreignObject><rect width="512" height="512" fill="url(#co)"/></g></g></g>
<path d="{TS}" fill="none" stroke="url(#bo)" stroke-width="3"/></svg>'''
    pathlib.Path(n+'.svg').write_text(s,encoding='utf8')
W=lambda a=1:[(0,'#fffaf3',a),(.45,'#fff1e0',a*.9),(1,'#ffd2a8',0)]
icon('g1',[(8,'#ffb37a'),(45,'#ffa066'),(85,'#f9793f'),(125,'#ee5233'),(180,'#dc2f22'),(250,'#c62a1c'),(325,'#b3211a')],(W(),95,0,0),(.8,16),(.30,230))
icon('g2',[(8,'#fff1e0'),(50,'#ffe0bd'),(85,'#ffb37a'),(120,'#f9793f'),(160,'#ee5233'),(215,'#dc2f22'),(325,'#b3211a')],(W(),70,0,0),(.9,18),(.34,240))
icon('g3',[(8,'#f27a50'),(60,'#ee5233'),(120,'#dc2f22'),(200,'#c62a1c'),(325,'#a81d14')],([(0,'#fffaf3',1),(.38,'#fff1e0',1),(.62,'#ffc08a',.9),(1,'#f27a50',0)],82,-3,-3),(1,18),(.38,240))
n=['g1','g2','g3']
pathlib.Path('t.html').write_text('<body style="margin:0;background:#f4f2ee;display:grid;grid-template-columns:repeat(3,440px);gap:20px;padding:20px;font:16px Segoe UI">'+''.join(f'<div><img src="{x}.svg" width=430><br><img src="{x}.svg" width=64> <img src="{x}.svg" width=32> <img src="{x}.svg" width=16> {x}</div>' for x in n),encoding='utf8')
