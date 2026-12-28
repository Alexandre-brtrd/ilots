//@commun
// modulo toujours positif, calculé en flottants : exact ici, et sans surprise d'une carte graphique à l'autre
int im(int a,int b){return a-b*int(floor((float(a)+.5)/float(b)));}
float gmod(float a,float b){return a-b*floor((a+.01)/b);}
static const float D=8.; static const float TAU=6.2831853;
uint3 pcg(uint3 v){v=v*1664525u+1013904223u;v.x+=v.y*v.z;v.y+=v.z*v.x;v.z+=v.x*v.y;v=v^(v>>16u);v.x+=v.y*v.z;v.y+=v.z*v.x;v.z+=v.x*v.y;return v;}
float3 h3(int3 p){return ((float3)(pcg(((uint3)(p+4096)))))/4294967295.;}
float g(int3 c,float3 f){float3 r=h3(c)*2.-1.;return dot(r,f);}

float n3(float3 p,int pz){int3 i=((int3)(floor(p)));float3 f=frac(p);float3 u=f*f*f*(f*(f*6.-15.)+10.);
 int a=im(i.z,pz),b=im(a+1,pz);
 float x0=lerp(lerp(g(int3(i.xy,a),f),g(int3(i.xy+int2(1,0),a),f-float3(1,0,0)),u.x),lerp(g(int3(i.xy+int2(0,1),a),f-float3(0,1,0)),g(int3(i.xy+int2(1,1),a),f-float3(1,1,0)),u.x),u.y);
 float x1=lerp(lerp(g(int3(i.xy,b),f-float3(0,0,1)),g(int3(i.xy+int2(1,0),b),f-float3(1,0,1)),u.x),lerp(g(int3(i.xy+int2(0,1),b),f-float3(0,1,1)),g(int3(i.xy+int2(1,1),b),f-float3(1,1,1)),u.x),u.y);
 return lerp(x0,x1,u.z)*1.5;}
float nt(float2 p,int rate,int seed){return n3(float3(p+float(seed)*17.3,uT/D*float(rate)),int(uN)*rate);}
float n1(float x,int k){return n3(float3(x,.37+float(k)*7.1,.5),64);}

float lace(float2 p,int k){int2 i=((int2)(floor(p)));float2 f=frac(p);float a=9.,b=9.;
 [loop] for(int y=-1;y<=1;y++)[loop] for(int x=-1;x<=1;x++){float3 h=h3(int3(i+int2(x,y),k+77));
  float2 r=float2(x,y)+.5+.42*sin(TAU*(h.xy+uT/D*(2./3.)*float2(h.z>.5?1.:-1.,h.x>.5?1.:-1.)))-f;float d=length(r);
  if(d<a){b=a;a=d;}else if(d<b)b=d;}
 return b-a;}
float ease(float x){x=clamp(x,0.,1.);return x*x*(3.-2.*x);}
float reach(float l,int k){float3 h=h3(int3(k,5,9));return .03+.17*h.x+.17*n1(l*1.7,k)+.07*n1(l*4.6,k+40)+.040*n1(l*10.,k+80)+.022*n1(l*23.,k+90);}
float front(float l,float a,float R){
 float A=lerp(-1.05,-.24,clamp(a/.5,0.,1.));
 float w=.05*(1.-smoothstep(.45,.8,a));
 float u=clamp((a-.5)/.36,0.,1.);u=1.-(1.-u)*(1.-u);
 float f=lerp(A,R,u);
 return lerp(f,-.27,ease((a-.86)/.86));}
static float2 cell,p;
float2 pc(){cell=floor(ici);return (cell+.5)/uGrid*float2(uAspect,1.);}
float fb(float2 q,int r,int s){return nt(q,r,s)*.6+nt(q*2.13+3.,r,s+1)*.3+nt(q*4.4+7.,r*2,s+2)*.16;}
float st(float2 q){return n3(float3(q,.5),64);}
float ramp(float l){return floor(clamp(l,0.,.999)*12.);}
float loopT(float perD){return uT/D*perD;}


float2 part(float sc,int2 v,int seed,float dens,float sway,float len){
 float2 off=((float2)(v))*uT/D;int2 M=max(abs(v)*int(uN),((int2)(1)))*int2(v.x==0?997:1,v.y==0?997:1);
 float2 g=p*sc-off;int2 b=((int2)(floor(g)));
 [loop] for(int y=-1;y<=1;y++)[loop] for(int x=-1;x<=1;x++){int2 i=b+int2(x,y);
  float3 h=h3(int3(im(i.x,M.x),im(i.y,M.y),seed));if(h.z>dens)continue;
  float2 c=((float2)(i))+.15+.7*h.xy;float k=1.+floor(h.y*3.);c.x+=sway*sin(TAU*(h.x+uT/D*k));
  float2 pc=floor((c+off)/sc/float2(uAspect,1.)*uGrid);
  float dy=cell.y-pc.y;
  if(cell.x==pc.x&&dy<=0.&&dy>-len)return float2(.02+frac(h.z*91.7),1.+dy/len);}
 return ((float2)(0));}
static float4 o;
void outp(float3 c,float g){if(uTeinte.a>0.)c=dot(c,float3(.35,.5,.15))*uTeinte.rgb*1.25;o=float4(clamp(c,0.,1.),(g+.5)/32.);}
//@aurore
static const float HZ=.735;
float3 aur(float2 q,out float L){float3 c=((float3)(0));L=0.;
 [loop] for(int i=0;i<3;i++){float fi=float(i);
  float wx=q.x+.10*nt(float2(q.x*2.+fi*5.,q.y*1.2),1,30+i);
  float b=.555-.13*fi+.17*nt(float2(wx*1.15,0.),1,40+i)+.035*nt(float2(wx*4.,0.),1,50+i);
  float d=b-q.y;
  float ray=.78+.62*nt(float2(wx*15.,q.y*.7),2,60+i)+.42*nt(float2(wx*38.,q.y*.9),3,70+i);
  float hgt=.17+.13*(.5+nt(float2(wx*3.,1.),1,80+i));
  float m=smoothstep(-.42,.22,nt(float2(wx*1.3,3.),1,90+i)+.14-.07*fi);
  float I=smoothstep(-.012,.022,d)*exp(-max(d,0.)/hgt)*clamp(ray,0.,1.3)*m*(1.-.22*fi)*uI;
  float3 k=lerp(uC1,uC2,smoothstep(.015,.17,d+.05*fi));k=lerp(k,uC3,smoothstep(.12,.30,d+.04*fi));
  c+=k*I*1.25;L+=I;}
 return c;}
float ridge(float x){return HZ-.085-.10*(1.-abs(st(float2(x*1.5,2.))*2.))*.9-.035*st(float2(x*7.,4.))-.014*st(float2(x*21.,6.));}
float ridge2(float x){return HZ-.030-.075*max(0.,st(float2(x*1.1,12.))+.35)-.018*st(float2(x*9.,14.));}
float trees(float x){float t=HZ+.004;[loop] for(int k=0;k<2;k++){float w=.017+.008*float(k);float i=floor(x/w);float3 h=h3(int3(int(i),k,91));
  float f=abs(frac(x/w)-.5)*2.;t=min(t,HZ-(.018+.045*h.x*h.x+.03*max(0.,st(float2(x*2.,30.))))*(1.-f*.9));}return t;}
float4 scene(float2 q,bool refl){float L;float3 a=aur(q,L);float g;float3 c;
 float r1=ridge(q.x),r2=ridge2(q.x),tr=trees(q.x);
 float3 H=h3(int3(cell,3));
 if(q.y>tr){return float4(float3(.012,.03,.035)+uC1*.02,H.x>.5?21.:19.);}
 if(q.y>r2){float d=q.y-r2;c=float3(.05,.12,.16)*(.8+.6*H.x)+uC1*.16*exp(-d/.012);return float4(c,d<.010?17.-5.:(H.x>.6?14.:13.));}
 if(q.y>r1){float d=q.y-r1;float snow=smoothstep(.05,.35,st(float2(q.x*16.+d*22.,q.y*20.))+.30-d*5.);
  c=lerp(float3(.09,.17,.24),float3(.50,.74,.82),snow*.8)*(.65+.35*H.x)+uC1*.14*exp(-d/.03);
  return float4(c,snow>.45?(H.y>.5?5.:4.):(snow>.1?3.:14.));}
 L+=(H.x-.5)*.13;c=a*(.80+.45*L)+float3(.014,.045,.080)*(.6+q.y);g=ramp(L*.95);
 if(L>.16&&L<.62&&H.y<.62)g=18.;
 if(L<.13){g=H.y<.35?12.:0.;c+=float3(.02,.05,.08);
  if(H.z<.020&&!refl){float tw=.45+.55*sin(TAU*(H.x+loopT(1.+floor(H.y*3.))));c=float3(.75,.88,1.)*(.25+.75*tw*H.x*1.4);g=H.x>.72?17.:(H.x>.35?16.:12.);}}
 return float4(c,g);}
void dessin(){p=pc();
 if(p.y<HZ){float4 s=scene(p,false);outp(s.rgb,s.a);return;}
 float d=p.y-HZ;float3 H=h3(int3(cell,8));
 float rp=nt(float2(p.x*5.,p.y*46.),5,5)+.6*nt(float2(p.x*13.,p.y*80.),7,6);
 float2 q=float2(p.x+rp*(.006+.10*d),HZ-d*1.55-abs(rp)*.04*d/.2);
 float4 s=scene(q,true);float lm=max(s.r,max(s.g,s.b));
 float3 c=s.rgb*(1.05-1.0*d)*(.85+.80*rp)+float3(.006,.022,.035);
 float g=lm<.07?(H.x<.4?13.:2.):lm<.20?2.:lm<.38?3.:lm<.55?22.:lm<.8?4.:5.;
 if(d<.012){c+=uC1*.07;g=2.;}
 outp(c,g);}
//@lave
float flow(float2 q,float v,int s){float a=frac(uT/D),b=frac(uT/D+.5);
 float A=st(q+float2(3.*float(s),-v*(a-.5))),B=st(q+float2(3.*float(s)+9.,-v*(b-.5)));float w=abs(a*2.-1.);return lerp(A,B,w)/sqrt(w*w+(1.-w)*(1.-w));}
float3 heat(float h){float3 c=lerp(((float3)(0)),uC3,smoothstep(0.,.32,h));c=lerp(c,uC2,smoothstep(.26,.58,h));c=lerp(c,uC1,smoothstep(.55,.86,h));return lerp(c,float3(1.,.97,.86),smoothstep(.88,1.15,h));}
void dessin(){p=pc();float3 H=h3(int3(cell,3));
 float2 q=p-float2(uAspect*.5,.5);
 float2 wp=float2(st(p*3.),st(p*3.+20.))*.10+float2(st(p*9.+4.),st(p*9.+31.))*.030;
 float cx=.30*sin(q.y*3.1+.7)+.16*q.y+.05*st(float2(p.y*5.,1.))+.012*nt(float2(p.y*7.,2.),1,3);
 float hw=.105+.075*(p.y)+.045*st(float2(p.y*3.3,7.))+.022*st(float2(p.y*11.,sign(q.x-cx)*5.));
 float r=abs(q.x-cx)/hw;
 
 float cx2=.62+.10*sin(p.y*5.)+.30*(p.y-.5);float hw2=.013+.010*st(float2(p.y*8.,3.))+.010*p.y;float r2=abs(q.x-cx2-.04*st(float2(p.y*9.,8.)))/hw2;
 float cx3=-.66+.08*sin(p.y*4.+2.)-.12*p.y;float r3=abs(q.x-cx3-.05*st(float2(p.y*8.,18.)))/(.008+.011*(1.-p.y));
 float pulse=.72+.55*nt(p*1.7,1,11);
 float e1=lace((p+wp)*float2(4.2,4.8),1),e2=lace((p+wp*1.4)*float2(10.,11.)+3.,2);
 float near=exp(-max(r-1.,0.)*.75);
 float h=smoothstep(.17,.0,e1)*(.30+.55*near)*pulse;
 h=max(h,smoothstep(.13,.0,e2)*(.10+.62*near*near)*pulse);
 float bank=.10*near*(.6+.4*pulse);
 float lum,g;float3 c;
 float rr=min(r,min(r2,r3));
 if(rr<1.){bool main_=r<=min(r2,r3);
  float sp=1.-rr*rr;float2 uv=main_?float2((q.x-cx)*11.,p.y*3.6):float2((q.x)*20.,p.y*6.);
  float f=flow(uv,2.6,1)*.75+flow(uv*float2(2.2,2.4),4.6,2)*.42;
  
  float cr=flow(uv*float2(.75,1.3)+5.,3.4,4);
  float t=.50+.34*sp+.55*f-smoothstep(.02,.34,cr)*.78*(main_?1.:.4);
  if(!main_)t=t*.92;
  t*=smoothstep(1.02,.86,rr)*.25+.75;
  h=max(h,t);}
 h*=uI;
 if(h>.20){lum=h+(H.x-.5)*.16;c=heat(h)*(.62+.45*lum);g=max(1.,ramp(lum*.92));}
 else{float rock=.45+.55*st(p*float2(17.,21.))+.35*st(p*float2(5.,6.));
  c=float3(.15,.125,.125)*(.45+rock)+uC3*(bank*1.5+h*1.2);
  g=rock<.18?0.:rock<.42?13.:rock<.66?14.:rock<.85?2.:15.;}
 [loop] for(int i=0;i<2;i++){float2 s=part(9.+5.*float(i),int2(1,-(3+2*i)),40+i,.17,.35,1.);
  if(s.x>0.){float a=.35+.65*pow(.5+.5*sin(TAU*(s.x+loopT(3.+floor(s.x*3.)))),2.);a*=.30+.9*near;c=lerp(c,lerp(uC2,uC1,s.x),a);g=s.x>.7?17.:16.;}}
 outp(c,g);}
//@trou
float dn(float r,float ph){float A=0.,W=0.;
 [loop] for(int i=0;i<2;i++){float f=frac(uT/D*.5+.5*float(i)),w=1.-abs(f*2.-1.);float a=ph-(f-.5)*30./pow(r,1.5);
  float2 c=float2(cos(a),sin(a));float n=n3(float3(c*1.7+float(i)*7.,r*2.6),64)+.6*n3(float3(c*4.2+float(i)*3.,r*6.5),64)+.35*n3(float3(c*9.,r*13.),128);
  A+=n*w;W+=w*w;}
 return A/sqrt(W);}
void dessin(){p=pc();float3 H=h3(int3(cell,3));
 float2 q=p-float2(uAspect*.5+.05,.48);float ro=-.24;q=float2(cos(ro)*q.x-sin(ro)*q.y,sin(ro)*q.x+cos(ro)*q.y);
 float inc=.155+.02*sin(TAU*loopT(1./3.));
 float3 ro3=float3(0.,sin(inc),cos(inc))*17.;float3 fw=-normalize(ro3),rt=float3(1,0,0),up=cross(rt,fw);
 float3 v=normalize(fw*1.32+rt*q.x-up*q.y),x=ro3;float h2=dot(cross(x,v),cross(x,v));
 float3 c=((float3)(0));float T=1.,L=0.,mr=99.;bool cap=false;
 [loop] for(int i=0;i<170;i++){float r=length(x);mr=min(mr,r);if(r<1.){cap=true;break;}if(r>19.&&dot(x,v)>0.)break;
  float dt=clamp((r-.8)*.10,.025,.9);v+=-1.5*h2*x/pow(r,5.)*dt;float3 y=x+v*dt;
  if(x.y*y.y<0.){float3 h=lerp(x,y,x.y/(x.y-y.y));float d=length(h);
   if(d>2.35&&d<9.6){float ph=atan2(h.z,h.x);float n=dn(d,ph);
    float rad=smoothstep(2.35,2.9,d)*pow(3.1/max(d,2.9),1.25)*smoothstep(9.6,6.2,d);
    float3 tv=normalize(float3(-h.z,0.,h.x));float be=pow(1./(1.-.52/sqrt(d*.42)*dot(tv,-normalize(v))),2.1);
    float I=rad*clamp(.78+.95*n,.04,2.)*be*1.15*uI;
    float3 k=lerp(uC1,uC2,smoothstep(2.7,4.9,d));k=lerp(k,uC3,smoothstep(4.6,8.4,d));k=lerp(k,float3(1.,.97,.90),smoothstep(1.1,2.6,I));
    c+=T*k*I;L+=T*I;T*=1.-clamp(I*1.1+.25*smoothstep(9.,6.,d),0.,.92);}}
  x=y;}
 float g;
 if(L>.055){float l=L*.72+(H.x-.5)*.13;g=max(1.,ramp(l));if(l<.36&&l>.12&&H.y<.6)g=l<.24?2.:3.;c=c/(1.+.25*c)*(1.05);outp(c,g);return;}
 if(cap){outp(((float3)(0)),0.);return;}
 
 v=normalize(v);float2 sd=float2(atan2(v.x,-v.z),asin(clamp(v.y,-1.,1.)));
 float neb=max(0.,st(sd*3.2+3.)+.5*st(sd*7.+9.)+.10)*(.75+.5*nt(sd*4.,1,2));
 c+=lerp(uC3,uC2*.6,smoothstep(.2,.7,neb))*neb*.62;g=neb<.10?0.:neb<.24?12.:neb<.40?13.:neb<.6?14.:3.;
 float2 gs=sd*95.;float3 S=h3(int3(((int2)(floor(gs))),77));float2 f=frac(gs)-.2-.6*S.xy;
 if(S.z<.12&&abs(f.x)<.21&&abs(f.y)<.38){float tw=.6+.4*sin(TAU*(S.x+loopT(1.+floor(S.y*3.))));float m=pow(S.y,2.);c+=lerp(float3(.65,.78,1.),float3(1.,.85,.65),S.x)*(.22+.85*m)*tw;g=m>.6?17.:m>.25?16.:12.;}
 outp(c,g);}
//@neon
static const float HZ=.735;
float3 pal(float h){return h<.40?uC1:h<.75?uC2:uC3;}
float haze(float2 q){return exp(-abs(q.y-HZ)/.42)*(.70+.5*fb(float2(q.x*1.6,q.y*4.),1,3));}
float4 city(float2 q,float2 cl){
 float3 H=h3(int3(((int2)(cl)),3));
 float3 c=lerp(uC2,uC1,smoothstep(-.45,.45,st(float2(q.x*1.1,3.))+.25*nt(float2(q.x,q.y*2.),1,5)+1.5*(q.y-.30)))*haze(q)*(.95+.75*max(0.,fb(float2(q.x*2.,q.y*6.),1,40)))+float3(.020,.022,.055);
 float l=max(c.r,max(c.g,c.b));float g=l<.05?(H.x<.4?12.:0.):l<.13?13.:l<.22?14.:l<.34?2.:l<.48?3.:22.;
 
 [loop] for(int i=0;i<4;i++){float3 h=h3(int3(i,7,5));float dir=h.x>.5?1.:-1.;float y=.16+.09*float(i)+.02*h.y;
  float x=frac(h.z+dir*uT/D*(1.+floor(h.y*2.))/6.)*(uAspect+.5)-.25;float d=(x-q.x)*dir;
  if(abs(floor(y*uGrid.y)-cl.y)<.5&&d>0.&&d<.075){c+=lerp(uC3,((float3)(1)),step(d,.010))*(1.-d/.075)*.85;g=d<.010?16.:2.;}}
 [loop] for(int j=0;j<3;j++){float fj=float(j)*1.5;
  float cw=floor(lerp(10.,23.,fj/3.));float cx=cl.x+floor(fj*37.);float id=floor((cx+.01)/cw);float ix=cx-id*cw;
  float3 b=h3(int3(int(id),j,17));float gap=floor(b.y*3.);if(ix<gap)continue;ix-=gap;float bw=cw-gap;
  float mid=abs((id+.5)*cw-fj*37.-uGrid.x*.5)/uGrid.x*2.;
  float hh=lerp(.50,.15,fj/3.)*(.42+.75*b.x)+(j>0?.10*mid*mid:.0);
  if(b.z>.62&&ix>bw*.3&&ix<bw*.7)hh+=.035;
  float top=HZ-hh;float ty=floor(top*uGrid.y);float dy=cl.y-ty;
  if(b.z>.80&&ix==floor(bw*.5)&&dy<0.&&dy>-6.){c=float3(.14,.15,.22);g=18.;if(dy==-5.){c=float3(1.,.15,.2)*(.35+.65*step(.5,frac(b.x+uT/D*4.)));g=16.;}continue;}
  if(dy<0.)continue;
  float hz=haze(q);float3 body=lerp(float3(.050,.052,.105),float3(.012,.012,.026),fj/3.)+lerp(uC2,uC1,b.x)*hz*.13*(1.-fj/3.2);
  c=body;g=H.x<.55-.12*fj?14.:13.;
  float3 nc=pal(b.z);
  if(dy<1.||ix<1.){c=body*1.6+nc*(dy<1.?.34:.13);g=dy<1.?22.:18.;}
  else{float mx=gmod(ix,3.),my=gmod(dy,3.);float3 w=h3(int3(int(id)*31+int(ix/3.+.01),int(dy/3.+.01),j+50));
   float on=step(w.x,.34+.40*b.y);on*=step(.06,frac(w.y+uT/D/float(5)*floor(1.+w.z*2.)));
   if(mx<2.&&mx>0.&&my>=1.&&my<2.&&on>.5){float3 k=w.z<.55?float3(1.,.72,.38):pal(w.y);c=k*(.42+.45*w.z)*(.55+.45*fj/3.);g=24.;}
   else if(mx<1.&&my>=1.&&my<2.&&on>.5&&w.z>.4){float3 k=w.z<.55?float3(1.,.72,.38):pal(w.y);c=k*(.3+.4*w.z)*(.6+.4*fj/3.);g=24.;}
  }
  
  if(j>0&&b.x>.42&&hh>.12){float sx=1.+floor(b.y*3.),sh=8.+floor(b.z*11.);float s=dy-3.;
   if(ix>=sx&&ix<sx+3.&&s>=0.&&s<sh){float fl=step(.04,frac(b.y*7.+uT/D*3.))*(.86+.14*sin(TAU*uT/D*9.+b.x*9.));float3 sg=h3(int3(int(cl.x),int(cl.y)+int(floor(uT/D*2.+b.x*5.))*0,61));
    bool ed=s<1.||s>=sh-1.;float3 k=pal(frac(b.z*5.3));c=k*fl*(ed?.55:.95)*uI;if(ix==sx+1.&&!ed)c=lerp(c,((float3)(1)),.35)*uI;g=ed?22.:(ix==sx+1.?5.+floor(sg.x*7.):18.);}}
 }
 return float4(c,g);}
void dessin(){p=pc();float3 H=h3(int3(cell,8));float3 c;float g;
 if(p.y<HZ){float4 s=city(p,cell);c=s.rgb;g=s.a;}
 else{float d=p.y-HZ;
  float rp=nt(float2(p.x*7.,p.y*38.),6,5)+.7*nt(float2(p.x*19.,p.y*70.),9,6);
  float rx=0.,ph;
  [loop] for(int i=0;i<2;i++){float2 u=float2(p.x*7.,d*22.)*(1.+.5*float(i));float2 id=floor(u);float tt=uT/D*7.+h3(int3(((int2)(id)),i)).x;float3 h=h3(int3(((int2)(id)),im(int(floor(tt)),int(uN)*7)+i*999));
   ph=frac(tt);float dd=length((frac(u)-.25-.5*h.xy)*float2(1.,1.));rx+=smoothstep(.07,.0,abs(dd-ph*.42))*(1.-ph)*step(h.z,.55);}
  float2 q=float2(p.x+rp*(.004+.085*d)+rx*.02,HZ-d*(1.35)-.006);
  float3 a=((float3)(0));[loop] for(int k=-2;k<=2;k++){float2 qq=q+float2(0.,float(k)*(.006+.07*d));float2 cl=floor(qq/float2(uAspect,1.)*uGrid);a+=city(qq,cl).rgb;}
  a*=.36;float lm=max(a.r,max(a.g,a.b));
  c=a*(1.0-1.1*d)*(.85+.8*rp)+float3(.008,.010,.022)+lerp(uC2,float3(.8,.9,1.),.6)*rx*.34;
  g=lm<.05?(H.x<.35?13.:0.):lm<.11?2.:lm<.20?3.:lm<.34?22.:lm<.52?4.:5.;if(rx>.35)g=6.;
  if(d<.012){c+=lerp(uC1,uC2,.5)*.10;g=22.;}}
 [loop] for(int i=0;i<3;i++){float f=float(i);float2 s=part(13.+9.*f,int2(0,(34-6*i)),60+i,.30,0.,5.-f);
  if(s.x>0.){c=lerp(c,float3(.55,.75,1.),(.34-.08*f)*s.y);if(g<16.||g==22.)g=s.y>.8?14.:18.;}}
 outp(c,g);}
//@lune
static const float HZ=.80;
float seg(float2 q,float2 a,float2 b,float r0,float r1,out float t){float2 d=b-a;t=clamp(dot(q-a,d)/dot(d,d),0.,1.);return length(q-a-d*t)-lerp(r0,r1,t);}
float4 sky(float2 q,bool refl){float3 H=h3(int3(cell,3));
 float2 mc=float2(uAspect*.635,.335);float R=.205;float md=length(q-mc);
 float3 c=lerp(uC2*.26,uC2*.72+uC1*.07,smoothstep(0.,HZ,q.y));
 float cl=fb(float2(q.x*1.3,q.y*5.),1,20)+.10;float halo=exp(-max(md-R,0.)/.15);
 c+=uC3*halo*.30+lerp(uC2,uC1,.55)*max(cl,0.)*.75*(.35+q.y);
 float l=.12+.60*max(cl,0.)*(.5+halo)+.22*halo+.06*q.y;float g=l<.13?(H.x<.3?12.:0.):l<.22?12.:l<.31?13.:l<.42?2.:3.;
 if(H.z<.014&&md>R+.03&&q.y<.6&&!refl){float tw=.5+.5*sin(TAU*(H.x+loopT(1.+floor(H.y*3.))));c+=float3(.8,.85,1.)*(.18+.6*tw*H.x);g=H.x>.7?17.:16.;}
 if(md<R){float2 u=(q-mc)/R;float z=sqrt(max(0.,1.-dot(u,u)));
  float cr=smoothstep(-.05,.42,st(u*1.7+float2(3.2,1.))+.45*st(u*4.+7.)+.05);float e=lace(u*3.2+4.,300);
  float3 c0=c;float g0=g;float b=(.80+.20*z)-.40*cr+.10*st(u*9.)-.10*smoothstep(.12,.0,e);b*=uI;
  c=uC3*b*1.02;float lb=b+(H.x-.5)*.10;g=max(4.,ramp(lb*.98));
  float cb=smoothstep(.16,.50,cl+(q.y-mc.y)*.8);c=lerp(c,c0*1.25+uC3*.10,cb*.88);if(cb>.4)g=cb>.75?3.:22.;}
 
 float px=q.x-uAspect*.33;float sl=abs(px);float pk=.435+.62*sl/(1.+.75*sl)+.018*st(float2(q.x*9.,3.))*smoothstep(.02,.2,sl);pk=max(pk,.447+.006*st(float2(q.x*40.,1.)));
 if(q.y>pk&&q.y<HZ){float d=q.y-pk;float sn=smoothstep(.10,.0,q.y-.545-.055*st(float2(q.x*26.,1.))-.03*st(float2(q.x*60.,2.)));
  float lit=smoothstep(-.10,.10,px+.11*st(float2(q.x*13.+q.y*9.,q.y*5.))+.05*st(q*float2(34.,16.)));
  float3 rk=uC2*.48*(.75+.5*st(float2(q.x*30.,q.y*9.)));c=lerp(rk,lerp(uC2,uC3,.62)*(.50+.42*lit),sn);
  g=sn>.5?(lit>.66?(H.x>.5?7.:6.):lit>.33?5.:4.):(H.x>.5?14.:2.);
  float f=smoothstep(.60,.80,q.y+.05*fb(float2(q.x*2.,q.y*7.),1,33));c=lerp(c,lerp(uC2,uC1,.35)*.66,f*.85);if(f>.55)g=H.x>.4?3.:2.;}
 [loop] for(int i=0;i<2;i++){float f=float(i);float rd=.725+.045*f-.055*st(float2(q.x*(1.7+f)+5.*f,9.))-.016*st(float2(q.x*9.,f*7.+2.))-.012*abs(st(float2(q.x*38.,f)));
  if(q.y>rd&&q.y<HZ){float d=q.y-rd;c=lerp(uC2*.34,uC2*.15,f)+lerp(uC2,uC1,.3)*.50*smoothstep(.0,.07,d)*(1.-f*.4);g=d<.012?(27.):(H.x>.55?14.:13.);}}
 return float4(c,g);}
void dessin(){p=pc();float3 H=h3(int3(cell,5));float3 c;float g;
 if(p.y<HZ){float4 s=sky(p,false);c=s.rgb;g=s.a;}
 else{float d=p.y-HZ;float rp=nt(float2(p.x*5.,p.y*40.),4,5)+.6*nt(float2(p.x*14.,p.y*75.),6,6);
  float2 q=float2(p.x+rp*(.008+.16*d),HZ-d*2.9);float4 s=sky(q,true);float lm=max(s.r,max(s.g,s.b));
  c=s.rgb*(.74-.6*d)*(.8+.8*rp)+uC2*.075;g=lm<.10?(H.x<.4?13.:2.):lm<.22?2.:lm<.42?3.:lm<.66?22.:5.;if(d<.012){c+=uC1*.06;g=2.;}}
 
 float sw=sin(TAU*loopT(1.))*.006+sin(TAU*loopT(2.)+1.)*.003;
 float2 q=p;q.y-=sw*smoothstep(0.,.8,p.x)*1.6;q.x-=sw*.6*p.y;q+=float2(st(p*11.),st(p*11.+9.))*.010;
 static const float2 A[11]={float2(-.05,.13),float2(.24,.16),float2(.48,.115),float2(.24,.16),float2(.36,.27),float2(.48,.115),float2(.60,.19),float2(.10,.145),float2(.15,.30),float2(.70,.10),float2(.36,.27)};
 static const float2 B[11]={float2(.24,.16),float2(.48,.115),float2(.70,.10),float2(.36,.27),float2(.50,.335),float2(.60,.19),float2(.72,.235),float2(.15,.30),float2(.25,.405),float2(.86,.135),float2(.36,.38)};
 static const float W[11]={.021,.015,.010,.010,.006,.007,.004,.009,.005,.005,.004};
 float bd=9.,fd=9.;[loop] for(int i=0;i<11;i++){float t;float d=seg(q,A[i],B[i],W[i],W[i]*.6,t);bd=min(bd,d);float w=i==0?.55:(i==1?.8:1.);fd=min(fd,(d+.002)/w-.018*smoothstep(.5,1.,t));}
 float cu=st(q*13.+3.)+.55*st(q*29.);float bl=1.-smoothstep(.0,.075,fd-.050*cu);bl*=smoothstep(-.42,.05,cu+.12);
 if(bd<.0){c=float3(.085,.045,.06)+uC3*.06*step(H.x,.3);g=H.x>.5?21.:22.;}
 if(bl>.22&&(bd>0.||cu>-.05)){float sh=clamp(.55+.9*st(q*21.+float2(0.,1.5))-.5*st(q*21.),0.,1.);
  float3 k=lerp(uC1*.50,lerp(uC1,float3(1.,.95,.97),.55),sh*.9);c=k*(.50+.55*bl)*(.82+.3*H.y);g=bl<.42?(H.x>.5?16.:6.):(H.x<.42?23.:H.x<.7?8.:H.x<.88?16.:11.);}
 [loop] for(int i=0;i<3;i++){float f=float(i);float2 s=part(5.+3.5*f,int2(2+i,3+i),80+i,.42-.06*f,.55,1.);
  if(s.x>0.){float tw=.62+.38*sin(TAU*(s.x*3.+loopT(3.)));c=lerp(c,lerp(uC1,float3(1.,.93,.96),.35*s.x),(.95-.22*f)*tw);g=i==0?23.:(s.x>.5?16.:26.);}}
 outp(c,g);}
//@vagues
void dessin(){
 cell=floor(ici);
 p=(cell+.5)/uGrid*float2(uAspect,1.);
 float3 H=h3(int3(cell,3)),H2=h3(int3(cell,11));
 float2 q=p-float2(uAspect*.53,.5);
 float2 n=normalize(float2(.60,.80)),tg=float2(n.y,-n.x);
 float s=dot(q,n)+.11*n3(float3(dot(q,tg)*1.15+3.,.2,.5),8)*1.6+.03*n1(dot(q,tg)*5.,3);
 float l=dot(q,tg);
 float2 wp=float2(nt(p*3.4,2,1),nt(p*3.4,2,2))*.10+float2(nt(p*9.,3,3),nt(p*9.,3,4))*.042+float2(n1(p.x*31.+p.y*9.,7),n1(p.y*33.-p.x*8.,8))*.010;
 int k0=int(floor(uT/D));int N=int(uN);
 float W=-.30+.03*nt(float2(l*3.,0.),1,5),foam=0.,crest=0.,wet=0.,glow=0.,ligne=0.;
 [loop] for(int j=-2;j<=1;j++){
  int kk=k0+j;int k=im(kk,N);
  float a=(uT-float(kk)*D)/D-.10*l-.07*n1(l*1.3,k+20)+.05;
  if(a>=0.&&a<=2.9){
  float R=reach(l,k),f=front(l,a,R)+.05*n1(l*2.5+a*1.2,k+60)*(1.-smoothstep(.5,.86,a));
  if(a<1.85)W=max(W,f);
  wet=max(wet,smoothstep(-.015,.02,R-s)*smoothstep(.7,.86,a)*(1.-smoothstep(1.2,2.7,a)));
  float d=f-s;
  float A=smoothstep(.16,.56,a)*lerp(1.08,.46,smoothstep(.9,1.55,a))*(1.-smoothstep(1.5,1.9,a));
  float w=lerp(lerp(.022,.075,smoothstep(.25,.55,a)),lerp(.15,.27,smoothstep(.9,1.6,a)),smoothstep(.5,.88,a))*(1.+.7*n1(l*3.,k+33));
  
  glow+=exp(-pow(abs(d+.012)/(.05+.10*smoothstep(.4,.9,a)),2.))*smoothstep(.02,.35,a)*(1.-smoothstep(1.,1.7,a));
  float2 c=float2(l,s-f*.72)+wp+float2(float(k)*3.1,0.);
  float mo=n3(float3(c*float2(13.,17.),.5),64)+.55*n3(float3(c*float2(29.,37.),.5),64);
  float e=min(lace(c*float2(6.,9.),k)*1.05,.10+lace(c*float2(14.,20.)+5.,k+9)*.95)+.30*mo+.07;
  float dn=A*exp(-pow(max(d,0.)/w,1.5))*(1.+.75*n3(float3(c*4.5,.5),64));
  dn=min(dn,1.1);
  float fo=smoothstep(-.14,.30,dn*.86-e)*smoothstep(0.,.12,dn);fo*=.84+.34*mo;
  fo=max(fo,exp(-pow((d-.008)/.011,2.))*max(A,.6*smoothstep(.8,.9,a)*(1.-smoothstep(1.5,1.8,a)))*.95*smoothstep(-.5,.1,n1(l*9.,k+31)+.35));
  fo*=smoothstep(-.004,.006,d);
  foam=max(foam,fo);}
 }
 float3 col,bg;float lum;float gl;
 float depth=W-s;
 float fall=1.-smoothstep(.25,1.02,length(q*float2(.62,.9)));
 if(depth>0.){
  float sh=exp(-depth/.15);
  float sw=nt(float2(l*2.2,s*7.)+wp*6.,2,8);
  float rip=nt(float2(l*7.,s*20.)+wp*12.,4,9);
  float e=lace((float2(l,s-.03*sin(TAU*uT/D))+wp*1.6)*float2(6.,8.),200);
  float res=smoothstep(.10,.0,e-.10*nt(p*2.2,1,12)-.02)*smoothstep(-.15,.45,nt(p*2.6,1,13)+.12)*exp(-max(depth-.05,0.)/.42);
  float b=.20+.30*sw+.17*rip+.16*sh;b=max(b,.05);
  glow=min(glow,1.2);
  float3 wc=lerp(uC2,uC1,clamp(.06+sh*.70+glow*.80+max(sw+rip*.5,0.)*.55+res*.7,0.,1.));
  lum=max(b+glow*.34,res*.62);
  col=wc*(.62+lum*1.45);
  float fm=foam*1.;
  float3 fc=lerp(uC1*1.05,float3(.86,1.,.98),smoothstep(.34,1.02,fm));
  col=lerp(col,fc*(.44+.62*fm),smoothstep(.05,.45,fm));
  lum=max(lum,fm);
  bg=((float3)(0));
  lum+=(H.x-.5)*.20;
  gl=floor(clamp(lum,0.,.999)*12.);
  if(fm<.08&&gl>5.)gl=5.;
 }else{
  float grain=nt(p*3.,1,20)*.5+n3(float3(p*float2(9.,14.),.5),64)*.5;
  float swp=smoothstep(-.10,.60,nt(float2(l*1.4,s*2.6),1,22)+.5*nt(float2(l*4.,s*7.),1,23)+.10);
  float tw=pow(.5+.5*sin(TAU*(H.z+uT/D*(1.+floor(H2.x*3.)))),6.);
  float base=.24+.30*grain+(H.y-.5)*.30;
  base*=.35+.65*fall; base=max(base,.0);
  float glint=step(H.x,.050+.10*swp+.07*wet);
  float gg=glint*(.16+1.0*tw*(.45+.75*swp))*(.40+.60*fall)*uI;
  float3 brown=lerp(float3(.36,.20,.085),uC3*.85,swp*.70*H2.y*H2.y+.10);
  col=brown*(.42+base*1.25)*(.60+.42*swp*uI);
  col=lerp(col,col*.75+uC1*.07,wet*.6);
  col+=uC3*gg*1.15+float3(1.,.92,.7)*pow(gg,3.)*.35;
  lum=base;
  gl=lum<.10?0.:lum<.22?12.:lum<.36?13.:lum<.52?14.:15.;
  if(gg>.22)gl=gg>.62?17.:16.;
  bg=float3(.020,.012,.006)*(fall+.3*swp)+uC3*wet*.022*(.4+swp)+uC1*wet*.012;
  
  float sd=exp(depth/.02);col*=1.-.45*sd;
 }
 col*=lerp(.55,1.,fall+.25);
 outp(col,gl);
}
//@koi
// bassin vu du dessus : trois koïs, des nénuphars, une fleur
float koS(float k,float ph){return sin(TAU*(uT/240.*k+ph));}
void dessin(){p=pc();float3 H=h3(int3(cell,5));
 float cote=smoothstep(.45,1.25,p.x);
 // eau : nappes très faibles
 float n=nt(p*float2(2.2,3.4),1,3)+.5*nt(p*float2(6.,11.),2,4);
 float e=lace(p*3.1+.25*n,41);
 float w=.030+.075*max(n+.05,0.)+.085*smoothstep(.13,.0,e)*cote;w*=.45+.55*cote;
 float3 c=lerp(float3(.03,.20,.25),float3(.12,.52,.52),smoothstep(.05,.16,w))*(.95+4.6*w)*(.62+.48*cote);
 float g=w<.045?(H.x<.22?13.:0.):w<.075?12.:w<.12?2.:3.;
 // ronds dans l'eau
 static const float3 RO[3]={float3(1.08,.24,.0),float3(1.60,.50,.37),float3(.86,.86,.71)};
 [loop] for(int i=0;i<3;i++){float a=frac(uT/12.+RO[i].z);float d=length((p-RO[i].xy)*float2(1.,1.12));
  float r=.19*sqrt(a);float v=exp(-pow((d-r)/.009,2.))+.55*exp(-pow((d-r*.62)/.008,2.));v*=smoothstep(0.,.08,a)*(1.-a)*(1.-a);
  c+=float3(.30,.55,.52)*v*.95;if(v>.10)g=abs(p.y-RO[i].y)>abs(p.x-RO[i].x)?3.:2.;}
 // poissons : centre, demi-axes ; tours, phase, longueur, ondulation
 static const float4 KA[3]={float4(.98,.76,.17,.08),float4(1.44,.66,.20,.15),float4(1.24,.36,.28,.15)};
 static const float4 KB[3]={float4(1.,.10,.27,48.),float4(-2.,.98,.40,58.),float4(2.,.52,.52,52.)};
 [loop] for(int f=0;f<3;f++){float4 A=KA[f],B=KB[f];float th=TAU*(uT/240.*B.x+B.y);
  float2 pos=A.xy+float2(A.z*cos(th)+.04*sin(2.*th),A.w*sin(th)+.03*cos(2.*th));
  float2 dv=float2(-A.z*sin(th)+.08*cos(2.*th),A.w*cos(th)-.06*sin(2.*th))*sign(B.x);
  float2 ac=float2(-A.z*cos(th)-.16*sin(2.*th),-A.w*sin(th)-.12*cos(2.*th));
  float2 dir=normalize(dv),nn=float2(-dir.y,dir.x);float L=B.z;
  float2 q=pos+dir*L*.45-p;if(dot(q,q)>L*L*1.7)continue;
  float s=dot(q,dir)/L,sp=max(s,0.);
  float cb=clamp(dot(ac,nn)/dot(dv,dv)*L*.5,-.45,.45);
  float v=-dot(q,nn)/L-cb*sp*sp-(.012+.085*sp*sp)*sin(TAU*(uT/240.*B.w-sp*.85+float(f)*.3));
  float av=abs(v),px=.0095/L;
  float prof=.128*pow(saturate((s+.01)/.30),.52)*(1.-.74*smoothstep(.28,.86,s));
  float corps=smoothstep(px,-px,av-prof)*step(-.01,s)*smoothstep(.90,.86,s);
  // queue fourchue et nageoires, translucides
  float tu=(s-.80)/.30;float bord=.86+1.75*av;
  float queue=smoothstep(px,-px,av-(.030+.175*pow(saturate(tu),.75)))*smoothstep(.78,.82,s)*smoothstep(px,-px,s-min(bord+.06,1.13));
  float2 pf=float2(s-.29,av-.085);pf=float2(pf.x*.72+pf.y*.70,-pf.x*.70+pf.y*.72);
  float bat=1.+.10*koS(60.,.2*float(f));float fa=pf.x/.215;
  float nag=smoothstep(px,-px,abs(pf.y)-.088*bat*sin(3.14*pow(saturate(fa),.62)))*step(0.,fa)*step(fa,1.);
  float2 pg=float2(s-.60,av-.045);pg=float2(pg.x*.85+pg.y*.53,-pg.x*.53+pg.y*.85);
  nag=max(nag,.8*smoothstep(px,-px,abs(pg.y)-.030*sin(3.14*saturate(pg.x/.10)))*step(0.,pg.x)*step(pg.x,.10));
  float prof2=f==0?.40:(f==1?.92:1.);
  // taches : grandes plaques dans le repère du poisson
  float ta=n3(float3(s*4.6+float(f)*5.3,v*5.5+.5,.5),64);
  float tm=f==1?smoothstep(-.62,-.50,ta):(f==0?smoothstep(.12,.22,ta):smoothstep(-.02,.09,ta+.08*smoothstep(.2,.0,s)));
  if(f==1&&s<.10)tm*=smoothstep(.02,.09,s);
  float3 k=lerp(uC2,uC1,tm);
  float mo=max(queue,nag)*(1.-corps);
  if(mo>.03){float ray=.5+.5*sin((queue>nag?v/(s-.70)*30.:pf.y/(pf.x+.05)*22.));
   c=lerp(c*(1.-.5*mo),lerp(uC2,uC1,f==1?.80:.10)*(.40+.42*ray)*prof2,mo*.9);
   float2 dd=queue>nag?dir:normalize(dir*.7-nn*sign(v)*.7);float pe=dd.x*dd.y;g=abs(dd.y)<.35?3.:abs(dd.x)<.35?18.:pe>0.?20.:19.;}
  if(corps>.03){float ro=1.-.62*pow(av/max(prof,.01),2.2);
   float ec=.5+.5*sin(s*L*330.)*cos(v*L*300.);
   float lu=ro*(.80+.13*ec)+.10*exp(-pow((v+.03)/.028,2.));
   lu*=1.-.30*exp(-pow(v/.016,2.))*smoothstep(.26,.32,s)*smoothstep(.64,.56,s);
   float3 kk=k*lu*1.02*uI;float oe=length(float2(s-.075,av-.066));
   if(oe<.021&&f>0){kk*=.08;}
   c=lerp(c*.6,kk*prof2,corps);
   float q0=lu+(H.x-.5)*.16;g=tm>.5?(q0>.72?11.:q0>.52?10.:q0>.34?7.:6.):(q0>.80?10.:q0>.62?9.:q0>.42?8.:6.);if(corps<.55)g=6.;}
 }
 // nénuphars, au-dessus des poissons
 static const float4 PA[7]={float4(1.700,.150,.105,.4),float4(1.500,.075,.082,2.3),float4(1.755,.385,.070,4.2),float4(1.345,.045,.045,1.2),float4(.085,.935,.095,5.6),float4(1.730,.900,.090,3.4),float4(1.560,.955,.050,.9)};
 [loop] for(int j=0;j<7;j++){float4 P=PA[j];float2 q=p-P.xy-float2(koS(2.,P.w),koS(3.,P.w*1.7))*.005;float r=length(q);
  if(r>P.z*1.15)continue;float a=atan2(q.y,q.x)-P.w-.05*koS(2.,P.w*.3);a-=TAU*floor(a/TAU+.5);
  float R=P.z*(1.+.025*sin(a*5.+P.w));float enc=smoothstep(.0,.012,abs(a)*r-.012-.22*r*.35);
  float m=smoothstep(.006,-.006,r-R)*enc;if(m<.03)continue;
  float ner=pow(.5+.5*cos(a*9.),6.)*smoothstep(.15,.5,r/R);float bo=smoothstep(.78,.97,r/R);
  float li=.30+.20*r/R+.26*ner+.34*bo+.10*dot(q/R,float2(.6,-.7))+.10*(H.y-.5);
  float3 k=lerp(uC3,float3(.44,.70,.34),.55*bo+.2*ner)*li*1.75;if(p.x<.5)k*=.42;
  c=lerp(c*.25,k,m);g=bo>.6?22.:ner>.45?(H.x>.5?7.:21.):(H.x>.45?21.:7.);}
 // la fleur
 {float2 q=p-float2(1.505,.078)-float2(koS(2.,2.3),koS(3.,3.91))*.005;q.y*=1.08;float r=length(q);
  if(r<.082){float a=atan2(q.y,q.x);float R1=.074*(.42+.58*pow(abs(cos(a*3.)),.6)),R2=.046*(.45+.55*pow(abs(sin(a*3.)),.7));
   float m1=smoothstep(.006,-.004,r-R1),m2=smoothstep(.005,-.004,r-R2);
   c=lerp(c*(1.-.8*m1),float3(.96,.50,.52)*(.50+.45*r/.066),m1);c=lerp(c,float3(1.,.82,.78)*(.72+.2*r/.043),m2);
   if(m1>.3)g=m2>.5?8.:(H.x>.5?23.:6.);float m3=smoothstep(.017,.010,r);c=lerp(c,float3(1.,.74,.26)*.95,m3);if(m3>.4)g=16.;}}
 outp(c,g);}
//@meduse
// des méduses qui respirent dans l'abysse
float meS(float k,float ph){return sin(TAU*(uT/240.*k+ph));}
void dessin(){p=pc();float3 H=h3(int3(cell,5));
 // l'eau : une lueur venue d'en haut à droite, traversée de rais
 float2 z=p-float2(1.52,-.12);float ha=exp(-dot(z,z)*1.15);
 float an=atan2(z.x,z.y+.25);float rai=.5+.5*n3(float3(an*7.,meS(1.,0.)*.8,.5+meS(1.,.25)*.4),64)*1.5;
 float n=nt(p*float2(1.6,2.6),1,3);
 float w=ha*(.30+.75*rai)+.05*max(n,0.);
 float3 c=lerp(float3(.03,.07,.26),float3(.06,.24,.62),saturate(w))*(.52+1.15*w);
 float g=w<.10?(H.x<.12?13.:0.):w<.26?12.:w<.46?1.:14.;
 // plancton : quinze grains qui montent
 [loop] for(int i=0;i<15;i++){float3 h=h3(int3(i,7,21));float a=frac(uT/40.+h.z);
  float2 q=float2(lerp(.55,1.76,h.x)+.012*meS(3.+floor(h.y*4.),h.x),.10+.85*h.y+.05-.10*a);
  float2 d=abs(p-q)/float2(.0074,.0111);float v=saturate(1.-d.x)*saturate(1.-d.y)*sin(3.14159*a);v*=v>0.?.75:0.;
  if(v>.04){c+=uC2*v*(.4+.4*h.z);g=12.;}}
 // méduses, de la plus lointaine à la plus proche : centre, rayon, éclat ; phase, longueur, inclinaison
 static const float4 MA[5]={float4(.900,.215,.046,.42),float4(.690,.640,.034,.26),float4(1.070,.700,.066,.55),float4(1.650,.620,.095,.80),float4(1.360,.285,.190,1.)};
 static const float3 MB[5]={float3(.15,3.2,.25),float3(.6,3.2,-.2),float3(.45,3.3,-.22),float3(.72,3.4,.20),float3(.0,3.35,-.10)};
 [loop] for(int j=0;j<5;j++){float4 M=MA[j];float3 B=MB[j];float R=M.z,I=M.w;
  float2 q=p-M.xy-float2(.015*meS(1.,B.x)*(R/.18+.3),.03*meS(2.,B.x+.3)*(R/.18+.3));
  if(abs(q.x)>R*1.9||q.y<-R*1.25||q.y>R*B.y*1.15)continue;
  float pu=meS(30.,B.x),pr=meS(30.,B.x-.13);
  float yy=q.y/R;q.x-=B.z*R*(yy*.32+.05*yy*yy);
  float2 u=float2(q.x/(R*(1.+.075*pu)),q.y/(R*.92*(1.-.055*pu)));
  float px=.0085/R;float3 k=0;float al=0.;float gl=0.;float at=.27;// l'attache des filaments
  // filaments
  float vy=(yy-at)/(B.y-at);
  if(vy>0.&&vy<1.){float fin=vy*vy*.6+vy*.4;
   [loop] for(int i=0;i<9;i++){float h=frac(float(i)*.618+B.x);float b=(float(i)/8.*2.-1.);b=b*.86+.05*(h-.5);
    float ln=.62+.38*frac(h*7.3);if(vy>ln)continue;float ph=20.*uT/240.-vy*(1.1+.5*h)+h*.8+b*.12;
    float x=b*(1.+.075*pr*(1.-vy))*(1.-.20*vy)+fin*(.30*sin(TAU*ph)+.09*sin(TAU*(ph*2.+h)));
    float pe=fin*(-.30*TAU*(1.1+.5*h)*cos(TAU*ph))/(B.y-at)-.06*b;
    float d=abs(u.x-x)/sqrt(1.+pe*pe);float v=smoothstep(px*1.15,px*.15,d)*pow(1.-vy/ln,.8);
    if(v>.05){float3 kk=lerp(uC2,uC1,.25+.75*vy)*(.55+.45*(1.-vy));k=max(k,kk*v);al=max(al,v*.8);if(v>.12)gl=pe>.45?20.:pe<-.45?19.:vy<.45?18.:(vy<.75?14.:25.);}}
   // quatre bras centraux, larges et froncés
   if(vy<.72)[loop] for(int m=0;m<4;m++){float b=(float(m)-1.5)*.24;float h=frac(float(m)*.37+.2);float vv=vy/(.52+.20*h);if(vv>1.)continue;
    float ph=20.*uT/240.-vy*1.3+h;float x=b*(1.+.4*vv)+fin*.34*sin(TAU*ph)+.05*vv*sin(TAU*(ph*2.+h*3.));
    float fr=sin(yy*(R>.12?13.:9.)-TAU*30.*uT/240.+h*9.+sign(u.x-x)*1.3);
    float la=(.078+.042*fr)*(1.-.75*vv);float d=abs(u.x-x);float v=smoothstep(px*.9,-px*.6,d-la);
    if(v>.05){float cr=saturate(d/max(la,.01));float3 kk=lerp(lerp(uC3,uC2,.12+.45*vv),uC1,.62*vv)*(.42+.50*cr)*(1.-.50*vv);
     k=lerp(k,kk,v);al=max(al,v);gl=cr>.55?(H.x>.5?7.:5.):3.;}}
  }
  // ombrelle : demi-ellipse au bord festonné
  float le=length(u*float2(1.,u.y>0.?1.9:1.));float lo=asin(clamp(u.x/sqrt(max(1.-u.y*u.y*.96,.02)),-1.,1.));
  float fe=.27+.055*cos(lo*13.)-.05*u.x*u.x;
  float dm=smoothstep(px,-px,le-1.)*smoothstep(px,-px,u.y-fe);
  if(dm>.03){float bord=smoothstep(.80,.985,le);float bas=smoothstep(.15,.02,abs(u.y-fe+.02));
   float ner=smoothstep(.80,1.,cos(lo*9.))*smoothstep(-.98,-.35,u.y);
   float haut=smoothstep(.2,-1.,u.y+.35*u.x*-1.);
   float li=.27+.20*haut+.62*pow(bord,1.6)*(.55+.45*haut+.25*bas)+.48*ner*(.5+.5*bas)+.42*bas+.05*n;
   float3 kk=lerp(uC1,uC2,saturate(1.15*bord*(.4+haut)+.75*bas+.35*ner-.10))*li;
   float gg=bord>.55?(H.x>.5?8.:6.):bas>.55?22.:ner>.35?(lo>.35?20.:lo<-.35?19.:18.):(li>.26?14.:12.);
   // cœur en quatre lobes
   float co=0.;[loop] for(int l=0;l<4;l++){float2 cl=float2((float(l)-1.5)*.225,l==0||l==3?-.20:-.31);float2 dl=(u-cl)/float2(.135,.185);float r=length(dl);
     co=max(co,smoothstep(1.15,.75,r)*(.55+.45*smoothstep(.15,.7,r)));}
   if(co>.05){float pul=.88+.12*pr;kk=lerp(kk,lerp(uC3,float3(1.,.80,.72),.25*co)*(.40+.52*co)*pul,saturate(co*1.3));gg=co>.8?11.:co>.5?10.:7.;}
   k=lerp(k*.55,kk*uI,dm);if(dm<.5)gg=16.;gl=gg;al=max(al,dm);}
  if(al>.03){c=lerp(c,k*I+c*.25,al);if(max(k.r,max(k.g,k.b))*I>.035)g=I<.3?(gl==18.?18.:gl>6.&&gl<12.?6.:gl):gl;}
 }
 outp(c,g);}
//@phare
// un phare dans la brume
static const float PHX=1.425,PHY=.225,PHH=.705;
// bruit fixe, léger
float phV(float2 q){int2 i=int2(floor(q));float2 f=frac(q);f=f*f*(3.-2.*f);
 float2 a=h3(int3(i,3)).xy,b=h3(int3(i+int2(1,0),3)).xy,c=h3(int3(i+int2(0,1),3)).xy,d=h3(int3(i+int2(1,1),3)).xy;
 return (lerp(lerp(a.x,b.x,f.x),lerp(c.x,d.x,f.x),f.y)-.5)*1.25;}
float phS(float k,float ph){return sin(TAU*(uT/240.*k+ph));}
float phRoc(float x){float a=saturate((x-1.10)/.16);return lerp(.76,.612,a*a*(3.-2.*a))+.016*phV(float2(x*13.,2.))+.010*phV(float2(x*37.,5.))+.018*smoothstep(1.55,1.78,x);}
void dessin(){p=pc();float3 H=h3(int3(cell,5));float3 c=0;float g=0.;
 float2 L=float2(PHX,PHY);float2 q=p-L;float th=TAU*uT/40.;float co=cos(th),si=sin(th);
 float lampe=.90+.10*cos(2.*th);
 float2 cir=float2(phS(1.,.25),phS(1.,0.));
 // faisceau : deux cônes opposés vus de côté
 float sd=q.x<0.?-1.:1.;float ax=abs(q.x);float pr=abs(co);float ve=si*sd*sign(co+1e-5);// >0 : vers nous
 float ly=q.y-ax*.13*ve*(1.-.55*pr);float de=.010+ax*(.070+.12*(1.-pr));
 float fa=exp(-pow(ly/de,2.)*1.4)*exp(-ax/(.10+.80*pr))*smoothstep(.02,.35,pr)*(.70+.30*ve);
 float br=nt(p*float2(2.4,8.)+cir*.8,1,3)+.5*nt(p*float2(6.,19.)-cir*1.6,2,4);
 fa*=.80+.55*br;fa*=lerp(.35,1.,smoothstep(.45,1.1,p.x));
 float r=length(q);float ha=exp(-r/.085)*.75+.34*exp(-r/.28);ha*=lampe;
 if(p.y<PHH){float ci=.062+.100*smoothstep(.0,.70,p.y)*(.55+.45*smoothstep(.3,1.3,p.x))+.03*max(br,0.);
  float b1=exp(-pow((p.y-.545-.02*br)/.050,2.)),b2=exp(-pow((p.y-.655-.015*br)/.038,2.));
  float bm=(b1*.75+b2)*(.55+.65*br+.25)*lerp(.45,1.,smoothstep(.2,1.2,p.x));bm=max(bm,0.);
  float l=ci+.20*bm;c=lerp(uC1*.85,uC3,.35*saturate(bm))*(.10+l*2.6);
  g=l<.082?(H.x<.16?13.:0.):l<.125?(H.x<.55?12.:13.):l<.185?2.:3.;}
 else{float d=p.y-PHH;float z=1./(d+.045);
  float ho=nt(float2(p.x*z*.17+3.,d*30.+phS(1.,.1)*.4),4,8)+.6*nt(float2(p.x*z*.45,d*62.),5,9);
  float cr=smoothstep(.02,.55,ho);float l=.055+.15*cr*(.45+.55*smoothstep(.2,1.4,p.x))+.05*smoothstep(.05,.0,d);
  c=lerp(uC1*.75,uC3,cr*.5)*(.09+l*2.6);g=l<.066?(H.x<.10?13.:0.):l<.10?2.:l<.14?3.:22.;
  // reflet ambre, brisé par la houle
  float la=.022+.12*d;float re=exp(-pow((p.x-PHX+.06+.05*ho*d*4.)/la,2.))*smoothstep(-.10,.35,ho+.12)*(1.-smoothstep(.16,.31,d));
  c+=uC2*re*.75*lampe;if(re>.15)g=re>.5?22.:3.;}
 // lumière dans la brume
 float lu=fa*.75+ha*.62;c+=uC2*float3(1.,.93,.85)*lu;
 if(p.y<PHH&&lu>.045){g=lu<.075?12.:lu<.13?13.:lu<.22?2.:lu<.34?14.:(H.x>.5?15.:14.);if(fa>ha&&fa>.09)g=fa>.25?22.:fa>.15?3.:2.;}
 // promontoire
 float ro=phRoc(p.x);float bas=.80+.012*phV(float2(p.x*17.,8.))+.004*phS(20.,p.x*1.5);
 if(p.x>1.08&&p.y>ro&&p.y<bas){float d=p.y-ro;float fc=phV(p*float2(15.,11.))+.6*phV(p*float2(33.,26.)+4.);
  float ar=smoothstep(.022,.0,d);float k=.10+.26*max(fc,0.)*smoothstep(.17,.02,d)+.36*ar+.07*smoothstep(.0,.4,fc)*exp(-abs(p.x-PHX)*2.2);
  c=lerp(uC1,uC3,.4*ar)*k+uC2*.13*ar*exp(-abs(p.x-PHX)/.16)*lampe;g=ar>.5?(H.x>.5?27.:7.):fc>.15?21.:(H.x>.45?7.:14.);}
 if(p.x>1.08&&ro<bas){float ec=abs(p.y-bas-.004);float v=smoothstep(.013,.0,ec)*(.45+.55*smoothstep(-.3,.3,nt(float2(p.x*14.,1.),4,12)));c+=uC3*v*.34;if(v>.25)g=3.;}
 // petite maison
 {float2 m=p-float2(1.585,.610);float mu=smoothstep(.004,-.004,max(abs(m.x)-.052,abs(m.y+.012)-.030));
  float to=smoothstep(.004,-.004,max(abs(m.x)*.62+(-m.y-.042)-.040,m.y+.040));
  if(mu>.1){c=lerp(c,lerp(uC1,uC3,.45)*(m.x<-.02?.60:.34),mu);g=m.x<-.02?21.:7.;
   float2 f=abs(m-float2(-.018,-.012));if(f.x<.0085&&f.y<.0095){c=uC2*.95;g=24.;}}
  if(to>.1){c=lerp(c,uC1*.60+uC2*.05,to);g=m.x<0.?19.:20.;}
  if(abs(m.x-.028)<.005&&m.y<-.045&&m.y>-.082){c=uC1*.40;g=24.;}}
 // le phare
 {float x=p.x-PHX;float yb=.640,yt=PHY+.034;float t=(p.y-yt)/(yb-yt);float hw=lerp(.029,.050,saturate(t)*saturate(t)*.35+saturate(t)*.65);
  float px=.0045;float u=x/hw;
  if(t>0.&&t<1.){float m=smoothstep(px,-px,abs(x)-hw);if(m>.05){float bd=frac(t*2.98);bool so=bd>.52;
    float om=.20+.80*smoothstep(1.05,-.75,u);om*=.70+.30*exp(-t*1.4)+.12*smoothstep(-.7,-1.,u);
    float3 k=so?lerp(uC1,uC2,.10)*.62*om:uC3*.74*om;k+=uC2*.26*exp(-t*7.)*lampe;
    float2 f=abs(float2(x,t-.40));if(f.x<.0045&&f.y<.018){k=uC2*.85;so=true;}
    if(t>.955&&abs(x)<.013)k=uC1*.10;
    c=lerp(c,k*uI,m);g=so?(om>.5?21.:7.):(om>.62?8.:om>.44?7.:om>.30?21.:18.);if(f.x<.0045&&f.y<.018)g=24.;}}
  float2 b=float2(abs(x),p.y-yt+.004);if(b.x<.046&&abs(b.y)<.0062){c=lerp(uC3,uC2,.35)*(x<0.?.85:.55);g=22.;}
  if(b.x<.042&&b.y<-.006&&b.y>-.0175){c=lerp(c,uC1*.8,.55);g=18.;}
  // lanterne
  if(abs(x)<.0225&&p.y<yt-.009&&p.y>PHY-.0225){float k=1.-.35*pow(abs(x)/.0225,2.);c=lerp(uC2,float3(1.,.93,.76),.62*k)*k*lampe;g=abs(x)>.0165?18.:(abs(x)<.006&&abs(p.y-PHY)<.012?17.:11.);}
  float ty=p.y-(PHY-.0225);float tw=.036+ty*.72;if(ty<=.0&&tw>0.&&abs(x)<tw+px){float m=smoothstep(px,-px,abs(x)-tw);c=lerp(c,lerp(uC1,uC3,x<0.?.55:.0)*(x<0.?.62:.36)+uC2*.14*smoothstep(-.02,.0,ty),m);g=ty>-.011?22.:x<-.006?19.:x>.006?20.:27.;}
  if(abs(x)<.0045&&ty<-.046&&ty>-.078){c=uC3*.42;g=18.;}}
 outp(c,g);}
//@lucioles
// sous-bois la nuit, fougères et lucioles
// bruit fixe, léger
float luV(float2 q){int2 i=int2(floor(q));float2 f=frac(q);f=f*f*(3.-2.*f);
 float2 a=h3(int3(i,3)).xy,b=h3(int3(i+int2(1,0),3)).xy,c=h3(int3(i+int2(0,1),3)).xy,d=h3(int3(i+int2(1,1),3)).xy;
 return (lerp(lerp(a.x,b.x,f.x),lerp(c.x,d.x,f.x),f.y)-.5)*1.25;}
float luS(float k,float ph){return sin(TAU*(uT/240.*k+ph));}
float luSol(float x){return .845+.020*luV(float2(x*2.6,3.))+.010*luV(float2(x*8.,6.))-.030*smoothstep(1.25,1.78,x)-.02*smoothstep(.5,0.,x);}
void dessin(){p=pc();float3 H=h3(int3(cell,5));float3 c=0;float g=0.;
 // lucioles : lumière reçue par le décor, noyau dessiné à la fin
 static const float3 LU[18]={float3(1.04,.52,.9),float3(1.13,.60,.7),float3(1.19,.47,1.),float3(1.31,.66,.8),float3(1.36,.40,.6),float3(1.42,.74,1.),float3(1.55,.55,.9),float3(1.60,.70,.7),float3(1.24,.30,.55),float3(1.08,.76,.95),float3(1.52,.34,.5),float3(1.66,.44,.6),float3(.92,.68,.6),float3(.82,.55,.45),float3(.97,.36,.4),float3(.70,.74,.5),float3(.42,.62,.26),float3(.24,.80,.22)};
 float ec=0.,no=0.,di=9.;
 [loop] for(int i=0;i<18;i++){float3 h=h3(int3(i,3,9));float k=3.+floor(h.x*3.99);float a=.035+.035*h.y;
  float2 q=LU[i].xy+a*float2(luS(k,h.x)+.4*luS(k+2.,h.z),.75*luS(k+1.,h.y)+.3*luS(k+3.,h.x));
  float re=luS(15.+floor(h.z*9.99),h.y*3.1);re=.5+.5*re;re=.16+.84*re*re*(3.-2.*re);re*=LU[i].z;
  float2 d=p-q;float r=length(d);if(r<.22){ec+=re*(.75*exp(-r*r/.0005)+.24*exp(-r/.045));
   float2 e=abs(d)/float2(.0125,.0165);float v=min(1.,1.7*saturate(1.12-e.x)*saturate(1.12-e.y))*re;if(v>no)no=v;di=min(di,r/(.2+re));}}
 // clairière
 float2 z=(p-float2(1.24,.50))/float2(.42,.36);float br=nt(p*float2(2.,3.)+float2(luS(1.,.25),luS(1.,0.))*.4,1,3);
 float cl=exp(-dot(z,z)*.95)*(1.+.08*luS(4.,.1))*(.92+.30*br);
 float fe=luV(p*float2(7.,9.))+.6*luV(p*float2(17.,21.));
 float l=.02+.34*cl*(.86+.22*fe);c=lerp(float3(.04,.17,.09),lerp(uC1,float3(.40,.78,.36),.6),cl)*(.14+l*2.2);
 g=l<.05?(H.x<.14?13.:0.):l<.12?(H.x<.5?12.:13.):l<.24?12.:14.;
 // troncs : lointains puis moyens puis les deux du cadre
 static const float4 TR[13]={float4(.905,.012,.02,.0),float4(1.045,.014,-.03,.0),float4(1.125,.010,.015,.0),float4(1.205,.013,.03,.0),float4(1.325,.011,-.02,.0),float4(1.400,.015,.02,.0),float4(1.575,.012,-.03,.0),float4(.560,.016,.03,.0),float4(.985,.026,.035,1.),float4(1.262,.033,-.045,1.),float4(1.480,.029,.030,1.),float4(1.715,.088,-.05,2.),float4(.030,.062,.04,2.)};
 float so=luSol(p.x);
 [loop] for(int t=0;t<13;t++){float4 T=TR[t];float hb=saturate((so-p.y)/.8);float pa=smoothstep(.16,.0,hb);
  float x=p.x-T.x-T.z*hb-.010*T.w*sin(p.y*7.+T.x*9.);float w=T.y*(1.-.18*hb)*(1.+1.15*pa*pa*(T.w>0.?1.:.3));
  if(abs(x)>w+.006)continue;float m=smoothstep(.005,-.004,abs(x)-w);float u=x/w;
  float fo=T.w<.5?.62:T.w<1.5?.94:1.;float3 k;float gg;
  if(T.w<.5){k=float3(.05,.14,.06)*(.5+.9*cl);gg=H.x<.35?18.:0.;}
  else{float ri=luV(float2(x*62.+T.x*9.,p.y*7.));float cote=p.x<1.24?1.:-1.;float ar=smoothstep(.25,1.,u*cote);
   k=uC3*(.16+.42*max(ri+.1,0.))+uC1*(1.1*ar*cl+.14*ar);k*=T.x<.5?.40:1.;
   float mo=smoothstep(.0,.35,luV(p*float2(11.,6.)+T.x)+pa*.5-.15)*smoothstep(.5,.0,hb);k+=uC1*.40*mo*(T.x<.5?.3:1.);
   gg=mo>.5?(H.x>.5?7.:26.):ri>.08?18.:H.x<.4?14.:(H.x<.7?25.:18.);}
  c=lerp(c,k,m*fo);if(m>.5)g=gg;}
 // feuillage sombre en haut
 {float fo=.075+.060*luV(float2(p.x*3.2,1.))+.030*luV(float2(p.x*11.,4.))+.10*smoothstep(1.3,1.78,p.x)+.02*luS(8.,p.x*.4)*.3;
  if(p.y<fo){float m=smoothstep(0.,.02,fo-p.y);float f=luV(p*float2(24.,28.));c=lerp(c,uC1*(.20+.42*max(f,0.)+.45*smoothstep(.03,.0,fo-p.y)*cl)*lerp(.4,1.,smoothstep(.4,1.,p.x)),m);g=f>.1?7.:(H.x>.5?26.:16.);}}
 // sol moussu
 if(p.y>so){float d=p.y-so;float f=luV(p*float2(12.,26.))+.5*luV(p*float2(31.,50.));float ar=smoothstep(.022,.0,d);
  float k=.10+.11*max(f,0.)+.24*ar*(.3+cl)+.20*exp(-dot((p-float2(1.24,.88))*float2(2.,7.),(p-float2(1.24,.88))*float2(2.,7.)));k*=lerp(.36,1.,smoothstep(.40,1.35,p.x));
  c=lerp(uC3,uC1,smoothstep(-.25,.2,f+ar))*k*2.4;g=ar>.5?27.:f>.2?7.:f>0.?26.:(H.x>.5?1.:13.);}
 // fougères : la courbe est suivie en coordonnées polaires autour du pied
 static const float4 FO[6]={float4(1.40,.93,.20,.75),float4(1.10,.955,.23,.9),float4(1.60,.965,.29,1.),float4(1.30,1.01,.20,1.),float4(.16,1.00,.21,.28),float4(1.78,.93,.22,.9)};
 [loop] for(int f=0;f<6;f++){float4 F=FO[f];float2 q=p-F.xy;float r=length(q);if(r>F.z*1.12||r<.004||q.y>.05)continue;float an=atan2(q.x,-q.y);
  [loop] for(int s=0;s<7;s++){float b=(float(s)-3.)/3.;float h=frac(float(s)*.618+float(f)*.37);float ln=F.z*(.80+.28*h);float v=r/ln;if(v>1.)continue;
   float a=b*.95+.10*(h-.5)+(b*.75+.12*(h-.5))*v*v+.075*v*v*luS(17.+float(im(s,3)),h);
   float la=(an-a)*r;float lw=ln*.20*pow(1.-v,.75)*smoothstep(.02,.26,v);float al=abs(la);if(al>lw+.008)continue;
   float fr=frac(v*ln/.0245-al*24.);float fl=smoothstep(.0,.25,fr)*smoothstep(.85,.55,fr);
   float ti=smoothstep(.0072,.002,al);float m=max(ti,fl*smoothstep(lw+.004,lw-.006,al));if(m<.12)continue;
   float li=(.42+.62*v+.25*(1.-abs(b)))*F.w;float3 k=lerp(uC1,float3(.50,.78,.26),.30*v+.25*ti)*li*(.75+.5*cl);
   c=lerp(c*(1.-.75*m),k,m);float di2=a+(la>0.?.75:-.75);g=ti>.5?(abs(a)<.35?18.:a>0.?19.:20.):(abs(di2)>1.25?2.:di2>0.?19.:20.);if(v>.88)g=27.;}
 }
 // la lumière des lucioles
 c+=c*ec*1.1+uC2*float3(.95,.80,.5)*ec*.62;
 if(g==0.&&ec>.05)g=12.;if(ec>.16&&g<14.&&g!=2.)g=ec>.34?14.:12.;
 if(no>.05){c=lerp(c,lerp(uC2,float3(1.,.98,.80),.6*no)*saturate(.40+no*1.2)*uI,saturate(no*3.));if(no>.12)g=no>.55?17.:no>.28?16.:15.;}
 outp(c,g);}
//@dunes
// grandes dunes au crépuscule, lumière rasante venue de la droite
float duS(float k,float ph){return sin(TAU*(uT/240.*k+ph));}
void dessin(){p=pc();float3 H=h3(int3(cell,5));float jour=1.+.06*duS(2.,.1);
 // ciel
 float ho=.50;float2 z=(p-float2(1.42,.50))/float2(1.15,.27);
 float ci=exp(-dot(z,z));float fil=nt(float2(p.x*1.1+.5*duS(1.,.0),p.y*13.+.3*duS(1.,.25)),1,4);
 ci*=.86+.34*fil;float l=.018+.44*ci*jour+(H.y-.5)*.018;
 float3 c=lerp(float3(.14,.06,.21),lerp(uC3*1.3,uC1,.62),saturate(ci*1.15))*(.50+1.10*l)*lerp(.60,1.,smoothstep(.3,1.2,p.x));
 float g=l<.045?(H.x<.07?13.:0.):l<.12?(H.x<.6?12.:13.):l<.22?12.:l<.33?2.:3.;
 // dunes : sommet x,y ; pente gauche, pente droite  |  hauteur, largeur, amplitude du S, dérive de l'arête
 static const float4 DA[5]={float4(.800,.500,.24,.22),float4(1.66,.470,.24,.20),float4(1.300,.420,.36,.30),float4(.50,.690,.42,.40),float4(1.560,.590,.50,.36)};
 static const float4 DB[5]={float4(.075,.03,.0,.9),float4(.070,.05,.3,.5),float4(.250,.065,.10,1.05),float4(.200,.07,.5,1.7),float4(.440,.10,.15,1.55)};
 float voile=0.;
 [loop] for(int i=0;i<5;i++){float4 A=DA[i],B=DB[i];float dx=p.x-A.x;float s=dx<0.?A.z:A.w;
  float cr=A.y+B.x*(1.-exp(-abs(dx)/s))*(1.+.25*abs(dx))+.006*st(float2(p.x*3.1+float(i)*4.,7.))*saturate(abs(dx)*6.);
  float d=p.y-cr;float px=.0065;
  // sable soufflé depuis la crête, vers la gauche
  if(i==2||i==4){float av=smoothstep(.02,-.05,dx)*smoothstep(-.50,-.12,dx);float dd=-d;if(dd>0.&&dd<.11&&av>0.){
    float n=nt(float2(p.x*7.+dd*9.,dd*26.+p.x*4.),3,20+i)+.6*nt(float2(p.x*15.,dd*50.),4,30+i);
    float v=av*exp(-dd/.026)*saturate(.40+1.1*n);voile=max(voile,v);}}
  if(d<-px)continue;float m=smoothstep(-px,px,d);voile*=1.-m;float y=max(d,0.);
  float pf=float(i)/4.;// profondeur : 0 loin, 1 près
  // l'arête serpente du sommet vers nous
  float yy=max(p.y-A.y,0.);float ar=A.x-B.w*yy*(.55+.9*yy)+B.z*0.+B.y*sin(yy*(i>2?11.:15.)+B.z*4.)*smoothstep(0.,.10,yy)*(.6+yy);
  float e=p.x-ar;float li=smoothstep(-.007,.007,e);
  // versant éclairé
  float w=st(p*float2(2.6,4.2)+float(i)*3.);float ph=(p.y*1.0+.16*p.x+.045*w-.10*exp(-abs(e)*3.))*lerp(26.,17.,pf)*(1.-.35*yy);
  float ri=sin(TAU*(ph+uT/30.));float rv=smoothstep(.03,.12,e)*smoothstep(.02,.10,y);
  float ec=(.45+.50*exp(-max(e,0.)/.13)+.16*exp(-y/.05))*lerp(.42,1.,pf*1.15>1.?1.:pf*1.15);
  ec*=(1.+.17*ri*rv)*(1.-.42*smoothstep(.10,.52,yy))*(.93+.16*w);
  float ch=smoothstep(.55,1.15,p.x);
  float3 kl=lerp(lerp(uC3,uC1,smoothstep(.12,.42,ec)),uC2,smoothstep(.48,.92,ec))*(.22+.86*ec)*jour;
  // versant à l'ombre
  float om=(.05+.17*exp(-y/.07)*(.5+.5*ch)+.05*max(w,0.)+.11*exp(-max(-e,0.)/.035))*(1.-.55*smoothstep(.12,.5,yy))*lerp(.8,1.,pf);
  float3 ks=lerp(uC3*.9,uC3*1.25+uC1*.16,saturate(om*3.))*(.30+2.9*om);
  kl=lerp(lerp(uC3,uC1,.25)*(.25+1.1*ec),kl,ch);float cg=lerp(.34,1.,ch);float3 k=lerp(ks*lerp(.55,1.,ch),kl*cg,li);
  float fr=smoothstep(.013,.0,y)*(dx>0.?1.:.35)+smoothstep(.013,.0,abs(e))*smoothstep(.0,.02,yy)*.8;
  k+=lerp(uC1,uC2,.7)*fr*.42*lerp(.35,1.,pf)*cg*jour;
  c=lerp(c,k*uI,m);float L=max(k.r,k.g);
  float qe=ec+(H.x-.5)*.10;
  if(li>.5)g=rv>.5&&ri>.45?(H.x>.3?3.:2.):qe>.78?8.:qe>.62?7.:qe>.46?6.:qe>.30?15.:14.;
  else g=om>.20?14.:om>.11?(H.x<.7?13.:26.):om>.07?(H.x<.5?1.:0.):(H.x<.16?13.:0.);
  if(fr>.45&&L>.12)g=L>.45?22.:3.;}
 c+=lerp(uC1,uC2,.55)*voile*.62*jour;if(voile>.07)g=voile>.42?3.:voile>.20?2.:(H.x>.5?12.:25.);
 // grains portés par le vent
 [loop] for(int j=0;j<12;j++){float3 h=h3(int3(j,8,31));float a=frac(uT/(h.z>.5?24.:30.)+h.x);
  float2 q=float2(lerp(.85,1.78,h.y)-.27*a,.40+.34*h.z+.02*sin(TAU*(a+h.x))-.03*a);
  float2 d=abs(p-q)/float2(.0078,.0115);float v=saturate(1.-d.x)*saturate(1.-d.y)*sin(3.14159*a);if(v>.05){c+=uC2*v*.55;g=12.;}}
 outp(c,g);}
