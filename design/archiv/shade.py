"""Rendert das schattierte App-Icon: python shade.py <Groesse> <Varianten 0,1,2>"""
import sys,subprocess,pathlib,shutil,tempfile
here=pathlib.Path(__file__).parent; chrome=next(p for p in [r"C:\Program Files\Google\Chrome\Application\chrome.exe",r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"] if pathlib.Path(p).exists())
size=int(sys.argv[1])
for v in sys.argv[2].split(','):
    t=pathlib.Path(tempfile.mkdtemp()); f=t/'r.html'
    f.write_text((here/'shade.html').read_text(encoding='utf8').replace('__VAR__',v).replace('__SIZE__',str(size)),encoding='utf8')
    out=here/f"icon-{['glut','porzellan','graphit'][int(v)]}.png"
    subprocess.run([chrome,'--headless=new','--use-angle=d3d11','--enable-unsafe-swiftshader','--hide-scrollbars','--default-background-color=00000000',f'--user-data-dir={t/"p"}',f'--window-size={size},{size}',f'--screenshot={out}',f.as_uri()],capture_output=True,timeout=200)
    print(out.name,out.exists()); shutil.rmtree(t,ignore_errors=True)
