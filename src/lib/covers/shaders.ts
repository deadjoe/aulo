/**
 * The cover drawings: one GLSL fragment shader per style. Every shader draws in a
 * square-ish space where the shorter side spans -0.5..0.5, so the same drawing fills
 * a square cover or a 9:16 / 16:9 video frame without cropping.
 *
 * Uniforms: R resolution, T time in seconds, S the song's seed, E energy and B
 * brightness (0..1, from the audio), P a beat pulse (0..1, video only), V the variant,
 * C0..C4 the palette (deep, mid, light, accent, glow).
 */
export const COMMON = `precision highp float;
uniform vec2 R;uniform float T,S,E,B,P,V;uniform vec3 C0,C1,C2,C3,C4;
// Scene time sped up by k for the calm styles, equal to T at the still cover (T = 12,
// STILL_TIME), so their covers move visibly on the song page and in videos while
// the still picture stays exactly the same.
#define DRIFT(k) (12.+(T-12.)*(k))
float h21(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);vec2 u=f*f*(3.-2.*f);return mix(mix(h21(i),h21(i+vec2(1,0)),u.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),u.x),u.y);}
float fbm(vec2 p){float v=0.,a=.5;mat2 m=mat2(1.6,1.2,-1.2,1.6);for(int i=0;i<5;i++){v+=a*noise(p);p=m*p;a*=.5;}return v;}
`;

export const MAIN = `void main(){vec2 fc=gl_FragCoord.xy;float m=min(R.x,R.y);vec2 p=(fc-.5*R)/m;vec3 col=cover(p);
col+=(h21(fc*.731+fract(T*3.7)*91.)-.5)*.045;col*=1.-.3*dot(p,p);gl_FragColor=vec4(clamp(col,0.,1.),1.);}`;

export const SHADERS: Record<string, string> = {
  aura: `vec3 cover(vec2 p){float t=T*(.04+.16*E);vec2 o=vec2(S*1.7,S*2.3);p*=.75;
vec2 q=vec2(fbm(p+o+t),fbm(p+o+vec2(5.2,1.3)-t));
vec2 r=vec2(fbm(p+2.6*q+vec2(1.7,9.2)+t*1.4),fbm(p+2.6*q+vec2(8.3,2.8)-t*1.1));
float f=fbm(p+2.4*r+o);
vec3 c=mix(C1,C2,smoothstep(.35,.62,f));c=mix(c,C3,smoothstep(.42,.68,r.y)*.8);
c=mix(c,C0,smoothstep(.8,1.2,length(q))*.6);c+=C4*pow(smoothstep(.55,.8,f),2.)*.4;
if(V>.5){c=mix(C0*.8,c,.75);c=mix(c,C4,smoothstep(.025,0.,abs(r.x-.55))*.85);c=mix(c,C3,smoothstep(.015,0.,abs(f-.5))*.5);}
c=mix(vec3(dot(c,vec3(.299,.587,.114))),c,1.12);c=pow(max(c,0.),vec3(1.1))*1.12;return c*(1.+P*.18);}`,
  chrome: `float hh(vec2 p){float t=T*(.05+.2*E);vec2 o=vec2(S*1.3,S*.7);vec2 w=vec2(fbm(p*.8+o+t),fbm(p*.8+o+3.1-t));return fbm(p*.95+w*1.5+o);}
vec3 cover(vec2 p){float e=.006;float h=hh(p);float hx=hh(p+vec2(e,0.))-h;float hy=hh(p+vec2(0.,e))-h;
vec3 n=normalize(vec3(-hx/e,-hy/e,1.0-E*.45));float k=n.y*1.6+n.x*.6+h*1.2;
vec3 env=mix(C0,C2,smoothstep(-.3,.6,n.y));env=mix(env,C3,(.5+.5*sin(k*6.2831+S))*.55);env=mix(env,C1,smoothstep(.6,1.,1.-n.z)*.5);
vec3 L=normalize(vec3(-.5,.6,.8));float sp=pow(max(dot(reflect(-L,n),vec3(0.,0.,1.)),0.),60.);
vec3 c=env+C4*sp*1.2+.12*mix(C3,C4,.5+.5*cos(h*18.));return c*(1.+P*.15);}`,
  horizon: `float ridge(float x,float i){return fbm(vec2(x*(1.5+i*.8)+S*3.+i*17.,i*5.))*(.22-.03*i);}
vec3 cover(vec2 p){float t=DRIFT(20.)*(.02+.05*E);float night=1.-smoothstep(.3,.6,B);float y=p.y;
vec3 c=mix(C2,C0,smoothstep(-.1,.55,y));
vec2 g=floor(p*90.);vec2 gf=fract(p*90.)-.5;c+=step(.985,h21(g+S))*smoothstep(.45,.1,length(gf))*night*smoothstep(0.,.3,y)*.8*(.6+.4*sin(T*2.+h21(g)*30.));
vec2 sp=vec2(mix(-.25,.25,fract(S*.37)),.08+.12*fract(S*.61));float d=length(p-sp);float rs=.09+.05*fract(S*.13);
c=mix(c,C4,smoothstep(rs+.003,rs-.003,d));c+=C4*exp(-d*(5.-P*1.5))*.45;
if(V<.5){for(int k=0;k<5;k++){float i=float(k);float hgt=.02-i*.085+ridge(p.x+t*(i+1.)*.3,i);float a=smoothstep(.002,-.002,y-hgt);
vec3 lc=mix(mix(C1,C2,.55),C0,i/4.);lc=mix(lc,C3*.5,.15*(1.-i/4.));c+=C2*.08*exp(-max(y-hgt,0.)*25.)*(1.-a)*(1.-i/5.);c=mix(c,lc,a);}
float mist=fbm(vec2(p.x*2.+T*.03,p.y*6.)+S);c=mix(c,C2,smoothstep(.55,.9,mist)*.25*smoothstep(.1,-.3,y));}
else if(V<1.5){float hz=-.06;float far=hz+ridge(p.x,3.)*.4;c=mix(c,mix(C1,C0,.45),smoothstep(.002,-.002,y-far)*step(hz,y));
if(y<hz){float dd=hz-y;vec3 w=mix(mix(C1,C2,.3),C0,smoothstep(0.,.45,dd));float wv=sin(dd*160./(dd*4.+.3)+T*1.5+fbm(vec2(p.x*8.,dd*30.))*6.);
float col=exp(-abs(p.x-sp.x)*(9.+dd*18.));w+=C4*col*smoothstep(.2,1.,wv)*.75*(1.+P*.5);w+=C2*.07*smoothstep(.6,1.,wv);c=w;}}
else{float far=.1*h21(vec2(floor((p.x+1.)*14.),S+3.))-.02;c=mix(c,mix(C1,C0,.35),step(y,far));
float n=24.;float xi=floor((p.x+1.)*n);float fx=fract((p.x+1.)*n);float hb=-.08+.24*h21(vec2(xi,S))*h21(vec2(xi,S+1.));
vec2 wq=vec2(fx*4.,y*70.);vec2 wi=floor(wq);float lit=step(.62,h21(wi+xi*13.+S+floor((T-12.)*.25+h21(wi+7.))*3.1))*step(.3,fract(wq.x))*step(.35,fract(wq.y))*step(y,hb-.015)*step(.1,fx)*step(fx,.92);
vec3 bc=C0*1.05+C3*lit*(.7+.3*sin(T*.7+h21(wi)*40.));c=mix(c,bc,step(y,hb)*step(.06,fx));c+=C3*.05*exp(-abs(y-hb)*30.)*step(hb,y);}
return c;}`,
  halo: `vec3 cover(vec2 p){vec2 q=p-vec2((fract(S*.29)-.5)*.12,(fract(S*.47)-.5)*.12);float d=length(q);float a=atan(q.y,q.x);
float t=DRIFT(6.)*(.05+.25*E);float R0=.24+.04*fract(S*.71)+P*.012;float wob=fbm(vec2(cos(a),sin(a))*2.+vec2(S,t))*.03;
float ring=exp(-pow((d-R0-wob)/(.006+.01*E),2.));
vec3 col=mix(C1*.6,C0,smoothstep(0.,.75,length(p+vec2(.2,-.25))));
col+=.025*sin(d*420.)*smoothstep(R0*1.5,R0*1.05,d);
float cor=fbm(vec2(cos(a),sin(a))*4.+vec2(S,d*3.-t*1.5));col+=mix(C3,C2,cor)*cor*cor*exp(-max(d-R0,0.)*(7.-3.*E))*(1.2+P*.5)*step(R0,d);
col=mix(col,C0*.4,smoothstep(R0-.004,R0-.03,d)*.85);
col+=mix(C2,C4,.5+.5*sin(a*2.+t*2.+S))*ring*1.4;
if(V>.5){vec2 q2=q-vec2(.17,-.11);float d2=length(q2);float r2=R0*.55;col=mix(col,C0*.5,smoothstep(r2-.004,r2-.02,d2)*.8);col+=mix(C3,C4,.4)*exp(-pow((d2-r2)/(.005+.008*E),2.))*1.2;}
return col;}`,
  riso: `float ht(vec2 p,float tone,float ang,float fq){float c=cos(ang),s=sin(ang);vec2 u=mat2(c,-s,s,c)*p*fq;vec2 g=fract(u)-.5;float r=sqrt(clamp(tone,0.,1.))*.66;float aa=fq/min(R.x,R.y)*1.2;return smoothstep(r+aa,r-aa,length(g));}
vec3 cover(vec2 p){float t=DRIFT(8.)*(.05+.2*E);float yb=-.5*R.y/min(R.x,R.y);
vec2 sp=vec2((fract(S*.31)-.5)*.3,(fract(S*.53)-.5)*.2+.08);vec2 pa=p+vec2(.004,-.003);
float disc=smoothstep(.282,.278,length(pa-sp));float tA=disc*(.3+.7*smoothstep(.3,-.3,dot(pa-sp,vec2(.707,-.707))));
float inkA=ht(pa,tA,.26+t*.1,58.);float tB;
if(V<.5){float n=floor(5.+E*6.);float xi=floor((p.x+.5)*n);float fx=fract((p.x+.5)*n);
float hg=.12+.45*h21(vec2(xi,S))*(.6+.4*E)+P*.06*h21(vec2(xi+3.,S))+.035*(sin((T-12.)*.9+xi*1.7)-sin(xi*1.7));float bar=step(.12,fx)*step(fx,.82)*step(p.y,yb+hg);
float sd=abs(dot(p-vec2(0.,.1),normalize(vec2(1.,.55))));tB=max(bar*.92,smoothstep(.07,.065,sd)*.45);}
else if(V<1.5){vec2 c2=-sp*.9+vec2(0.,-.08);float rr=length(p-c2);tB=step(.5,fract(rr*(7.+E*5.)-t*2.))*.88*smoothstep(.5,.46,rr)+P*.1*smoothstep(.5,.46,rr);}
else{float z=abs(fract(p.x*3.+S)-.5)*.25;tB=step(.55,fract((p.y+z)*(5.+E*4.)+t))*.9*step(p.y,.02+.05*sin(p.x*3.+S));}
float inkB=ht(p,tB,.78,58.);
vec3 col=C0*1.15+.03;col=mix(col,C2,inkA);col=mix(col,C3,inkB*.92);col=mix(col,C4,inkA*inkB*.5);
return col*(.92+.16*fbm(p*40.))*(1.+P*.1);}`,
  prism: `vec3 bgf(vec2 p){float t=DRIFT(3.)*(.05+.2*E);vec3 c=C0;
for(int k=0;k<4;k++){float i=float(k);vec2 cp=vec2(sin(t*(.6+.2*i)+S+i*2.1),cos(t*(.5+.15*i)+S*1.3+i*1.7))*.32;
float g=exp(-dot(p-cp,p-cp)*(5.+i*2.));vec3 cc=k==0?C2:(k==1?C3:(k==2?C1:C4));c=mix(c,cc,g*.9);}return c;}
vec3 cover(vec2 p){float n=12.+floor(fract(S*.77)*12.);float co=V<.5?p.x:(V<1.5?p.y:length(p)*1.3);
float lx=fract((co+1.)*n)*2.-1.;vec2 dir=V<.5?vec2(1.,0.):(V<1.5?vec2(0.,1.):normalize(p+vec2(1e-4)));
vec2 q=p+dir*lx*(.05+.03*E);vec3 c=vec3(bgf(q+dir*.004).r,bgf(q).g,bgf(q-dir*.004).b);
c+=.10*pow(1.-abs(lx),3.)*C4;c*=.82+.18*(1.-pow(abs(lx),6.));c+=.06*smoothstep(.85,1.,lx);return c*(1.+P*.15);}`,
  ink: `vec3 cover(vec2 p){float t=DRIFT(14.)*(.01+.04*E);vec3 paper=mix(C4,C2,.1);vec3 c=paper*(.94+.06*fbm(p*70.));
vec2 sp=vec2(mix(-.25,.25,fract(S*.41)),.17+.1*fract(S*.77));c=mix(c,C3,smoothstep(.07,.066,length(p-sp))*.9);
vec3 inkc=mix(C0,C1,.25);
for(int k=0;k<4;k++){float i=float(k);float x=p.x*(1.1+i*.45)+S*2.+i*7.+t*(i+1.)*.25;
float hgt=.06-i*.12+(fbm(vec2(x,i*3.))-.45)*(.55-i*.08)+.05*sin(x*1.3);float y=p.y-hgt;
float edge=smoothstep(.006,-.004,y);float dens=edge*(.22+.7*exp(y*(9.-i)))*(.6+.4*fbm(vec2(x*4.,p.y*14.)));
c=mix(c,inkc,clamp(dens*(.55+.13*i),0.,1.));c=mix(c,paper,edge*smoothstep(-.12,-.3,y)*.55);}
float mist=fbm(vec2(p.x*1.5+T*.02,p.y*5.)+S);c=mix(c,paper,smoothstep(.55,.85,mist)*.35);return c;}`,
  aurora: `vec3 cover(vec2 p){float t=DRIFT(6.)*(.05+.2*E);vec3 c=mix(C1*.3,C0,smoothstep(-.3,.5,p.y));
vec2 g=floor(p*80.);vec2 gf=fract(p*80.)-.5;c+=step(.988,h21(g+S))*smoothstep(.45,.1,length(gf))*.7;
for(int k=0;k<3;k++){float i=float(k);float y0=.0+i*.12+.12*sin(p.x*(1.5+i*.7)+S*2.+i+t*.6)+.08*(fbm(vec2(p.x*1.5+S+i,t*.3))-.5);
float dy=p.y-y0;float cur=dy>0.?exp(-dy*(4.+i*2.)):exp(dy*40.);float rays=.5+.5*fbm(vec2(p.x*14.+i*5.+S,t*.8+i));
vec3 cc=mix(C2,C3,clamp(smoothstep(0.,.3,dy)+i*.25,0.,1.));c+=cc*cur*rays*(.95-i*.2)*(1.+P*.4);}
float rg=-.3+.06*fbm(vec2(p.x*3.+S,1.))+.03*sin(p.x*5.+S);c=mix(c,C0*.6,smoothstep(.003,-.003,p.y-rg));return c;}`,
  bokeh: `vec3 cover(vec2 p){float t=DRIFT(2.)*(.02+.08*E);vec3 c=mix(C1*.45,C0,smoothstep(-.4,.5,p.y));
for(int k=0;k<3;k++){float i=float(k);float sc=3.+i*2.5;vec2 q=p*sc+vec2(t*(1.+i)*.6+S*3.+i*11.,S*1.7);vec2 id=floor(q);vec2 f=fract(q)-.5;
float h=h21(id+i*7.3);if(h>.42){vec2 off=vec2(h21(id+1.3),h21(id+2.1))-.5;float r=.16+.24*h21(id+3.7);float d=length(f-off*.45);
float soft=.35-.1*i;float disc=smoothstep(r,r*(1.-soft),d)+.35*smoothstep(r,r*.93,d)*smoothstep(r*.8,r*.93,d);
vec3 cc=h>.85?C4:(h>.62?C3:C2);c+=cc*disc*(.28+.14*i)*(1.+P*.35);}}
if(V>.5){float n=22.;float xi=floor((p.x+1.)*n);float fx=fract((p.x+1.)*n);float hb=-.2+.2*h21(vec2(xi,S))*h21(vec2(xi,S+2.));
vec2 wq=vec2(fx*4.,p.y*70.);vec2 wi=floor(wq);float lit=step(.7,h21(wi+xi*9.+S))*step(.3,fract(wq.x))*step(.35,fract(wq.y))*step(p.y,hb-.015)*step(.12,fx)*step(fx,.9);
c=mix(c,C0*.7+C3*lit*.8,step(p.y,hb)*step(.05,fx));}return c;}`,
  dunes: `vec3 cover(vec2 p){float t=DRIFT(16.)*(.01+.03*E);vec3 c=mix(C4,C2,smoothstep(.5,-.1,p.y));
vec2 sp=vec2(mix(-.3,.3,fract(S*.43)),.15+.12*fract(S*.29));float d=length(p-sp);c=mix(c,C3,smoothstep(.07,.066,d));c+=C3*exp(-d*6.)*(.25+P*.2);
for(int k=0;k<4;k++){float i=float(k);float f=2.+i*1.3;float ph=S*3.+i*2.1+t*(i+1.)*.2;float x=p.x;
float h=.05-i*.12+(.06+.02*i)*(sin(x*f+ph)+.35*sin(x*f*2.3+ph*1.7));float dh=cos(x*f+ph)+.8*cos(x*f*2.3+ph*1.7);
float a=smoothstep(.002,-.002,p.y-h);vec3 lit=mix(C2,C3,.3+.1*i);vec3 sh=mix(C1,C0,.15+i*.15);
vec3 dc=mix(sh,lit,smoothstep(-1.4,1.4,dh));dc*=1.+.04*sin((p.y-h)*160.+x*12.);dc=mix(dc,C4*.9,.35*(1.-i/3.));c=mix(c,dc,a);}return c;}`,
  contour: `float hf(vec2 p){float t=T*(.02+.06*E);return fbm(p*1.4+vec2(S,S*.7)+vec2(t,-t*.6));}
vec3 cover(vec2 p){float h=hf(p);float e=.002;float g=length(vec2(hf(p+vec2(e,0.))-h,hf(p+vec2(0.,e))-h))/e;
float N=14.+8.*E;float v=h*N;float dl=.5-abs(fract(v)-.5);float w=g*N*1.3/min(R.x,R.y)+1e-4;float line=smoothstep(w*1.6,w*.4,dl);
float major=step(abs(mod(floor(v+.5),5.)),.1);vec3 c;
if(V<.5){c=mix(C0,C1,smoothstep(.2,.8,h)*.8);float hl=step(abs(floor(v)-floor(N*.58)),.5);c=mix(c,C3,hl*.5*(1.+P*.6));c=mix(c,mix(C2,C4,major),line*(.75+.25*major));}
else{float lev=clamp(floor(v)/N,0.,1.);c=lev<.4?mix(C0,C1,lev/.4):(lev<.65?mix(C1,C2,(lev-.4)/.25):mix(C2,C4,(lev-.65)/.35));c*=1.+P*.12;c=mix(c,C0,line*.6);}
return c;}`,
  papercut: `float lay(vec2 p,float i){float a=atan(p.y,p.x);float d=length(p);float t=DRIFT(7.)*(.03+.12*E);vec2 ca=vec2(cos(a),sin(a));
float r=.62-i*.1+.03*sin(a*(3.+floor(fract(S*.37)*4.))+S+i*1.3+t*(1.+i*.3))+.04*(fbm(ca*1.5+vec2(i*3.,S))-.5)+P*.008*i;return r-d;}
vec3 cover(vec2 p){p-=vec2((fract(S*.53)-.5)*.15,(fract(S*.71)-.5)*.15);vec3 c=C0;
for(int k=0;k<6;k++){float i=float(k);float m=lay(p,i);float sh=lay(p+vec2(-.012,.016),i);float inside=smoothstep(0.,.003,m);
c*=1.-.45*smoothstep(-.03,0.,sh)*(1.-inside);vec3 lc=i<1.?C1*.7:(i<2.?C1:(i<3.?mix(C1,C2,.5):(i<4.?C2:(i<5.?C3:C4))));
lc*=.9+.1*smoothstep(-.12,.04,m);c=mix(c,lc,inside);}return c*(.96+.04*fbm(p*50.));}`,
};
