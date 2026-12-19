import re,pathlib,sys
g=lambda n:re.sub('<title>.*?</title>','',pathlib.Path(n+'.svg').read_text(encoding='utf8')).replace('<path','<path fill="currentColor"')
C=[('a-strang','a-strang-klein','A · Strang','Drei Stränge verschmelzen zu einem C:<br>viele Agenten, ein Ergebnis.'),('b-giesslippe',)*2+('B · Gießlippe','Ein Tiegel von oben. Sein Inneres ist ein Tropfen,<br>der die Form zum C öffnet.'),('c-kippen',)*2+('C · Kippen','Ein gekippter Tiegel,<br>der erste Tropfen fällt.')]
t=lambda s,z,bg,fg,k=.64:f'<div style="width:{z}px;height:{z}px;border-radius:{z*.225:.1f}px;background:{bg};color:{fg};display:grid;place-items:center;flex:none"><div style="width:{z*k:.1f}px;height:{z*k:.1f}px">{s}</div></div>'
h='<meta charset=utf8><style>body{margin:0;background:#f5f3f0;font:16px/1.45 Segoe UI,sans-serif;color:#171412;width:1380px}svg{display:block;width:100%}.g{display:grid;grid-template-columns:repeat(3,1fr);padding:40px 24px 34px}.c{display:flex;flex-direction:column;align-items:center;text-align:center}.r{display:flex;gap:18px;align-items:center;margin-top:20px}h2{margin:22px 0 4px;font-size:22px}p{margin:0;color:#5d544e}</style><div class=g>'
for a,s,n,d in C:
    A,S=g(a),g(s)
    h+=f'<div class=c>{t(A,320,"#141110","#F6F0EA")}<h2>{n}</h2><p>{d}</p><div class=r>{t(A,104,"#E8472B","#fff")}{t(A,104,"#fff","#141110")}{t(A,104,"#141110","#FF5A3C")}</div><div class=r>{t(A,64,"#141110","#F6F0EA",.7)}{t(A,32,"#141110","#F6F0EA",.74)}{t(S,16,"#141110","#F6F0EA",.8)}</div></div>'
open(sys.argv[1],'w',encoding='utf8').write(h+'</div>')
