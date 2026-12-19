s=open('render.html',encoding='utf8').read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a[:70]); s=s.replace(a,b)
# Kopf
i=s.index('#if SC==0\nfloat RR'); j=s.index('#elif SC==1\nvec2 map')
s=s[:i]+'''#if SC==0
float RR(float y){return mix(.64,1.07,smoothstep(-1.15,.85,y));}
float drip(vec3 p,float a,float ye,float r){vec3 A=polar(a,.9,1.06),B=polar(a,1.16,.97),C=polar(a,1.15,.80),E=polar(a,RR(.5)+.05,.55),D=polar(a,RR(ye)+.045,ye);
 float d=cap(p,A,B,r,r);d=smin(d,cap(p,B,C,r,r*.85),.05);
 if(ye<.5){d=smin(d,cap(p,C,E,r*.85,r*.72),.06);d=smin(d,cap(p,E,D,r*.72,r*.62),.05);}else d=smin(d,cap(p,C,D,r*.85,r*.75),.05);
 return smin(d,length((p-D)*vec3(1,.8,1))-r*1.12,.09);}
vec2 eyeq(vec3 p){vec2 e=vec2(abs(p.x)-.385,p.y+.10);return rot(-.36)*e;}
float eyed(vec3 p){vec2 e=eyeq(p);float taper=.085-.055*clamp((e.x+.25)/.5,0.,1.)*-1.;return box2(e,vec2(.235,.030+.045*clamp(.5+e.x*1.6,0.,1.)))-.028;}
vec2 map(vec3 p){
 float l=length(p.xz);float b=(max(l-RR(p.y),abs(p.y+.08)-1.02));b=smax(l-RR(p.y),abs(p.y+.08)-1.02,.22)*.85;
 float eye=max(eyed(p),-p.z);b=smax(b,-eye,.06);
 float cx=-.40+.10*sin(p.y*9.)+.05*sin(p.y*23.+1.);float cr=max(abs(p.x-cx)-.022*smoothstep(-1.02,-.25,p.y),max(p.y+.15,-p.z));b=smax(b,-cr,.02);
 float cx2=.52+.07*sin(p.y*11.+2.)+.04*sin(p.y*27.);float cr2=max(abs(p.x-cx2)-.014*smoothstep(.62,.1,p.y),max(max(-p.y+.05,p.y-.62),-p.z));b=smax(b,-cr2,.02);
 float rim=length(max(abs(vec2(l-1.02,p.y-.87))-vec2(.07,.055),0.))-.055;b=smin(b,rim,.05);
 b+=(fb(p*6.)-.5)*.035;
 float inner=max(l-RR(p.y)+.17,abs(p.y+.08)-.85)*.85;
 float g=cone(p-vec3(0,.94,0),.06,.88,.86)-.06;
 g=smin(g,length((p-vec3(0,.84,0))*vec3(1,1.4,1))-.62,.3);
 g=smin(g,spike(p-vec3(0.0,.92,.1),.98,.42),.22);
 g=smin(g,spike(p-vec3(-.42,.92,.12),.70,.32),.2);g=smin(g,spike(p-vec3(.42,.92,.12),.70,.32),.2);
 g=smin(g,spike(p-vec3(-.76,.92,.0),.42,.22),.16);g=smin(g,spike(p-vec3(.76,.92,.0),.42,.22),.16);
 g=smin(g,drip(p,-1.15,.02,.085),.12);g=smin(g,drip(p,-.60,.50,.075),.12);g=smin(g,drip(p,.0,-.12,.095),.12);g=smin(g,drip(p,.50,.60,.065),.12);g=smin(g,drip(p,1.05,.28,.085),.12);
 return U(U(vec2(b*.75,0),vec2(g,1)),vec2(inner,2));}
'''+s[j:]
r(' float gl=0.;vec2 e2=rot(-.30)*vec2(abs(p.x)-.35,p.y+.02);gl=exp(-max(box2(e2,vec2(.215,.052)),0.)*9.)*step(0.,p.z);col+=al*vec3(3.2,.28,.12)*gl*1.5;',
  ' float gl=exp(-max(eyed(p),0.)*11.)*step(0.,p.z);col+=(al+.015)*vec3(7.,.55,.16)*gl*2.2;')
# Magnetkern
i=s.index(' float R0=length(p);'); j=s.index('#else\nfloat oct')
s=s[:i]+''' float g=length(p)-.40;
 for(int i=0;i<26;i++){float fi=float(i)+.5;float ph=acos(1.-2.*fi/26.),th=2.39996*fi+.3;vec3 d=vec3(cos(th)*sin(ph),sin(th)*sin(ph),cos(ph));float y=dot(p,d);if(y<0.)continue;float rd=length(p-d*y);float fl=1.-abs(d.z);float H=.62+.27*fl;float t=clamp((y-.25)/(H-.25),0.,1.);float q=max(rd-(.20*pow(1.-t,1.6)+.008),y-H)*.62;g=smin(g,q,.10);}
 {vec3 d=normalize(vec3(1,0,.02));float y=dot(p,d);float rd=length(p-d*y);float t=clamp((y-.2)/1.28,0.,1.);float q=max(rd-(.30*pow(1.-t,1.7)+.010),max(y-1.48,-y))*.62;g=smin(g,q,.16);}
 return U(vec2(b*.8,0),vec2(g*.9,1));}
'''+s[j:]
# Gussform: Platte ist das Icon
r('d=max(d,-(box2(q-vec2(.75,.0),vec2(.42,.27))));','d=max(d,-max(abs(q.y)-(.13+.50*(q.x-.2)),.2-q.x));')
r('float c=(abs(q.x-.04)*1.55+abs(q.y)*.9)-.22;return min(d,c*.6);','float c=(abs(q.x-.06)*1.5+abs(q.y)*.85)-.27;return min(d,c*.6);')
r(' vec3 q=abs(p)-vec3(.98,.98,.14);float b=length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.)-.2;',' vec2 w=abs(p.xy);float sq=pow(pow(w.x,5.)+pow(w.y,5.),.2)-1.18;float b=smax(sq*.8,abs(p.z)-.33,.16);')
r('vec2 c=abs(p.xy)-.96;b=smin(b,length(vec3(c,p.z-.33))-.075,.03);','vec2 c=abs(p.xy)-.86;b=smin(b,length(vec3(c,p.z-.31))-.085,.03);')
r('vec3(-.22,-1.02,.35),vec3(-.22,-1.30,.30),.06,.10)','vec3(-.22,-1.14,.36),vec3(-.22,-1.36,.31),.055,.085)')
r('vec3(-.22,-.5,.33),vec3(-.22,-1.02,.35),.07,.06)','vec3(-.22,-.5,.33),vec3(-.22,-1.14,.36),.07,.055)')
r('vec3 ro=vec3(-1.35,.8,6.6),ta=vec3(0,-.06,0);float fo=4.35;','vec3 ro=vec3(-.75,.45,7.),ta=vec3(0,-.10,0);float fo=5.0;')
# Kameras
r('vec3 ro=vec3(.0,1.0,7.2),ta=vec3(0,.43,0);float fo=4.35;','vec3 ro=vec3(.55,.75,7.6),ta=vec3(0,.36,0);float fo=4.35;')
r('vec3 ro=vec3(.0,3.7,6.6),ta=vec3(0,.30,0);float fo=4.2;','vec3 ro=vec3(.0,2.5,7.4),ta=vec3(0,.33,0);float fo=4.05;')
r('vec3 ro=vec3(-1.6,1.1,6.6),ta=vec3(0.02,0,0);float fo=4.2;','vec3 ro=vec3(-1.5,1.1,7.2),ta=vec3(0.08,0,0);float fo=4.0;')
# Material
r('mix(vec3(.16,.035,.014),vec3(.62,.19,.045),smoothstep(.28,.72,fi))','mix(vec3(.040,.009,.005),vec3(.235,.050,.013),smoothstep(.28,.70,fi))')
r('vec3(.85,.36,.10),smoothstep(.60,.78,pt)*.6','vec3(.46,.135,.028),smoothstep(.56,.76,pt)*.7')
r('mix(vec3(.10,.085,.08),vec3(.26,.22,.20),pt)','mix(vec3(.016,.013,.013),vec3(.055,.046,.044),pt)')
r('float k=smoothstep(.36,.60,rs+.28*(fi-.5))','float k=smoothstep(.34,.54,rs+.28*(fi-.5))')
r('mix(vec3(.75,.030,.028),vec3(.30,.004,.012),th)','mix(vec3(.50,.006,.010),vec3(.11,.001,.005),th)')
r('col+=env(rf)*(fr+.05)','col+=env(rf)*(fr+.035)')
r('mix(vec3(.085,.032,.027),vec3(.008,.006,.006)','mix(vec3(.030,.0075,.006),vec3(.0022,.0015,.0015)')
open('render.html','w',encoding='utf8').write(s)
