"""App-Icons aus den Figma-Exporten (1024 px): Ecken transparent, alle Groessen, ICO."""
import re,pathlib,subprocess
import numpy as np
from PIL import Image
T=re.search(r'<path d="([^"]+)" fill=',pathlib.Path('../figma/icon-eisen.svg').read_text(encoding='utf8'))[1]
pathlib.Path('m.html').write_text(f'<body style="margin:0;background:#000"><svg width="1024" height="1024" viewBox="0 0 512 512" style="display:block"><path d="{T}" fill="#fff"/></svg>')
subprocess.run(['sh','../shot.sh','m.html','m.png','1024','1024'],check=True)
a=np.array(Image.open('m.png').convert('L'))/255.
def cut(f):
    c=np.array(Image.open(f).convert('RGB')).astype(float); bg=c[1,1]; al=a[...,None]
    c=np.where(al>.02,(c-(1-al)*bg)/np.maximum(al,.02),0).clip(0,255)
    return Image.fromarray(np.dstack([c,a*255]).round().astype('uint8'),'RGBA')
G,K=cut('../figma/tmp/g.png'),cut('../figma/tmp/k.png')
def small(im,s): # mit vormultipliziertem Alpha verkleinern
    p=np.array(im).astype(float); p[...,:3]*=p[...,3:]/255; q=np.dstack([np.array(Image.fromarray(p[...,i].astype('float32')).resize((s,s),Image.LANCZOS)) for i in range(4)])
    q[...,3]=q[...,3].clip(0,255); q[...,:3]=np.where(q[...,3:]>0,q[...,:3]*255/np.maximum(q[...,3:],1),0); return Image.fromarray(q.clip(0,255).round().astype('uint8'),'RGBA')
S={s:small(K if s<=20 else G,s) if s<1024 else G for s in (16,20,24,32,40,48,64,96,128,256,512,1024)}
for s,i in S.items(): i.save(f'icons/crucible-{s}.png',optimize=True)
w=[16,20,24,32,40,48,64,128,256]; S[256].save('icons/crucible.ico',sizes=[(s,s) for s in w],append_images=[S[s] for s in w])
i=Image.open('icons/crucible.ico'); print(sorted(i.info['sizes']))
pathlib.Path('m.html').unlink(); pathlib.Path('m.png').unlink()
# Vektoren
src=pathlib.Path('../figma/icon-eisen.svg').read_text(encoding='utf8'); F=max(re.findall(r'<path d="([^"]+)"',src.split('id="Form"')[1]),key=len)
W=pathlib.Path('../schmelze/schrift-D.svg').read_text(); D=re.search(r' d="([^"]+)"',W)[1]; vb=re.search(r'viewBox="([^"]+)"',W)[1]
for n,c in (('hell','#f5f0ec'),('dunkel','#121010'),('glut','#ee5233')):
    pathlib.Path(f'schriftzug-{n}.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}"><title>Crucible</title><path fill="{c}" d="{D}"/></svg>')
    pathlib.Path(f'zeichen-{n}.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="117 103 282 298"><title>Crucible</title><path fill="{c}" d="{F}"/></svg>')
