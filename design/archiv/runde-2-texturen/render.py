import sys,subprocess,pathlib,shutil,tempfile
here=pathlib.Path(__file__).parent; chrome=next(p for p in [r"C:\Program Files\Google\Chrome\Application\chrome.exe",r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"] if pathlib.Path(p).exists())
size=int(sys.argv[1]); tile=sys.argv[2]; names=['tiegelkopf','eisenblut','magnetkern','gussform']
for i in map(int,sys.argv[3].split(',')):
    t=pathlib.Path(tempfile.mkdtemp()); f=t/'r.html'
    f.write_text((here/'render.html').read_text(encoding='utf8').replace('__SCENE__',str(i)).replace('__SIZE__',str(size)).replace('__TILE__',tile),encoding='utf8')
    out=here/f"{names[i]}{'' if tile=='1' else '-frei'}.png"
    subprocess.run([chrome,'--headless=new','--use-angle=d3d11','--enable-unsafe-swiftshader','--hide-scrollbars','--default-background-color=00000000',f'--user-data-dir={t/"p"}',f'--window-size={size},{size}',f'--screenshot={out}','--timeout=120000',f.as_uri()],capture_output=True,timeout=200)
    print(out,out.exists()); shutil.rmtree(t,ignore_errors=True)
