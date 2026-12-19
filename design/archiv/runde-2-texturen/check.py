from PIL import Image
im=Image.new('RGB',(1060,1060),'#f3efeb')
for i,n in enumerate(['tiegelkopf','eisenblut','magnetkern','gussform-frei']):
    a=Image.open(n+'.png').convert('RGBA'); im.paste(a,(10+(i%2)*525,10+(i//2)*525),a)
im.save('_check.png')
