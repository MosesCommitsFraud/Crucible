import math
f=lambda v:f"{v:.2f}".rstrip('0').rstrip('.')
def P(r,a,c=(128,128)): return (c[0]+r*math.cos(math.radians(a)),c[1]+r*math.sin(math.radians(a)))
def smooth(pts,pre=None,post=None):
    """Catmull-Rom -> Bezier, offene Folge"""
    o=''
    for i in range(len(pts)-1):
        p0=pts[i-1] if i else (pre or pts[0]);p1=pts[i];p2=pts[i+1];p3=pts[i+2] if i+2<len(pts) else (post or pts[-1])
        c1=(p1[0]+(p2[0]-p0[0])/6,p1[1]+(p2[1]-p0[1])/6);c2=(p2[0]-(p3[0]-p1[0])/6,p2[1]-(p3[1]-p1[1])/6)
        o+='C'+' '.join(f(v) for q in(c1,c2,p2) for v in q)
    return o
def strands(R,r,n,gap,a0,ends,start=20,full=None):
    """Band ab a0 (unteres Ende, verschmolzen) im Uhrzeigersinn ueber unten und links nach oben"""
    out='';B=R-r;full=full or max(ends)
    for i in range(n):
        def edge(side,a):
            t=max(0,min(1,(a-a0-start)/(full-a0-start)));t=t*t*(3-2*t)
            g=gap*t-.6*(1-t); th=(B-(n-1)*g)/n; top=R-i*(th+g); return top if side==0 else top-th
        N=26; an=[a0+(ends[i]-a0)*k/N for k in range(N+1)]
        o=[P(edge(0,x),x) for x in an]; q=[P(edge(1,x),x) for x in an][::-1]
        st=(ends[i]-a0)/N; ph=lambda sd,x:P(edge(sd,x),x)
        th=edge(0,an[-1])-edge(1,an[-1])
        out+='M'+' '.join(f(v) for v in o[0])+smooth(o,ph(0,a0-st),ph(0,ends[i]+st))+f'A{f(th/2)} {f(th/2)} 0 0 1 {f(q[0][0])} {f(q[0][1])}'+smooth(q,ph(1,ends[i]+st),ph(1,a0-st))+'Z'
    return out
def save(n,t,d): open(n+'.svg','w',encoding='utf-8').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><title>{t}</title><path fill-rule="nonzero" d="{d}"/></svg>')
def cap(R,r,a0):
    m=(R+r)/2;h=(R-r)/2;x,y=P(m,a0);return f'M{f(x-h)} {f(y)}a{f(h)} {f(h)} 0 1 1 {f(2*h)} 0a{f(h)} {f(h)} 0 1 1 {f(-2*h)} 0Z'
def drop(rot,rb,D,R=106,off=(0,0)):
    cx,cy=128+off[0],128+off[1]; ap=(cx+D*math.cos(math.radians(rot)),cy+D*math.sin(math.radians(rot))); h=math.degrees(math.acos(rb/D)); t1=P(rb,rot-h,(cx,cy));t2=P(rb,rot+h,(cx,cy))
    def hit(t):
        dx,dy=ap[0]-t[0],ap[1]-t[1];fx,fy=t[0]-128,t[1]-128;a=dx*dx+dy*dy;b=2*(fx*dx+fy*dy);c=fx*fx+fy*fy-R*R;s=(-b+math.sqrt(b*b-4*a*c))/(2*a);return(t[0]+s*dx,t[1]+s*dy)
    h1,h2=hit(t1),hit(t2);q=lambda p:f(p[0])+' '+f(p[1])
    return f'M{q(h1)}A{R} {R} 0 1 0 {q(h2)}L{q(t2)}A{rb} {rb} 0 1 1 {q(t1)}Z'
def half(rot,R,c,dot,dr):
    a=P(R,rot,c);b=P(R,rot+180,c);q=lambda p:f(p[0])+' '+f(p[1])
    return f'M{q(a)}A{R} {R} 0 0 1 {q(b)}ZM{f(dot[0]-dr)} {f(dot[1])}a{dr} {dr} 0 1 0 {2*dr} 0a{dr} {dr} 0 1 0 {-2*dr} 0Z'

def cdrop(rb,D,R=106,off=-8,lip=7):
    """Scheibe mit liegendem Tropfen, Lippen mit Radius lip gerundet"""
    cx=128+off; al=math.asin(rb/D); ax=cx+D
    # obere Tropfenkante: Gerade durch Spitze (ax,128) mit Winkel al; Lippe: Kreis innen tangential an Gerade und Scheibe
    # Mittelpunkt M: Abstand lip zur Geraden (oberhalb) und R-lip zum Mittelpunkt
    ux,uy=-math.cos(al),-math.sin(al); nx,ny=math.sin(al),-math.cos(al) # Normale nach oben
    px,py=ax+nx*lip-128,ny*lip
    b=2*(px*ux+py*uy);c=px*px+py*py-(R-lip)**2;s=(-b-math.sqrt(b*b-4*c))/2
    mx,my=px+s*ux,py+s*uy; k=R/(R-lip); e=(128+mx*k,128+my*k); g=(128+mx-nx*lip,128+my-ny*lip); t=(cx+rb*math.sin(al),128-rb*math.cos(al))
    q=lambda p:f(p[0])+' '+f(p[1]); m=lambda p:(p[0],256-p[1])
    return f'M{q(e)}A{R} {R} 0 1 0 {q(m(e))}A{lip} {lip} 0 0 0 {q(m(g))}L{q(m(t))}A{rb} {rb} 0 1 1 {q(t)}L{q(g)}A{lip} {lip} 0 0 0 {q(e)}Z'
# --- Auswahl ---
save('a-strang','Crucible',strands(108,40,3,16,32,[322,299,270],start=48,full=300)+cap(108,40,32))
save('a-strang-klein','Crucible',strands(110,42,2,22,30,[322,284],start=50,full=284)+cap(110,42,30))
save('b-giesslippe','Crucible',cdrop(46,168))
save('c-kippen','Crucible',half(40,104,(120,104),(211,221),24))
