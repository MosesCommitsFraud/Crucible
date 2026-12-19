"""App-Icons als Vektorgrafik: flache Form, feiner Verlauf, duenne Lichtkante."""
import re,pathlib
d=lambda n:re.search(r' d="([^"]+)"',pathlib.Path(n+'.svg').read_text(encoding='utf8')).group(1)
S=lambda *c:''.join(f'<stop offset="{o}" stop-color="{k}"'+(f' stop-opacity="{a}"' if a<1 else '')+'/>' for o,k,a in c)
# Kachel 512, Superellipse
import math
def tile(i=0,n=5.,N=64):
    R=256-i;p=[]
    for k in range(N):
        t=2*math.pi*k/N;c,s=math.cos(t),math.sin(t);p.append((256+R*math.copysign(abs(c)**(2/n),c),256+R*math.copysign(abs(s)**(2/n),s)))
    o=f'M{p[0][0]:.2f} {p[0][1]:.2f}'
    for k in range(N):
        a,b,c,e=p[k-1],p[k],p[(k+1)%N],p[(k+2)%N];o+=f'C{b[0]+(c[0]-a[0])/6:.2f} {b[1]+(c[1]-a[1])/6:.2f} {c[0]-(e[0]-b[0])/6:.2f} {c[1]-(e[1]-b[1])/6:.2f} {c[0]:.2f} {c[1]:.2f}'
    return o+'Z'
def icon(name,bg,glow,mark,vec,hi,sh,border,form='a-strang',k=1.30):
    off=256-128*k; x=off-5.5*k
    svg=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><title>Crucible</title><defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">{S(*bg)}</linearGradient>
<radialGradient id="glow" cx=".5" cy="0" r=".85">{S(*glow)}</radialGradient>
<linearGradient id="m" gradientUnits="userSpaceOnUse" x1="{vec[0]}" y1="{vec[1]}" x2="{vec[2]}" y2="{vec[3]}">{S(*mark)}</linearGradient>
<linearGradient id="b" x1="0" y1="0" x2="0" y2="1">{S(*border)}</linearGradient>
<path id="s" d="{d(form)}"/>
<mask id="e" maskUnits="userSpaceOnUse" x="0" y="0" width="256" height="256"><use href="#s" fill="#fff"/><use href="#s" y="1.5" fill="#000"/></mask>
<filter id="f" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="5"/></filter></defs>
<path d="{tile()}" fill="url(#bg)"/><path d="{tile()}" fill="url(#glow)"/><path d="{tile(1.5)}" fill="none" stroke="url(#b)" stroke-width="3"/>
<g transform="translate({x:.2f} {off:.2f}) scale({k})"><use href="#s" y="5" fill="#000" opacity="{sh}" filter="url(#f)"/><use href="#s" fill="url(#m)"/><rect width="256" height="256" fill="#fff" opacity="{hi}" mask="url(#e)"/></g></svg>'''
    pathlib.Path(f'icon-{name}.svg').write_text(svg,encoding='utf8')
dark=[(0,'#262322',1),(1,'#121010',1)]; dg=[(0,'#fff',.07),(1,'#fff',0)]; db=[(0,'#fff',.16),(1,'#fff',.03)]
icon('eisen',dark,dg,[(0,'#ffffff',1),(1,'#b9b2ad',1)],(60,20,190,236),.55,.45,db)
icon('schmelze',dark,[(0,'#fff',.07),(1,'#fff',0)],[(0,'#f5f0ec',1),(.30,'#ecdcd2',1),(.62,'#f27a50',1),(1,'#dc2f22',1)],(112,84,158,226),.40,.45,db)
icon('glut',[(0,'#ee5233',1),(1,'#c62a1c',1)],[(0,'#fff',.12),(1,'#fff',0)],[(0,'#ffffff',1),(1,'#ffe3d8',1)],(128,20,128,236),.0,.22,[(0,'#fff',.32),(1,'#fff',.05)])
