//! The picture of a hole, with OpenGL ES 3 inside the render pass wlroots has open.
//!
//! The hole is printed: one letter and one shade in a place, on the grid of the eye (native/real-wall), with its
//! letters and its inks. The physics is weighed once for each letter, into a texture with a texel for each, and
//! printed from there: the light of its disc, and below it the wall as its light arrives here.
//!
//! The windows are not. They stay the picture that they were, to the last pixel, on a sheet that is drawn out,
//! goes around the hole in depth, and is hidden, bent and lit by it. What of them is behind the hole is
//! drawn before its letters, and what is in front of it after them.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_float, c_int, c_uint, c_void};
use std::ptr;

use crate::cards::{BENT, EYE, seen};
use crate::geodesic::{self, AROUND, CAUGHT, WIDEST};
use crate::hole::{Body, Hole, Look, Sheet};
use crate::kerr::{self, WARP};
use crate::pair;
use crate::tide::{HIGH, MOMENTS, WIDE};
use real_wall::glyphs::{HEIGHT, RAMP, WIDTH};
use real_wall::ink::Ink;

#[link(name = "GLESv2")]
unsafe extern "C" {
    fn glActiveTexture(unit: c_uint);
    fn glAttachShader(program: c_uint, shader: c_uint);
    fn glBindFramebuffer(target: c_uint, id: c_uint);
    fn glBindTexture(target: c_uint, texture: c_uint);
    fn glBlitFramebuffer(
        x0: c_int,
        y0: c_int,
        x1: c_int,
        y1: c_int,
        a0: c_int,
        b0: c_int,
        a1: c_int,
        b1: c_int,
        mask: c_uint,
        filter: c_uint,
    );
    fn glCompileShader(shader: c_uint);
    fn glCreateProgram() -> c_uint;
    fn glCreateShader(kind: c_uint) -> c_uint;
    fn glDeleteFramebuffers(n: c_int, ids: *const c_uint);
    fn glDeleteProgram(program: c_uint);
    fn glDeleteShader(shader: c_uint);
    fn glDeleteTextures(n: c_int, textures: *const c_uint);
    fn glDisable(what: c_uint);
    fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);
    fn glEnable(what: c_uint);
    fn glFramebufferTexture2D(
        target: c_uint,
        attachment: c_uint,
        kind: c_uint,
        texture: c_uint,
        level: c_int,
    );
    fn glGenFramebuffers(n: c_int, ids: *mut c_uint);
    fn glGenTextures(n: c_int, textures: *mut c_uint);
    fn glGenerateMipmap(target: c_uint);
    fn glGetIntegerv(what: c_uint, value: *mut c_int);
    fn glGetProgramiv(program: c_uint, what: c_uint, value: *mut c_int);
    fn glGetShaderInfoLog(shader: c_uint, most: c_int, length: *mut c_int, text: *mut c_char);
    fn glGetUniformLocation(program: c_uint, name: *const c_char) -> c_int;
    fn glLinkProgram(program: c_uint);
    fn glPixelStorei(what: c_uint, value: c_int);
    fn glScissor(x: c_int, y: c_int, width: c_int, height: c_int);
    fn glShaderSource(
        shader: c_uint,
        count: c_int,
        text: *const *const c_char,
        length: *const c_int,
    );
    fn glTexImage2D(
        target: c_uint,
        level: c_int,
        internal: c_int,
        width: c_int,
        height: c_int,
        border: c_int,
        format: c_uint,
        kind: c_uint,
        px: *const c_void,
    );
    fn glTexImage3D(
        target: c_uint,
        level: c_int,
        internal: c_int,
        width: c_int,
        height: c_int,
        depth: c_int,
        border: c_int,
        format: c_uint,
        kind: c_uint,
        px: *const c_void,
    );
    fn glTexParameteri(target: c_uint, what: c_uint, value: c_int);
    fn glUniform1fv(at: c_int, n: c_int, v: *const c_float);
    fn glUniform1f(at: c_int, x: c_float);
    fn glUniform1i(at: c_int, x: c_int);
    fn glUniform2f(at: c_int, x: c_float, y: c_float);
    fn glUniform3f(at: c_int, x: c_float, y: c_float, z: c_float);
    fn glUniform2fv(at: c_int, n: c_int, v: *const c_float);
    fn glUniform3fv(at: c_int, n: c_int, v: *const c_float);
    fn glUniform4fv(at: c_int, n: c_int, v: *const c_float);
    fn glUniform4f(at: c_int, x: c_float, y: c_float, z: c_float, w: c_float);
    fn glUseProgram(program: c_uint);
    fn glViewport(x: c_int, y: c_int, width: c_int, height: c_int);
}

const TRIANGLE_STRIP: c_uint = 0x0005;
const VIEWPORT: c_uint = 0x0BA2;
const BLEND: c_uint = 0x0BE2;
const SCISSOR_TEST: c_uint = 0x0C11;
const UNPACK_ALIGNMENT: c_uint = 0x0CF5;
const TEXTURE_2D: c_uint = 0x0DE1;
const BYTE: c_uint = 0x1401;
const FLOAT: c_uint = 0x1406;
const RED: c_uint = 0x1903;
const RGBA: c_uint = 0x1908;
const NEAREST: c_int = 0x2600;
const LINEAR: c_int = 0x2601;
const MIPMAPS: c_int = 0x2703;
const MAG_FILTER: c_uint = 0x2800;
const MIN_FILTER: c_uint = 0x2801;
const MAX_LEVEL: c_uint = 0x813D;
const WRAP_S: c_uint = 0x2802;
const WRAP_T: c_uint = 0x2803;
const REPEAT: c_int = 0x2901;
const COLOR_BUFFER: c_uint = 0x4000;
const RGBA8: c_int = 0x8058;
const TEXTURE_3D: c_uint = 0x806F;
const WRAP_R: c_uint = 0x8072;
const CLAMP: c_int = 0x812F;
const RG: c_uint = 0x8227;
const R8: c_int = 0x8229;
const RG32UI: c_int = 0x823C;
const RG_INTEGER: c_uint = 0x8228;
const UNSIGNED: c_uint = 0x1405;
const RGB16F: c_int = 0x881B;
const RGB: c_uint = 0x1907;
const TRIANGLES: c_uint = 4;
const ANISOTROPY: c_uint = 0x84FE;
const RG16F: c_int = 0x822F;
const TEXTURE0: c_uint = 0x84C0;
const FRAGMENT_SHADER: c_uint = 0x8B30;
const VERTEX_SHADER: c_uint = 0x8B31;
const LINK_STATUS: c_uint = 0x8B82;
const DRAW_BINDING: c_uint = 0x8CA6;
const READ_BINDING: c_uint = 0x8CAA;
const READ_FRAMEBUFFER: c_uint = 0x8CA8;
const DRAW_FRAMEBUFFER: c_uint = 0x8CA9;
const COLOR_ATTACHMENT: c_uint = 0x8CE0;

/// Where the output is in the buffer, in whole pixels: the image of its corner and of a step to the
/// right and down. Anything but the identity is a turned or mirrored output.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub width: i32,
    pub height: i32,
    pub origin: [i32; 2],
    pub right: [i32; 2],
    pub down: [i32; 2],
}

/// The side of the picture of the dust.
const DUST: usize = 256;
/// Windows that stand near a hole and are bent as they are, not printed.
const STANDING: usize = 24;
/// Meshes across and down a sheet, two triangles each.
const MESH: [i32; 2] = [60, 42];

/// Where a knot of the sheet has gone: a smooth curve through the net of `tide`.
macro_rules! moved {
    () => {
        "uniform highp sampler3D flow;uniform float time;
vec3 moved(vec2 q){
 vec3 n=vec3(textureSize(flow,0));vec2 f=clamp(q,0.,1.)*(n.xy-3.),i=min(floor(f),n.xy-4.),x=f-i,y=1.-x;
 vec2 w0=y*y*y/6.,w1=(4.-6.*x*x+3.*x*x*x)/6.,w3=x*x*x/6.,g0=w0+w1,g1=1.-g0;
 vec2 lo=i+.5+w1/g0,hi=i+2.5+w3/g1;float z=(clamp(time,0.,1.)*(n.z-1.)+.5)/n.z;
#define KNOT(X,Y) textureLod(flow,vec3((X)/n.x,(Y)/n.y,z),0.).xyz
 return (KNOT(lo.x,lo.y)*g0.x+KNOT(hi.x,lo.y)*g1.x)*g0.y+(KNOT(lo.x,hi.y)*g0.x+KNOT(hi.x,hi.y)*g1.x)*g1.y;}
"
    };
}

/// From where the light comes that is seen beside the holes. There is one, or two that go around each other: then the
/// nearer one is the first, and what the farther one sends passes it. `take` picks the one that is spoken of; `e` is
/// the direction from its middle, up being up, and what is called `far` and `b` is in its radii.
macro_rules! bent {
    () => {
        "uniform sampler2D paths;uniform vec4 shape,holes[2],looks[2],more[2],ripple;uniform vec2 waves[WAVES];uniform int pair;uniform float joined,swell;
const float PI=3.14159265;
vec2 spot,pole,tow,quake;float size,deep,wide,depth;
void take(int i){spot=holes[i].xy;size=holes[i].z;deep=holes[i].w;wide=looks[i].x;depth=looks[i].y;pole=looks[i].zw;tow=more[i].xy;quake=more[i].zw;}
float row(float b){float s=b<CAUGHT?-sqrt((CAUGHT-b)/CAUGHT):sqrt((b-CAUGHT)/(WIDEST-CAUGHT));
 return ((.5+.5*s)*(ROWS-1.)+.5)/ROWS;}
/* The shadow of a hole that spins is flat where it comes towards us. Its outline is Kerr's, and so is how that
 * fades far out: a ray there passes it as one farther out, or nearer, would if it stood. The other one pulls it out
 * of round, and so does its own ringing. */
float edge(vec2 e){float s=dot(e,vec2(-pole.y,pole.x));return mix(CAUGHT,shape.x+s*(shape.y+s*(shape.z+s*shape.w)),depth)+CAUGHT*dot(quake,vec2(e.x*e.x-e.y*e.y,2.*e.x*e.y));}
/* Where the fields of both hold it, light is lost that would have passed either: shadows reach out for each other, and
 * become one. On the line where both pull alike this is the same for both. `mine` is 0 on the side of the other. */
float joint(int i,vec2 o,float far,out float mine){
 mine=1.;if(pair<2||joined<=0.)return far;
 int k=1-i;float a=distance(o,holes[i].xy)/holes[i].z,b=max(distance(o,holes[k].xy)/holes[k].z,1e-3),w=a/b;
 if(w>1.){mine=1.-joined;w=1./w;}
 return far*mix(1.,pow(1.+w*w*w,-.33333),joined*smoothstep(2.1,1.35,far/CAUGHT));}
float pass(float far,float cut){return far<cut?far*CAUGHT/cut:far+CAUGHT-cut;}
/* The wall is behind the hole. What comes from beside the hole or from our side is dark (z). And space
 * itself goes around with it. */
vec3 source(vec2 e,float far,float b){
 if(b<CAUGHT)return vec3(0.);
 float on=depth*(1.-smoothstep(.55*wide,wide,far)),turned=texture(paths,vec2(.5/STEPS,row(min(b,WIDEST)))).g*on;
 float from=far-8.*tan(min(turned,1.45)),drag=2.1*on/(b*b),sd=sin(drag),cd=cos(drag);
 return vec3(vec2(e.x*cd-e.y*sd,e.x*sd+e.y*cd)*clamp(from,-wide,wide),1.-smoothstep(1.05,1.42,turned));}
/* By how much the first one moves what the second sends: a thin lens. Right behind it that is a ring (Einstein). */
vec2 thin(int i,vec2 e,float far){
 float d=i==0&&pair>1?max(holes[0].w-holes[1].w,0.):0.;return vec2(-e.x,e.y)*min(2.*d/far,2.5*far*size)*depth*(1.-joined)*(1.-smoothstep(.55*wide,wide,far));}
/* Waves in space itself, which stretch it one way and press it the other as they go by: how far that moves what is
 * at `o`, and how high the wave is there. */
vec3 wave(vec2 o){
 if(ripple.w<=0.)return vec3(0.);
 vec2 d=o-ripple.xy;float r=max(length(d),1.),t=r/ripple.z;if(r>=ripple.w||t>=float(WAVES-1))return vec3(0.);
 int i=int(t);vec2 w=mix(waves[i],waves[i+1],fract(t)),e=d/r;
 float h=dot(w,vec2(e.x*e.x-e.y*e.y,2.*e.x*e.y))*smoothstep(ripple.w,.5*ripple.w,r)*smoothstep(0.,4.*ripple.z,r);
 return vec3(e*h*swell,h);}
/* The place on the wall that is seen at `o`, how much of its light comes, and how high the wave is. */
vec4 wall(vec2 o){
 vec2 at=o,moved=vec2(0.);float clear=1.,mine;
 for(int i=0;i<pair;i++){
  take(i);vec2 q=(at-spot)/size;q.y=-q.y;float far=max(length(q),1e-3);if(far>=wide)continue;
  vec2 e=q/far;vec3 to=source(e,far,pass(joint(i,o,far,mine),edge(e)));
  moved+=(to.xy-q)*vec2(size,-size);clear*=to.z;if(clear<=0.)break;at+=thin(i,e,far);}
 vec3 w=wave(o);return vec4(o+moved+w.xy,clear,w.z);}
"
    };
}

const WHOLE_VERTEX: &str = "#version 300 es
void main(){gl_Position=vec4(vec2(gl_VertexID&1,gl_VertexID>>1)*4.-1.,0.,1.);}
";

/// The pixels of the output as it is seen, for whatever prints a grid.
const PRINT_VERTEX: &str = "#version 300 es
precision highp float;uniform vec4 axes,box;uniform vec2 origin;out vec2 q;
void main(){q=mix(box.xy,box.zw,vec2(gl_VertexID&1,gl_VertexID>>1));gl_Position=vec4(origin+axes.xy*q.x+axes.zw*q.y,0.,1.);}
";

/// What there is to print in each place of the eye's letters: x of the wall behind, y of the hole. Each is a
/// colour and a code. For the wall 0 is to leave what is there, 64 what only a wave moves and 65 a window that stands there, which are bent pixel
/// by pixel, and else it is the letter in the ramp of the eye, with 128 on the ground, with 32 on the dark of the hole.
/// For the hole the letter is in the low half, and in the high one how much is hidden by it.
///
/// The disc has a body. A ray is followed along its bent path, in strides as long as the disc is away, and in
/// short ones through it: what is thick there hides what is behind, and is lit from the middle.
const WEIGH_FRAGMENT: &str = concat!(
    "#version 300 es
precision highp float;precision highp int;
uniform sampler2D behind,dust;uniform vec4 step_,part,acts[2],mates[2];uniform vec2 middle,first,cell;
uniform vec3 warp[2*TILTS],arms[2],ground,night,ash,blood;uniform float inked[15];uniform vec4 windows[STANDING];uniform int many;
uniform float seconds,beat,snap;uniform vec4 tied[2];uniform vec2 ends;
out highp uvec2 result;
",
    bent!(),
    "const float TAU=6.2831853,SPEED=21.;
int which;vec3 arm;vec4 mate;float disc,glow,jet,stream;
void pick(int i){take(i);which=i*TILTS;arm=arms[i];mate=mates[i];disc=acts[i].x;glow=acts[i].y;jet=acts[i].z;stream=acts[i].w;}
float cloud(vec2 q,float far){return textureLod(dust,q,far).r;}
vec3 axis(float r){float x=clamp((r-TILT0)/TILT1,0.,float(TILTS-1)-.001);int i=int(x);return normalize(mix(warp[which+i],warp[which+i+1],x-float(i)));}
/* Turns a second of what orbits there. */
float rate(float r){return .11254*SPEED*pow(r,-1.5);}
void through(vec2 q,vec2 e,float b,float start,inout vec2 light,inout float open){
 float away=length(mate.xyz),rim=max(disc+1.2,stream>.01?min(1.75*away,12.5):0.),y=row(min(b,WIDEST));if(b>rim+.5)return;b=max(b,.06);
 float from=asin(min(b/(rim+.6),1.)),phi=from+start;
 float end=min(PI-from+texture(paths,vec2(.5/STEPS,y)).g,7.4);
 for(int i=0;i<60;i++){
  if(phi>end||open<.04)break;
  float u=texture(paths,vec2((phi/AROUND*(STEPS-1.)+.5)/STEPS,y)).r;if(u>.56)break;
  float r=1./max(u,.03);vec3 to=vec3(sin(phi)*e,cos(phi));
/* The outer parts are late when the hole moves. */
  float late=smoothstep(2.4,8.,r);to.xy-=tow*late*late/r;
  vec3 n=axis(r);float h=dot(to,n),H=.042+.0085*r,over=abs(h)-2.3*H;
/* The length of its path for each radian: a ray to the middle goes far in a small one. */
  float pace=sqrt(1./(b*b)+u*u*u)*r*r;
  if(r>rim||over>0.){phi+=min(r*max(over*.62,.06)/pace,.16);continue;}
  float ds=.6*H*r;phi+=ds/pace;
  vec3 a=normalize(arm-n*dot(arm,n)),c=cross(n,a);
  float turn=atan(dot(to,c),dot(to,a))/TAU,v=log2(r),lod=max(log2(130.*cell.x/(size*r)),0.);
/* Torn at the rim. */
  float rag=cloud(vec2((turn-rate(6.5)*seconds)*2.,.31),lod)-.5,out_=disc+3.*rag*clamp((disc-1.6)/2.,0.,1.);
  float high=exp(-h*h/(H*H)),body=smoothstep(1.95,2.45,r)*smoothstep(out_,out_-.34*disc,r)*high,flood=0.;
/* What the other one loses streams over to this one, ahead of it, and what is flung away trails behind: one spiral
 * through it. Where it is itself there is room for it. */
  if(stream>.01){
   float off=fract(turn-atan(dot(mate.xyz,c),dot(mate.xyz,a))/TAU-.25*log(away/r)+.5)-.5,wd=.050+.045*smoothstep(away,.4*away,r);
   flood=stream*exp(-off*off/(wd*wd))*high*smoothstep(1.9,2.5,r)*smoothstep(rim,.62*rim,r);
   body=max(body,flood)*smoothstep(.9,1.7,distance(to*r,mate.xyz)/mate.w);}
  if(body<.01)continue;
/* It turns as Kepler has it, which winds up whatever is drawn on it: two layers, each new when it is not seen. */
  float turned=rate(r),t=seconds/1.7,m=0.,inner=0.;
  for(int k=0;k<2;k++){float f=fract(t+.5*float(k)),w=1.-abs(2.*f-1.),s=floor(t+.5*float(k));
   vec2 o=vec2((turn-turned*f*1.7)*2.+.37*s+.29*float(which),v*1.55+.35*h/H*.12+.61*s+.5*float(k));
   m+=w*cloud(o,lod);inner+=w*cloud(o-vec2(.012,.075),lod);}
  float meat=smoothstep(.30,.74,m);
/* Lumps of it are lit on the side of the hole, and dark on the other. */
  float relief=clamp(.62+(m-inner)*5.,.12,1.7);
/* Two arms, a wave that goes around in it. */
  float arms=.5+.5*cos(TAU*2.*(turn-rate(4.2)*seconds)+5.2*v);
  float omega=.70711*pow(r,-1.5);
/* The energy of light from there, to that of the same light where it was sent: gravity takes some, and what comes
 * towards us at half the speed of light gives some. Exact, for circles. */
  float g=sqrt(max(1.-1.5/r,.04))/(1.-omega*(n.x*q.y-n.y*q.x));
  float flux=pow(2.8/r,1.15),pulse=r-mix(11.,1.5,beat);pulse=exp(-pulse*pulse*.6);
  float tau=body*(.16+1.9*meat+.5*arms+1.6*flood)*ds/(r*H)*1.05,took=1.-exp(-tau);
  float lit=(.16+1.50*meat*relief+.50*arms*meat)*pow(flux,1.25)*pow(g,1.7)*2.6*pow(glow,.6)+.6*pulse*meat*g+flood*(.9+2.6*meat*relief)*g;
  float warm=pow(flux,.55)*pow(g,1.05)*(.88+.34*relief)+.16*pulse+.34*flood;
  light+=open*took*lit*vec2(1.,warm);open*=1.-took;}}
vec3 under(vec2 o,float lod){o-=first;vec2 b=middle+step_.xy*o.x+step_.zw*o.y;
 return textureLod(behind,(b-part.xy)/part.zw,lod).rgb;}
/* The five inks of the eye, from ash through flesh to blood that dries. */
vec3 tint(float hot){return hot>.94?ash:hot>.80?mix(ash,blood,.333):hot>.66?mix(ash,blood,.667):hot>.34?blood:mix(night,blood,.62);}
bool window(vec2 o){for(int i=0;i<many;i++){vec4 v=windows[i];if(all(greaterThan(o,v.xy-cell))&&all(lessThan(o,v.xy+v.zw+cell)))return true;}return false;}
/* The sinew between the two: three strands wound around each other along a curve, thin in the middle, along which the blood goes in
 * lumps. How thick it is there, how bright, and how warm. */
vec3 sinew(vec2 p){
 if(tied[1].z<=0.)return vec3(0.);
 vec2 a=tied[0].xy,c=tied[0].zw,b=tied[1].xy;float thick=tied[1].z,most=4.*thick;
 if(any(lessThan(p,min(min(a,b),c)-most))||any(greaterThan(p,max(max(a,b),c)+most)))return vec3(0.);
 float t=0.,best=1e12;for(int i=0;i<=14;i++){float s=float(i)/14.;vec2 q=mix(mix(a,c,s),mix(c,b,s),s)-p;float d=dot(q,q);if(d<best){best=d;t=s;}}
 vec2 u=c-a,v=a-2.*c+b;for(int i=0;i<3;i++){vec2 q=a+2.*t*u+t*t*v-p,g=2.*(u+t*v);t=clamp(t-dot(q,g)/max(dot(g,g)+dot(q,2.*v),1.),0.,1.);}
 vec2 q=a+2.*t*u+t*t*v,g=normalize(u+t*v+vec2(1e-4,0.));float off=dot(p-q,vec2(-g.y,g.x)),past=length(p-q);
 float span=length(b-a)+.001,mid=2.*t-1.,open=.62*snap,edge=abs(t-.54);
 if(distance(p,a)<.96*ends.x||distance(p,b)<.96*ends.y)return vec3(0.);
 float flow=t*span/(5.*thick)-seconds*2.6*tied[1].w,lump=pow(.5+.5*sin(flow*1.9),4.);
 float w=thick*(.46+1.05*mid*mid+.34*lump)*(snap>0.?smoothstep(open,open+.16,edge+.02):1.);
 if(w<.5||past>min(w*2.2,abs(off)+1.5))return vec3(0.);
 float body=0.,lit=0.;for(int k=0;k<3;k++){float turn=t*span/(3.4*thick)+2.0944*float(k)+seconds*1.7,o=off/w-.62*sin(turn),d=exp(-o*o*5.5);
  body=max(body,d);lit+=d*(.42+.58*cos(turn));}
 float grain=cloud(vec2(off/(9.*thick)+.3,flow*.09),0.);
 return vec3(clamp(body*(.7+.9*grain),0.,1.),max(lit,0.)*(.75+1.1*grain)+.9*lump*body,.42+.40*lump+.20*mid*mid+.16*max(lit-.7,0.));}
uint pack(vec3 c,int code){uvec3 u=uvec3(clamp(c,0.,1.)*255.+.5);return u.r|u.g<<8|u.b<<16|uint(code)<<24;}
void main(){
 vec2 p=first+(floor(gl_FragCoord.xy)+.5)*cell;bool near=false;result=uvec2(0u);
 for(int i=0;i<pair;i++)near=near||distance(p,holes[i].xy)<holes[i].z*looks[i].x;
/* Only a wave goes through there: the letters stay as they are, and are moved. */
 vec3 rung=wave(p),cord=sinew(p);near=near||cord.x>.03;if(!near){if(length(rung.xy)>.3)result.x=pack(vec3(0.),window(p+rung.xy)?65:64);return;}
 bool day=distance(ground,night)>.05;float held=0.,away=0.,open=0.;
 vec2 light=vec2(0.),from=vec2(0.);vec4 back=vec4(0.);
 for(int i=0;i<6;i++){
  vec2 o=p+cell*vec2(float(i%2)*.5-.25,.333-float(i/2)*.333),at=o,moved=vec2(0.);float clear=1.,seen=1.,mine;
  for(int k=0;k<pair;k++){
   pick(k);vec2 q=(at-spot)/size;q.y=-q.y;float far=max(length(q),1e-3);if(far>=wide)continue;vec2 e=q/far;
   float cut=edge(e),with_=joint(k,o,far,mine),b=pass(with_,cut);
   through(q,e,b,.017*float((i*5)%6)/6.,light,clear);
/* Light that has gone all the way round: a thin ring, at the edge of the shadow. */
   float ring=(with_-cut-.07)/.10,side=dot(e,vec2(-pole.y,pole.x));
   light+=mine*clear*depth*exp(-ring*ring)*(1.9+.7*side)*vec2(1.,1.+.12*side);
/* What it throws out along its axis while it gives something back, wound up by the spin. */
   if(jet>0.){
    float along=dot(q,pole),off=dot(q,vec2(pole.y,-pole.x)),to=abs(along);
    float wd=.26+.10*to,x=off/wd,on=exp(-x*x*1.2)*smoothstep(1.7,3.4,to)*exp(-to*.13)*smoothstep(wide,.6*wide,to);
    float coil=.5+.5*sin(to*2.1-seconds*21.+3.*x*sign(along));
    light+=clear*on*jet*(.25+1.2*coil*coil)*(along>0.?1.:.7)*vec2(1.,.60+.5*coil*on);}
   vec3 to=source(e,far,b);seen*=to.z;moved+=(to.xy-q)*vec2(size,-size);if(b<CAUGHT)break;at+=thin(k,e,far);}
  moved+=wave(o).xy;open+=clear/6.;held+=1.-seen;
  if(seen>0.)back+=seen*vec4(under(o+moved,1.5),1.)/6.;from+=moved/6.;away=max(away,length(moved));}
 light/=6.;light+=open*cord.x*cord.y*1.25*vec2(1.,cord.z);open*=1.-.92*cord.x;float hot=light.y/max(light.x,1e-4),lit=1.-exp(-1.35*light.x),hides=1.-open;
 vec3 d=back.rgb-ground*back.a,most=abs(ash-night);
 float is=max(max(abs(d.r),abs(d.g)),abs(d.b)),full=max(max(most.r,most.g),most.b);
/* The hole: where it hides the wall, or outshines it. By day what glows too little for a letter would be a hole in
 * the picture. There one sees through it. */
 if(lit>(day?.06:.03)&&(hides>.42||lit*.45*full>is)){
  int level=int(ceil(pow(lit,.86)*15.));vec3 c=tint(hot);
  result.y=pack(mix(mix(night,c,.42),c,float(level-1)/14.),level+16*int(min(hides,1.)*15.+.5));}
 else if(held>.5)result.y=pack(night,16*int(min(held,6.)*2.5+.5));
/* The wall behind it. Nothing of it moves: it is left alone. */
 if(back.a>.99&&away<.5&&result.y==0u)return;
 vec2 o=p+from;
/* A wave, and hardly any hole. */
 if(result.y==0u&&held<=0.&&length(from-rung.xy)<1.2&&length(rung.xy)>.3){result.x=pack(vec3(0.),window(o)?65:64);return;}
 if(window(o)){result.x=pack(vec3(0.),65);return;}
/* One letter in a place: that of the hole. */
 if(result.y!=0u){result.x=pack(vec3(0.),128);return;}
 if(back.a>.99&&away<.5*cell.x)return;
 if(is<.012){result.x=pack(vec3(0.),held>3.?32:128);return;}
 int level=0;while(level<14&&inked[level]*full*(.6+.4*float(level)/14.)<is)level++;
 result.x=pack(ground+d/inked[level],level+129);}
"
);

/// One of the two, as `WEIGH_FRAGMENT` has them.
const HOLE_FRAGMENT: &str = concat!(
    "#version 300 es
precision highp float;precision highp int;
uniform highp usampler2D cells;uniform highp sampler2D ramp,behind;uniform vec2 first,cell,middle;uniform vec4 step_,part;
uniform vec3 ground,night;uniform int layer;in vec2 q;out vec4 result;
",
    bent!(),
    "void main(){
 vec2 c=floor((q-first)/cell);uvec2 both=texelFetch(cells,ivec2(c),0).rg;uint what=layer==0?both.x:both.y;int code=int(what>>24);
 if(code==0)discard;
 if(code==64||code==65){
  vec4 to=wall(q);vec2 o=to.xy-first;o=middle+step_.xy*o.x+step_.zw*o.y;
/* Where the wave presses space together the letters of the wall have more light. A window keeps its own. */
  vec3 c=textureLod(behind,(o-part.xy)/part.zw,0.).rgb;if(code==64)c=ground+(c-ground)*(1.+.45*clamp(to.w,-1.,1.));
  result=vec4(mix(night,c,to.z),1.);return;}
 vec4 below=layer==1?vec4(night,1.)*float(code>>4)/15.:vec4((code&32)!=0?night:ground,1.);int level=code&15;
 if(level==0){result=below;return;}
 vec3 ink=vec3(what&255u,what>>8&255u,what>>16&255u)/255.;
 ivec2 in_=ivec2((q-first-c*cell)/cell*vec2(GLYPH));
 result=mix(below,vec4(ink,1.),texelFetch(ramp,ivec2((level-1)*GLYPH.x+in_.x,in_.y),0).r);}
"
);

/// A window in space: on its way (`box` is where it stands, relative to the hole, which floats `hover` before that), or as a card
/// (`pose` is its middle, and how far it is turned). Nearer is larger, and what is behind the hole is seen around it, as its light
/// comes: the ring of Einstein, for a lens that is thin. On the desk that is as `source` has it for what stands there. With `shade`
/// it is the shadow that all this throws on the desk.
const SHEET_VERTEX: &str = concat!(
    "#version 300 es
precision highp float;precision highp int;
uniform vec4 axes,box,pose;uniform vec2 origin,heart,slip;uniform float size,eye,bent,card,lift,hover,shade,wide;uniform vec3 bank;
",
    moved!(),
    "out vec2 uv,beside;out vec3 rel,skin;out float drawn,high;
vec3 at(vec2 q){
 vec2 c=(q-.5)*box.zw;if(card>.5)return vec3(pose.x+c.x*cos(pose.w),pose.y+c.y,pose.z+c.x*sin(pose.w));
 vec3 d=moved(q);return vec3(box.xy+q*box.zw+d.xy,d.z+lift-hover+dot(c,bank.xy)-bank.z*dot(c,c));}
void main(){
 const ivec2 N=ivec2(MESH);int id=gl_VertexID/6,k=gl_VertexID%6;ivec2 c=ivec2(id%N.x,id/N.x);
 c+=ivec2(k==1||k==2||k==4,k==2||k==4||k==5);uv=vec2(c)/vec2(N);
 vec2 e=.35/vec2(N),s=vec2(uv.x>.5?-e.x:e.x,uv.y>.5?-e.y:e.y);
 rel=at(uv);vec3 a=(at(uv+vec2(s.x,0.))-rel)/(s.x*box.z),b=(at(uv+vec2(0.,s.y))-rel)/(s.y*box.w);
 drawn=max(length(a),length(b));skin=cross(a,b);
 high=rel.z+hover;float near=eye/max(eye-high,.2*eye);vec2 p=rel.xy*near;
 float off=max(length(p),1e-3),on=1.-smoothstep(.55*wide,wide,off/size),ring=2.*size*max(-rel.z,0.)*bent*on*on*(hover>0.?8.*size/hover:1.);p*=.5*(off+sqrt(off*off+4.*ring))/off;
 beside=p;
/* What the hole has hold of goes with it, wherever it is; what still lies there does not. */
 float held=smoothstep(.25*size,5.*size,length(vec3(rel.xy-box.xy-uv*box.zw,high)));
 p+=heart+slip*held*exp(-dot(rel,rel)/(100.*size*size));
/* The light comes from above, and a little from the left. */
 if(shade>.5)p=heart+rel.xy+slip*held*exp(-dot(rel,rel)/(100.*size*size))+vec2(.16,.30)*high;
 gl_Position=vec4(origin+axes.xy*p.x+axes.zw*p.y,0.,1.);}
"
);
/// The picture as it is. The hole lights it, gravity reddens and darkens what is near, and where it is drawn out too
/// far it tears, along the way that it goes.
const SHEET_FRAGMENT: &str = "#version 300 es
precision highp float;
uniform sampler2D shot,dust;uniform vec4 box;uniform vec3 night,ash,blood,rim;uniform vec2 grain;
uniform float size,girth,side,time,card,frame,there,dim,shade;
in vec2 uv,beside;in vec3 rel,skin;in float drawn,high;out vec4 result;
void main(){
/* The nearer a shadow is to what throws it the darker it is, and what is drawn out lets light through. */
 if(shade>.5){float a=smoothstep(1.,14.,high)*smoothstep(1300.,60.,high)*min(1.,2.6/drawn)*.72*there;result=vec4(night*a,a);return;}
/* What falls in rides on the disc, on our side of it: only the shadow hides it. */
 bool hidden=rel.z<0.&&(card>.5||length(beside)<2.66*size);if(hidden!=(side<0.))discard;
 vec2 w=max(fwidth(uv),1e-6),in_=min(uv,1.-uv)/w;float a=clamp(min(in_.x,in_.y)+.5,0.,1.)*there;
 vec4 c=texture(shot,uv);float far=max(length(rel)/girth,1e-3),on=card>.5?0.:smoothstep(1.,26.,high+.5*length(beside-rel.xy));
/* From the side it catches the light of the hole, or our own; wet, it shines where it is bent towards either. Its back is raw. */
 vec3 n=normalize(skin+vec3(0.,0.,1e-4)),in_dir=-rel/(far*girth);bool back=n.z<0.&&card<.5;if(n.z<0.)n=-n;
 float hits=max(dot(n,in_dir),0.)*smoothstep(18.,3.,far),flat_=mix(1.,.50+.52*n.z*n.z+.70*hits,max(on,.8*card));
 vec3 mid=normalize(in_dir+vec3(0.,0.,1.));float wet=on*pow(max(dot(n,mid),0.),26.)*smoothstep(22.,4.,far);
 vec2 px=uv*box.zw;float across=dot(px,vec2(-grain.y,grain.x)),along=dot(px,grain);
/* Threads, thinner the more it is drawn out, with an edge that glows. */
 float thread=texture(dust,vec2(across/210.,along/1900.)).r,cut=on*smoothstep(1.7,8.,drawn)*.46+on*smoothstep(8.,17.,drawn)*.5+on*smoothstep(5.5,2.3,far)*.12;
 float gone=smoothstep(cut-.05,cut+.02,thread+.0001);a*=cut<=.001?1.:gone;
 float rind=on*smoothstep(cut+.14,cut+.02,thread)*smoothstep(1.4,3.,drawn);
/* Light that climbs out from there: sqrt(1 - r_s/r). */
 float g=sqrt(clamp(1.-1.12/max(far,1.13),0.,1.)),hot=on*smoothstep(8.5,2.6,far);
 float lum=dot(c.rgb,vec3(.4,.48,.12));vec3 fire=mix(blood,ash,clamp(.15+.9*lum+.35*rind,0.,1.));
 vec3 hue=c.rgb*flat_+mix(blood,ash,.35)*wet*.30*c.a;
 if(back)hue=mix(hue*.45,blood*(.10+.28*thread)*c.a,.55*on);hue=mix(hue,fire*(.30+1.0*lum)*(.6+.6*flat_)*c.a,.72*hot);hue+=fire*rind*(.35+.55*hot)*c.a;
 hue*=mix(1.,smoothstep(.50,.92,g),max(on,card));
 if(card>.5){vec2 q=uv*box.zw,e=min(q,box.zw-q);hue=mix(night*c.a,hue,dim)+night*(1.-c.a);c.a=1.;if(min(e.x,e.y)<frame)hue=rim*(.55+.45*flat_);}
 result=vec4(min(hue,vec3(c.a)),c.a)*a;}
";

/// The text of a card.
const LABEL_VERTEX: &str = "#version 300 es
precision highp float;
uniform vec4 axes,box;uniform vec2 origin;out vec2 q;
void main(){q=mix(vec2(-4.),box.zw+4.,vec2(gl_VertexID&1,gl_VertexID>>1));vec2 a=box.xy+q;
 gl_Position=vec4(origin+axes.xy*a.x+axes.zw*a.y,0.,1.);}
";
const LABEL_FRAGMENT: &str = "#version 300 es
precision highp float;
uniform sampler2D shot;uniform vec4 box;uniform float there;uniform vec3 rim,night;in vec2 q;out vec4 result;
void main(){bool in_=all(greaterThanEqual(q,vec2(0.)))&&all(lessThan(q,box.zw));
 float on=in_?texture(shot,q/box.zw).r:0.;result=mix(vec4(night*.86,.86),vec4(rim,1.),on)*there;}
";

struct Program {
    id: c_uint,
    /// The uniforms that were asked for, by the address of their name.
    known: RefCell<Vec<(&'static CStr, c_int)>>,
}

impl Program {
    /// SAFETY: a context is current.
    unsafe fn new(vertex: &str, fragment: &str) -> Option<Program> {
        // The numbers of `geodesic` have one home.
        let known = format!(
            "\n#define WIDEST {WIDEST:.6}\n#define CAUGHT {CAUGHT:.9}\n#define AROUND {AROUND:.9}\n#define ROWS {:.1}\n#define STEPS {:.1}\n#define GLYPH ivec2({WIDTH},{HEIGHT})\n#define TILT0 {:.3}\n#define TILT1 {:.3}\n#define TILTS {}\n#define STANDING {STANDING}\n#define MESH {},{}\n#define WAVES {}\n",
            geodesic::ROWS as f64,
            geodesic::STEPS as f64,
            WARP.0,
            WARP.1,
            WARP.2,
            MESH[0],
            MESH[1],
            pair::WAVES,
        );
        // SAFETY: plain GL calls; the strings live through them.
        unsafe {
            let id = glCreateProgram();
            for (kind, text) in [(VERTEX_SHADER, vertex), (FRAGMENT_SHADER, fragment)] {
                let (version, rest) = text.split_once('\n')?;
                let text = format!("{version}{known}{rest}\0");
                let shader = glCreateShader(kind);
                glShaderSource(shader, 1, &text.as_ptr().cast(), ptr::null());
                glCompileShader(shader);
                if cfg!(debug_assertions) || std::env::var_os("BLACK_HOLE_DEBUG").is_some() {
                    let mut log = [0u8; 2048];
                    glGetShaderInfoLog(
                        shader,
                        log.len() as c_int,
                        ptr::null_mut(),
                        log.as_mut_ptr().cast(),
                    );
                    if log[0] != 0 {
                        eprintln!("{}", String::from_utf8_lossy(&log));
                    }
                }
                glAttachShader(id, shader);
                glDeleteShader(shader);
            }
            glLinkProgram(id);
            let mut linked = 0;
            glGetProgramiv(id, LINK_STATUS, &mut linked);
            if linked == 0 {
                glDeleteProgram(id);
                return None;
            }
            Some(Program {
                id,
                known: RefCell::default(),
            })
        }
    }

    /// Where a uniform is. GL looks that up by its letters, so each is only asked for once: names are literals, and known by
    /// where they lie.
    fn at(&self, name: &'static CStr) -> c_int {
        let mut known = self.known.borrow_mut();
        if let Some((_, at)) = known.iter().find(|(own, _)| ptr::eq(*own, name)) {
            return *at;
        }
        // SAFETY: a plain GL call; a program only exists while a context does.
        let at = unsafe { glGetUniformLocation(self.id, name.as_ptr()) };
        known.push((name, at));
        at
    }

    /// SAFETY: a context is current.
    unsafe fn start(&self, view: &Place) {
        let (w, h) = (2.0 / view.width as f32, 2.0 / view.height as f32);
        let [x, y] = view.origin.map(|v| v as f32);
        let ([a, b], [c, d]) = (view.right.map(|v| v as f32), view.down.map(|v| v as f32));
        // SAFETY: plain GL calls.
        unsafe {
            glUseProgram(self.id);
            glUniform4f(self.at(c"axes"), a * w, b * h, c * w, d * h);
            glUniform2f(self.at(c"origin"), x * w - 1.0, y * h - 1.0);
        }
    }

    /// SAFETY: a context is current, and this program is in use.
    unsafe fn set(&self, all: &[(&'static CStr, &[f64])]) {
        for (name, v) in all {
            let at = self.at(name);
            // SAFETY: plain GL calls.
            unsafe {
                match **v {
                    [x] => glUniform1f(at, x as f32),
                    [x, y] => glUniform2f(at, x as f32, y as f32),
                    [x, y, z] => glUniform3f(at, x as f32, y as f32, z as f32),
                    [x, y, z, w] => glUniform4f(at, x as f32, y as f32, z as f32, w as f32),
                    _ => unreachable!("a uniform has one to four numbers"),
                }
            }
        }
    }
}

/// Some numbers of each of the two there can be, as GL takes them.
fn floats<const N: usize>(bodies: &[Body], each: impl Fn(&Body) -> [f64; N]) -> [[f32; N]; 2] {
    let mut all = [[0.0; N]; 2];
    for (to, body) in all.iter_mut().zip(bodies) {
        *to = each(body).map(|v| v as f32);
    }
    all
}

/// What the hole is printed in. On a wall that is brighter than its letters the dark is that of the letters,
/// and the light that of the wall.
#[derive(Clone, Copy)]
struct Inks {
    ground: [f64; 3],
    night: [f64; 3],
    ash: [f64; 3],
    blood: [f64; 3],
}

impl Inks {
    fn of(ink: Ink) -> Inks {
        let part = |c: u32| [16, 8, 0].map(|by| f64::from(c >> by & 0xff) / 255.0);
        let [ground, pale, blood] = [ink.ground, ink.pale, ink.blood].map(part);
        let shines = |c: [f64; 3]| 0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2];
        let (night, ash) = if !ink.negative() {
            (ground, pale)
        } else if shines(ground) > shines(blood) {
            (pale, ground)
        } else {
            // The blood is what shines most there, and what is hot has to shine more.
            (pale, blood.map(|v| v + 0.4 * (1.0 - v)))
        };
        Inks {
            ground,
            night,
            ash,
            blood,
        }
    }
}

/// The ramp of the eye side by side, as heavy as `ink` prints it, and the share of its place that each
/// letter fills.
fn ramp(ink: Ink) -> (Vec<u8>, [f32; RAMP.len()]) {
    let press = ink.press();
    let mut px = vec![0; RAMP.len() * WIDTH * HEIGHT];
    let mut inked = [0.0; RAMP.len()];
    for (level, glyph) in RAMP.iter().enumerate() {
        for (y, row) in glyph.iter().enumerate() {
            for (x, coverage) in row.iter().enumerate() {
                let on = press(u32::from(*coverage)).min(255);
                px[(y * RAMP.len() + level) * WIDTH + x] = on as u8;
                inked[level] += on as f32 / (255 * WIDTH * HEIGHT) as f32;
            }
        }
    }
    // More of it for each step, so that the first that is enough can be looked for.
    for level in 1..inked.len() {
        inked[level] = inked[level].max(inked[level - 1] * 1.01);
    }
    (px, inked)
}

/// SAFETY: a context is current.
unsafe fn texture(kind: c_uint, small: c_int, large: c_int, wrap: c_int) -> c_uint {
    let mut id = 0;
    // SAFETY: plain GL calls.
    unsafe {
        glGenTextures(1, &mut id);
        glBindTexture(kind, id);
        for (what, value) in [
            (MIN_FILTER, small),
            (MAG_FILTER, large),
            (WRAP_S, wrap),
            (WRAP_T, wrap),
            (WRAP_R, wrap),
        ] {
            glTexParameteri(kind, what, value);
        }
    }
    id
}

struct Picture {
    key: u64,
    shot: c_uint,
    /// The way of a sheet, and which one that is; or the text below a card.
    more: c_uint,
    way: u32,
}

/// A texture to draw into, its kind and its size.
#[derive(Clone, Copy)]
struct Grid {
    id: c_uint,
    kind: Kind,
    size: [i32; 2],
}

/// The part of the output that a hole reaches, in letters and in pixels of the buffer.
struct Field {
    first: [f64; 2],
    last: [f64; 2],
    cell: [f64; 2],
    part: [f64; 4],
    middle: [f64; 2],
}

/// What GL holds of the hole. The programs stay from one hole to the next, so that none has to wait for them; without
/// a hole they are memory and nothing else.
pub struct Painter {
    weigh: Program,
    print: Program,
    sheet: Program,
    label: Program,
    paths: c_uint,
    dust: c_uint,
    /// The letters of the eye, in this ink.
    ramp: c_uint,
    inked: [f32; RAMP.len()],
    ink: Option<Ink>,
    /// The outline of its shadow, as `kerr` has it.
    shape: [f64; 4],
    behind: Grid,
    /// One texel for a letter.
    cells: Grid,
    frame: c_uint,
    sheets: Vec<Picture>,
    cards: Vec<Picture>,
}

type Kind = (c_int, c_uint, c_uint);

/// SAFETY: a context is current; `px` is null or holds as much as the size says.
unsafe fn upload(kind: Kind, size: [i32; 2], px: *const c_void) {
    // SAFETY: plain GL calls.
    unsafe {
        glPixelStorei(UNPACK_ALIGNMENT, 1);
        let (inside, format, each) = kind;
        glTexImage2D(TEXTURE_2D, 0, inside, size[0], size[1], 0, format, each, px);
        glPixelStorei(UNPACK_ALIGNMENT, 4);
    }
}

const BYTES: Kind = (R8, RED, BYTE);
const COLOURS: Kind = (RGBA8, RGBA, BYTE);
const CODES: Kind = (RG32UI, RG_INTEGER, UNSIGNED);

impl Grid {
    /// At least this large, in steps of `by`.
    ///
    /// SAFETY: a context is current.
    unsafe fn fit(&mut self, size: [i32; 2], by: i32) {
        if (0..2).any(|k| size[k] > self.size[k]) {
            self.size = [0, 1].map(|k| ((size[k] + by - 1) / by * by).max(self.size[k]));
            // SAFETY: plain GL calls.
            unsafe {
                glBindTexture(TEXTURE_2D, self.id);
                upload(self.kind, self.size, ptr::null());
                glBindTexture(TEXTURE_2D, 0);
            }
        }
    }
}

/// Clouds that go on at every edge, as light as they are thick.
pub fn dust() -> Vec<u8> {
    let chance = |x: usize, y: usize, seed: u32| {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
            ^ (y as u32).wrapping_mul(0x85EB_CA77)
            ^ seed.wrapping_mul(0xC2B2_AE3D);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        (h ^ (h >> 15)) as f32 / u32::MAX as f32
    };
    let mut all = vec![0.0f32; DUST * DUST];
    let mut part = 0.5;
    for (octave, cells) in [8usize, 16, 32, 64, 128].into_iter().enumerate() {
        for (i, v) in all.iter_mut().enumerate() {
            let at = [i % DUST, i / DUST].map(|v| v as f32 * cells as f32 / DUST as f32);
            let (cell, f) = (at.map(|v| v as usize), at.map(|v| v.fract()));
            let f = f.map(|v| v * v * (3.0 - 2.0 * v));
            let corner = |x: usize, y: usize| {
                chance((cell[0] + x) % cells, (cell[1] + y) % cells, octave as u32)
            };
            let (a, b) = (
                corner(0, 0) * (1.0 - f[0]) + corner(1, 0) * f[0],
                corner(0, 1) * (1.0 - f[0]) + corner(1, 1) * f[0],
            );
            *v += part * (a * (1.0 - f[1]) + b * f[1]);
        }
        part *= 0.55;
    }
    let (least, most) = all
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, m), v| (l.min(*v), m.max(*v)));
    all.iter()
        .map(|v| ((v - least) / (most - least) * 255.0) as u8)
        .collect()
}

impl Painter {
    /// # Safety
    /// wlroots' context is current, here and in every other call.
    pub unsafe fn new() -> Option<Painter> {
        // SAFETY: plain GL calls; the pixels outlive the uploads.
        unsafe {
            let weigh = Program::new(WHOLE_VERTEX, WEIGH_FRAGMENT)?;
            let print = Program::new(PRINT_VERTEX, HOLE_FRAGMENT)?;
            let sheet = Program::new(SHEET_VERTEX, SHEET_FRAGMENT)?;
            let label = Program::new(LABEL_VERTEX, LABEL_FRAGMENT)?;
            let made = |filter: c_int, wrap: c_int, kind, size, px| {
                let id = texture(TEXTURE_2D, filter, LINEAR, wrap);
                upload(kind, size, px);
                id
            };
            let table = geodesic::table();
            let paths = made(
                LINEAR,
                CLAMP,
                (RG16F, RG, FLOAT),
                [geodesic::STEPS as i32, geodesic::ROWS as i32],
                table.as_ptr().cast(),
            );
            let px = dust();
            let clouds = made(MIPMAPS, REPEAT, BYTES, [DUST as i32; 2], px.as_ptr().cast());
            glGenerateMipmap(TEXTURE_2D);
            let behind = Grid {
                id: texture(TEXTURE_2D, MIPMAPS, LINEAR, CLAMP),
                kind: COLOURS,
                size: [0; 2],
            };
            // A letter is no smaller than this many halves.
            glTexParameteri(TEXTURE_2D, MAX_LEVEL, 2);
            let cells = Grid {
                id: texture(TEXTURE_2D, NEAREST, NEAREST, CLAMP),
                kind: CODES,
                size: [0; 2],
            };
            let ramp = texture(TEXTURE_2D, NEAREST, NEAREST, CLAMP);
            glBindTexture(TEXTURE_2D, 0);
            let mut frame = 0;
            glGenFramebuffers(1, &mut frame);
            for (program, units) in [
                (&weigh, &[c"behind", c"paths", c"dust"][..]),
                (&print, &[c"cells", c"ramp", c"behind", c"paths"]),
                (&sheet, &[c"shot", c"flow", c"dust"]),
                (&label, &[c"shot"]),
            ] {
                glUseProgram(program.id);
                for (unit, name) in units.iter().enumerate() {
                    glUniform1i(program.at(name), unit as c_int);
                }
            }
            glUseProgram(0);
            Some(Painter {
                weigh,
                print,
                sheet,
                label,
                paths,
                dust: clouds,
                ramp,
                inked: [0.0; RAMP.len()],
                ink: None,
                shape: kerr::outline(kerr::SPIN, kerr::TILT),
                behind,
                cells,
                frame,
                sheets: Vec::new(),
                cards: Vec::new(),
            })
        }
    }

    /// Gives back all that belongs to one hole, and keeps what the next one needs too.
    ///
    /// # Safety
    /// As for `new`.
    pub unsafe fn clear(&mut self) {
        for picture in self.sheets.drain(..).chain(self.cards.drain(..)) {
            // SAFETY: plain GL calls.
            unsafe { glDeleteTextures(2, [picture.shot, picture.more].as_ptr()) };
        }
        for grid in [&mut self.behind, &mut self.cells] {
            grid.size = [0; 2];
            // SAFETY: plain GL calls.
            unsafe {
                glBindTexture(TEXTURE_2D, grid.id);
                // Every level of it that there was.
                for level in 0..3 {
                    let (inside, format, each) = grid.kind;
                    glTexImage2D(
                        TEXTURE_2D,
                        level,
                        inside,
                        0,
                        0,
                        0,
                        format,
                        each,
                        ptr::null(),
                    );
                }
                glBindTexture(TEXTURE_2D, 0);
            }
        }
    }

    /// # Safety
    /// As for `new`.
    pub unsafe fn free(mut self) {
        // SAFETY: plain GL calls.
        unsafe {
            self.clear();
            let all = [
                self.paths,
                self.dust,
                self.ramp,
                self.behind.id,
                self.cells.id,
            ];
            glDeleteTextures(all.len() as c_int, all.as_ptr());
            glDeleteFramebuffers(1, &self.frame);
            for program in [&self.weigh, &self.print, &self.sheet, &self.label] {
                glDeleteProgram(program.id);
            }
        }
    }

    /// Runs `draw` with a texture of at least this size to draw into, and leaves what was bound before.
    ///
    /// SAFETY: as for `new`.
    unsafe fn onto(&self, grid: &mut Grid, size: [i32; 2], draw: impl FnOnce(&Painter)) {
        let (mut was, mut view) = (0, [0; 4]);
        // SAFETY: plain GL calls.
        unsafe {
            glGetIntegerv(DRAW_BINDING, &mut was);
            glGetIntegerv(VIEWPORT, view.as_mut_ptr());
            grid.fit(size, 64);
            glBindFramebuffer(DRAW_FRAMEBUFFER, self.frame);
            glFramebufferTexture2D(DRAW_FRAMEBUFFER, COLOR_ATTACHMENT, TEXTURE_2D, grid.id, 0);
            glViewport(0, 0, size[0], size[1]);
            glDisable(SCISSOR_TEST);
            glDisable(BLEND);
            draw(self);
            glFramebufferTexture2D(DRAW_FRAMEBUFFER, COLOR_ATTACHMENT, TEXTURE_2D, 0, 0);
            glBindFramebuffer(DRAW_FRAMEBUFFER, was as c_uint);
            glViewport(view[0], view[1], view[2], view[3]);
        }
    }

    /// Copies `size` pixels of a framebuffer into a new texture that can be drawn at any size.
    ///
    /// SAFETY: as for `new`; `from` is a framebuffer.
    unsafe fn copy(&self, from: c_uint, size: [i32; 2]) -> c_uint {
        let mut was = [0; 2];
        // SAFETY: plain GL calls.
        unsafe {
            glGetIntegerv(DRAW_BINDING, &mut was[0]);
            glGetIntegerv(READ_BINDING, &mut was[1]);
            let shot = texture(TEXTURE_2D, MIPMAPS, LINEAR, CLAMP);
            // Sharp along a sheet that is drawn out one way and pressed together the other.
            glTexParameteri(TEXTURE_2D, ANISOTROPY, 8);
            upload(COLOURS, size, ptr::null());
            glDisable(SCISSOR_TEST);
            glBindFramebuffer(READ_FRAMEBUFFER, from);
            glBindFramebuffer(DRAW_FRAMEBUFFER, self.frame);
            glFramebufferTexture2D(DRAW_FRAMEBUFFER, COLOR_ATTACHMENT, TEXTURE_2D, shot, 0);
            blit([0, 0, size[0], size[1]]);
            glGenerateMipmap(TEXTURE_2D);
            glFramebufferTexture2D(DRAW_FRAMEBUFFER, COLOR_ATTACHMENT, TEXTURE_2D, 0, 0);
            glBindTexture(TEXTURE_2D, 0);
            glBindFramebuffer(DRAW_FRAMEBUFFER, was[0] as c_uint);
            glBindFramebuffer(READ_FRAMEBUFFER, was[1] as c_uint);
            shot
        }
    }

    /// The picture of a window, new or again.
    ///
    /// # Safety
    /// As for `new`; `from` is a framebuffer of at least that size.
    pub unsafe fn sheet_picture(&mut self, sheet: &Sheet, from: c_uint, size: [i32; 2]) {
        // SAFETY: plain GL calls.
        unsafe {
            let shot = self.copy(from, size);
            if let Some(old) = self.sheets.iter_mut().find(|p| p.key == sheet.key) {
                glDeleteTextures(1, &old.shot);
                old.shot = shot;
                return;
            }
            self.sheets.push(Picture {
                key: sheet.key,
                shot,
                more: texture(TEXTURE_3D, LINEAR, LINEAR, CLAMP),
                way: 0,
            });
            glBindTexture(TEXTURE_3D, 0);
        }
    }

    /// # Safety
    /// As for `new`.
    pub unsafe fn sheet_drop(&mut self, key: u64) {
        self.sheets.retain(|picture| {
            if picture.key == key {
                // SAFETY: a plain GL call.
                unsafe { glDeleteTextures(2, [picture.shot, picture.more].as_ptr()) };
            }
            picture.key != key
        });
    }

    /// The picture of a card, made smaller than the window by halves until it is near what is shown;
    /// and its text, one byte a pixel.
    ///
    /// # Safety
    /// As for `sheet_picture`; `label` holds as many pixels as it says.
    pub unsafe fn card_picture(
        &mut self,
        key: u64,
        from: c_uint,
        size: [i32; 2],
        shown: f64,
        label: &[u8],
        label_size: [i32; 2],
    ) {
        // SAFETY: plain GL calls; the label outlives its upload.
        unsafe {
            let mut shot = self.copy(from, size);
            let level = (f64::from(size[0]) / shown).log2().floor().clamp(0.0, 6.0) as i32;
            if level > 0 {
                let small = size.map(|side| (side >> level).max(1));
                let mut read = 0;
                glGenFramebuffers(1, &mut read);
                let mut was = 0;
                glGetIntegerv(READ_BINDING, &mut was);
                glBindFramebuffer(READ_FRAMEBUFFER, read);
                glFramebufferTexture2D(READ_FRAMEBUFFER, COLOR_ATTACHMENT, TEXTURE_2D, shot, level);
                let less = self.copy(read, small);
                glDeleteFramebuffers(1, &read);
                glBindFramebuffer(READ_FRAMEBUFFER, was as c_uint);
                glDeleteTextures(1, &shot);
                shot = less;
            }
            let more = texture(TEXTURE_2D, LINEAR, LINEAR, CLAMP);
            upload(BYTES, label_size, label.as_ptr().cast());
            glBindTexture(TEXTURE_2D, 0);
            self.cards.push(Picture {
                key,
                shot,
                more,
                way: 0,
            });
        }
    }

    /// SAFETY: as for `new`.
    unsafe fn bind(&self, textures: &[(c_uint, c_uint)]) {
        for (unit, (kind, id)) in textures.iter().enumerate().rev() {
            // SAFETY: plain GL calls.
            unsafe {
                glActiveTexture(TEXTURE0 + unit as c_uint);
                glBindTexture(*kind, *id);
            }
        }
    }

    /// Draws a hole and all its windows into the framebuffer that is bound; `clip` is the part of it
    /// that may change, as x, y, width and height.
    ///
    /// # Safety
    /// As for `new`, with the buffer `view` describes bound to draw into.
    pub unsafe fn paint(&mut self, hole: &Hole, ink: Ink, view: &Place, clip: [i32; 4]) {
        let (inks, look) = (Inks::of(ink), hole.look());
        // SAFETY: plain GL calls.
        unsafe {
            if self.ink != Some(ink) {
                let (px, inked) = ramp(ink);
                glBindTexture(TEXTURE_2D, self.ramp);
                let size = [RAMP.len() * WIDTH, HEIGHT].map(|side| side as i32);
                upload(BYTES, size, px.as_ptr().cast());
                (self.inked, self.ink) = (inked, Some(ink));
            }
            for i in 0..self.sheets.len() {
                if let Some(sheet) = hole.sheet(self.sheets[i].key) {
                    self.course(i, sheet);
                }
            }
            glScissor(clip[0], clip[1], clip[2], clip[3]);
            for sheet in hole.sheets.iter().filter(|s| s.flat()) {
                for side in [-1.0, 1.0] {
                    self.sheet(hole, sheet, side, &look, &inks, view);
                }
            }
            // What is off the desk throws a shadow on it, which is there before anything is bent or printed.
            for sheet in hole.sheets.iter().filter(|s| s.lifted()) {
                self.sheet(hole, sheet, 0.0, &look, &inks, view);
            }
            let field = self.weigh(hole, &look, &inks, view);
            // The wall as it is bent, what is behind the hole, the hole, and what is in front of it.
            for layer in 0..2 {
                if let Some(field) = &field {
                    self.print(layer, field, hole, &inks, view);
                }
                let side = [-1.0, 1.0][layer];
                for sheet in hole
                    .sheets
                    .iter()
                    .filter(|s| !s.flat() && s.time < s.fall.over)
                {
                    self.sheet(hole, sheet, side, &look, &inks, view);
                }
                if hole.cards.busy() {
                    for i in hole.cards.order() {
                        self.card(hole, i, side, &look, &inks, view);
                    }
                }
            }
            self.bind(&[(TEXTURE_2D, 0); 4]);
            glUseProgram(0);
            glEnable(BLEND);
            glDisable(SCISSOR_TEST);
        }
    }

    /// The way of a sheet, if it has a new one.
    ///
    /// SAFETY: as for `new`.
    unsafe fn course(&mut self, i: usize, sheet: &Sheet) {
        let picture = &mut self.sheets[i];
        if picture.way == sheet.way {
            return;
        }
        picture.way = sheet.way;
        // Four knots that stay where they are, as long as there is no more to know.
        let still = [[0.0f32; 3]; 16];
        let (size, flow) = if sheet.fall.flow.is_empty() {
            ([4, 4, 1], still.as_ptr())
        } else {
            ([WIDE, HIGH, MOMENTS], sheet.fall.flow.as_ptr())
        };
        let [wide, high, moments] = size.map(|v| v as c_int);
        // SAFETY: plain GL calls; the way outlives its upload.
        unsafe {
            glActiveTexture(TEXTURE0);
            glBindTexture(TEXTURE_3D, picture.more);
            glTexImage3D(
                TEXTURE_3D,
                0,
                RGB16F,
                wide,
                high,
                moments,
                0,
                RGB,
                FLOAT,
                flow.cast(),
            );
            glBindTexture(TEXTURE_3D, 0);
        }
    }

    /// Says for each letter of the hole what is there. None if it is not on the output.
    ///
    /// SAFETY: as for `paint`.
    unsafe fn weigh(
        &mut self,
        hole: &Hole,
        look: &Look,
        inks: &Inks,
        view: &Place,
    ) -> Option<Field> {
        // The letters of the eye that it covers: they go out from the middle of the output.
        let dot = ((hole.size[0].min(hole.size[1]) / 1080.0) as i32).max(1);
        let cell = [WIDTH as i32 * dot, HEIGHT as i32 * dot].map(f64::from);
        let field = hole.field();
        let half = hole.size.map(|side| (side / 2.0).floor());
        let from = [0, 1].map(|k| ((field[k].max(0.0) - half[k]) / cell[k]).floor());
        let to = [0, 1].map(|k| ((field[k + 2].min(hole.size[k]) - half[k]) / cell[k]).ceil());
        let first = [0, 1].map(|k| half[k] + from[k] * cell[k]);
        let count = [0, 1].map(|k| (to[k] - from[k]) as i32);
        if count[0] < 1 || count[1] < 1 {
            return None;
        }
        let last = [0, 1].map(|k| first[k] + f64::from(count[k]) * cell[k]);
        // The same box in the buffer.
        let ([a, b], [c, d]) = (view.right.map(f64::from), view.down.map(f64::from));
        let to = |x: f64, y: f64| {
            [
                f64::from(view.origin[0]) + a * x + c * y,
                f64::from(view.origin[1]) + b * x + d * y,
            ]
        };
        let (one, two) = (to(first[0], first[1]), to(last[0], last[1]));
        let low = [0, 1].map(|k| one[k].min(two[k]).floor().max(0.0) as i32);
        let most = [view.width, view.height];
        let high = [0, 1].map(|k| (one[k].max(two[k]).ceil() as i32).min(most[k]));
        let size = [0, 1].map(|k| high[k] - low[k]);
        if size[0] < 1 || size[1] < 1 {
            return None;
        }
        let (mut behind, mut cells) = (self.behind, self.cells);
        // SAFETY: plain GL calls.
        unsafe {
            let mut was = [0; 2];
            glGetIntegerv(DRAW_BINDING, &mut was[0]);
            glGetIntegerv(READ_BINDING, &mut was[1]);
            self.onto(&mut behind, size, |_| {
                glBindFramebuffer(READ_FRAMEBUFFER, was[0] as c_uint);
                blit([low[0], low[1], high[0], high[1]]);
                glBindFramebuffer(READ_FRAMEBUFFER, was[1] as c_uint);
            });
            glActiveTexture(TEXTURE0);
            glBindTexture(TEXTURE_2D, behind.id);
            glGenerateMipmap(TEXTURE_2D);
            let field = Field {
                first,
                last,
                cell,
                part: [
                    low[0].into(),
                    low[1].into(),
                    behind.size[0].into(),
                    behind.size[1].into(),
                ],
                middle: to(first[0], first[1]),
            };
            self.onto(&mut cells, count, |it| {
                let program = &it.weigh;
                glUseProgram(program.id);
                it.bind(&[behind.id, it.paths, it.dust].map(|id| (TEXTURE_2D, id)));
                let bodies = it.lens(program, &field, hole, view);
                program.set(&[
                    (c"ground", &inks.ground),
                    (c"night", &inks.night),
                    (c"ash", &inks.ash),
                    (c"blood", &inks.blood),
                    (c"seconds", &[hole.clock]),
                    (c"beat", &[look.beat]),
                ]);
                let cord = hole.cord();
                let home = if hole.felt().back > 0.5 { -1.0 } else { 1.0 };
                program.set(
                    &match cord {
                        Some(c) => [
                            (c"tied[0]", [c.from[0], c.from[1], c.knot[0], c.knot[1]]),
                            (c"tied[1]", [c.to[0], c.to[1], c.thick, home]),
                        ],
                        None => [(c"tied[0]", [0.0; 4]), (c"tied[1]", [0.0; 4])],
                    }
                    .each_ref()
                    .map(|(name, v)| (*name, &v[..])),
                );
                let (snap, ends) = cord.map_or((1.0, [0.0; 2]), |c| (c.snap, c.ends));
                program.set(&[(c"snap", &[snap]), (c"ends", &ends)]);
                let many = bodies.len() as c_int;
                let acts = floats(&bodies, |b| {
                    [b.look.disc, b.look.glow, b.look.jet, b.stream]
                });
                glUniform4fv(program.at(c"acts"), many, acts.as_ptr().cast());
                glUniform4fv(
                    program.at(c"mates"),
                    many,
                    floats(&bodies, |b| b.mate).as_ptr().cast(),
                );
                let arms = floats(&bodies, |b| b.axis[1]);
                glUniform3fv(program.at(c"arms"), many, arms.as_ptr().cast());
                let at = |name: &'static CStr| program.at(name);
                glUniform1fv(at(c"inked"), it.inked.len() as c_int, it.inked.as_ptr());
                let warp: Vec<[f32; 3]> = bodies
                    .iter()
                    .flat_map(|b| b.warp.map(|n| n.map(|v| v as f32)))
                    .collect();
                glUniform3fv(at(c"warp"), warp.len() as c_int, warp.as_ptr().cast());
                // Only those that its light can come from.
                let [left, top, right, bottom] = hole.field();
                let (mut near, mut some) = ([[0.0f32; 4]; STANDING], 0);
                for w in hole
                    .desk()
                    .filter(|[x, y, w, h]| *x < right && *y < bottom && x + w > left && y + h > top)
                    .take(STANDING)
                {
                    near[some] = w.map(|v| v as f32);
                    some += 1;
                }
                glUniform1i(at(c"many"), some as c_int);
                if some > 0 {
                    glUniform4fv(at(c"windows"), some as c_int, near.as_ptr().cast());
                }
                glDrawArrays(TRIANGLE_STRIP, 0, 3);
            });
            (self.behind, self.cells) = (behind, cells);
            Some(field)
        }
    }

    /// What says how light is bent, and where in the buffer it comes from.
    ///
    /// SAFETY: as for `paint`; the program is in use.
    unsafe fn lens(
        &self,
        program: &Program,
        field: &Field,
        hole: &Hole,
        view: &Place,
    ) -> Vec<Body> {
        let (bodies, joined) = hole.bodies();
        let ([a, b], [c, d]) = (view.right.map(f64::from), view.down.map(f64::from));
        let holes = floats(&bodies, |b| {
            [b.look.at[0], b.look.at[1], b.look.size, b.deep]
        });
        let looks = floats(&bodies, |b| {
            let [x, y, _] = b.axis[0];
            let long = x.hypot(y).max(1e-6);
            [b.look.wide, b.look.depth, x / long, y / long]
        });
        let more = floats(&bodies, |b| {
            [b.look.tow[0], b.look.tow[1], b.quake[0], b.quake[1]]
        });
        let many = bodies.len() as c_int;
        let [x, y, length, shore, swell] = hole.ripple().unwrap_or([0.0; 5]);
        // SAFETY: plain GL calls; the lists outlive them.
        unsafe {
            program.set(&[
                (c"first", &field.first),
                (c"cell", &field.cell),
                (c"part", &field.part),
                (c"middle", &field.middle),
                (c"step_", &[a, b, c, d]),
                (c"shape", &self.shape),
                (c"joined", &[joined]),
                (c"ripple", &[x, y, length, shore]),
                (c"swell", &[swell]),
            ]);
            glUniform1i(program.at(c"pair"), many);
            glUniform4fv(program.at(c"holes"), many, holes.as_ptr().cast());
            glUniform4fv(program.at(c"looks"), many, looks.as_ptr().cast());
            glUniform4fv(program.at(c"more"), many, more.as_ptr().cast());
            if shore > 0.0 {
                let waves = hole.waves.stand(hole.clock).map(|w| w.map(|v| v as f32));
                glUniform2fv(
                    program.at(c"waves"),
                    waves.len() as c_int,
                    waves.as_ptr().cast(),
                );
            }
        }
        bodies
    }

    /// SAFETY: as for `paint`.
    unsafe fn print(&self, layer: usize, field: &Field, hole: &Hole, inks: &Inks, view: &Place) {
        // SAFETY: plain GL calls.
        unsafe {
            glEnable(SCISSOR_TEST);
            glEnable(BLEND);
            let all = [self.cells.id, self.ramp, self.behind.id, self.paths];
            self.bind(&all.map(|id| (TEXTURE_2D, id)));
            glUseProgram(self.print.id);
            // A program keeps what it is told, and only this one place tells it.
            if layer == 0 {
                self.print.start(view);
                self.lens(&self.print, field, hole, view);
                self.print.set(&[
                    (
                        c"box",
                        &[field.first[0], field.first[1], field.last[0], field.last[1]],
                    ),
                    (c"ground", &inks.ground),
                    (c"night", &inks.night),
                ]);
            }
            glUniform1i(self.print.at(c"layer"), layer as c_int);
            glDrawArrays(TRIANGLE_STRIP, 0, 4);
        }
    }

    /// One side of a window on its way: what is behind the hole (-1), or before it (1); or its shadow (0).
    ///
    /// SAFETY: as for `paint`.
    unsafe fn sheet(
        &self,
        hole: &Hole,
        sheet: &Sheet,
        side: f64,
        look: &Look,
        inks: &Inks,
        view: &Place,
    ) {
        let Some(picture) = self.sheets.iter().find(|p| p.key == sheet.key) else {
            return;
        };
        let (heart, place) = (hole.heart(), sheet.place());
        let to = [0, 1].map(|k| place[k] + place[k + 2] / 2.0 - heart[k]);
        let far = to[0].hypot(to[1]).max(1.0);
        // One that comes from the circle rises on its way, banks as a bird does, and is bent by the wind of that.
        let flies = (sheet.time * std::f64::consts::PI).sin();
        let (lift, bank) = match sheet.card {
            Some([x, y, w, h]) => {
                let way = [
                    x + w / 2.0 - place[0] - place[2] / 2.0,
                    y + h / 2.0 - place[1] - place[3] / 2.0,
                ];
                let long = way[0].hypot(way[1]).max(120.0);
                let bank = way.map(|v| 0.55 * flies * v / long);
                (
                    0.22 * hole.size[1] * flies,
                    [bank[0], bank[1], 0.4 * flies / hole.size[0]],
                )
            }
            None => (0.0, [0.0; 3]),
        };
        // SAFETY: plain GL calls.
        unsafe {
            self.sheet.start(view);
            self.bind(&[
                (TEXTURE_2D, picture.shot),
                (TEXTURE_3D, picture.more),
                (TEXTURE_2D, self.dust),
            ]);
            let hover = sheet.card.map_or(hole.hover(), |_| 0.0);
            self.space(hole, look, inks, side, hover);
            self.sheet.set(&[
                (
                    c"box",
                    &[place[0] - heart[0], place[1] - heart[1], place[2], place[3]],
                ),
                (c"slip", &[look.at[0] - heart[0], look.at[1] - heart[1]]),
                (c"grain", &[to[0] / far, to[1] / far]),
                (
                    c"time",
                    &[if sheet.card.is_some() {
                        0.0
                    } else {
                        sheet.time
                    }],
                ),
                (c"lift", &[lift]),
                (c"bank", &bank),
                (c"shade", &[if side == 0.0 { 1.0 } else { 0.0 }]),
                (c"bent", &[1.0]),
                (c"card", &[0.0]),
                (c"there", &[1.0]),
            ]);
            glDrawArrays(TRIANGLES, 0, 6 * MESH[0] * MESH[1]);
            glActiveTexture(TEXTURE0 + 1);
            glBindTexture(TEXTURE_3D, 0);
            glActiveTexture(TEXTURE0);
        }
    }

    /// SAFETY: as for `paint`; the program for sheets is in use.
    unsafe fn space(&self, hole: &Hole, look: &Look, inks: &Inks, side: f64, hover: f64) {
        // SAFETY: plain GL calls.
        unsafe {
            glEnable(SCISSOR_TEST);
            glEnable(BLEND);
            self.sheet.set(&[
                (c"heart", &hole.heart()),
                (c"size", &[look.size]),
                (c"girth", &[look.size / hole.near(hover)]),
                (c"hover", &[hover]),
                (c"wide", &[look.wide]),
                (c"eye", &[hole.sight()]),
                (c"side", &[side]),
                (c"night", &inks.night),
                (c"ash", &inks.ash),
                (c"blood", &inks.blood),
            ]);
        }
    }

    /// SAFETY: as for `paint`.
    unsafe fn card(
        &self,
        hole: &Hole,
        i: usize,
        side: f64,
        look: &Look,
        inks: &Inks,
        view: &Place,
    ) {
        let card = &hole.cards.all[i];
        let Some(picture) = self.cards.iter().find(|p| p.key == card.key) else {
            return;
        };
        let heart = hole.heart();
        let s = hole.cards.shown(card, hole.size, heart, *look);
        let mix = |a: [f64; 3], b: [f64; 3], k: f64| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
        let dry = mix(inks.night, inks.blood, 0.6);
        // Held back from the edge of the output, it is a little beside its orbit.
        let own = seen(s.space, EYE * hole.size[0], look.size);
        let near = EYE * hole.size[0] / (EYE * hole.size[0] - s.space[2]);
        let aside = [0, 1].map(|k| (s.at[k] - heart[k] - own[k]) / near);
        let pose = [
            s.space[0] + aside[0],
            s.space[1] + aside[1],
            s.space[2],
            s.yaw,
        ];
        // SAFETY: plain GL calls.
        unsafe {
            self.sheet.start(view);
            self.bind(&[
                (TEXTURE_2D, picture.shot),
                (TEXTURE_3D, 0),
                (TEXTURE_2D, self.dust),
            ]);
            self.space(hole, look, inks, side, 0.0);
            self.sheet.set(&[
                (c"box", &[0.0, 0.0, s.card[0], s.card[1]]),
                (c"pose", &pose),
                (c"slip", &[0.0, 0.0]),
                (c"grain", &[1.0, 0.0]),
                (c"time", &[0.0]),
                (c"lift", &[0.0]),
                (c"bank", &[0.0; 3]),
                (c"shade", &[0.0]),
                (c"bent", &[BENT]),
                (c"card", &[1.0]),
                (c"there", &[s.there]),
                (c"rim", &mix(dry, inks.ash, card.chosen)),
                (c"frame", &[1.0 + card.chosen]),
                (
                    c"dim",
                    &[(0.86 + 0.14 * s.depth) * (1.0 - card.chosen) + card.chosen],
                ),
            ]);
            glDrawArrays(TRIANGLES, 0, 6 * MESH[0] * MESH[1]);
            if (s.depth < 0.0) != (side < 0.0) {
                return;
            }
            let text = [
                (s.at[0] - card.label[0] / 2.0).round(),
                (s.at[1] + s.size[1] / 2.0).round() + 7.0,
            ];
            self.label.start(view);
            self.label.set(&[
                (c"box", &[text[0], text[1], card.label[0], card.label[1]]),
                (c"night", &inks.night),
                (c"rim", &mix(inks.blood, inks.ash, card.chosen)),
                (c"there", &[s.there]),
            ]);
            glBindTexture(TEXTURE_2D, picture.more);
            glDrawArrays(TRIANGLE_STRIP, 0, 4);
        }
    }
}

/// From the framebuffer that is read to the one that is drawn, whose corner this comes to.
///
/// SAFETY: a context is current.
unsafe fn blit([a, b, c, d]: [i32; 4]) {
    // SAFETY: a plain GL call.
    unsafe {
        let nearest = NEAREST as c_uint;
        glBlitFramebuffer(a, b, c, d, 0, 0, c - a, d - b, COLOR_BUFFER, nearest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use real_wall::ink::WHITE;

    #[test]
    fn a_brighter_letter_fills_more_of_its_place() {
        let (px, inked) = ramp(WHITE);
        assert_eq!(px.len(), RAMP.len() * WIDTH * HEIGHT);
        assert!(inked.windows(2).all(|two| two[1] > two[0]), "{inked:?}");
        assert!(inked[0] > 0.01 && inked[RAMP.len() - 1] > 0.3);
    }

    #[test]
    fn what_is_hot_shines_most_on_every_ground() {
        let shines = |c: [f64; 3]| c.iter().sum::<f64>();
        for ink in [
            // A black wall, a red one that is inverted, and paper.
            [0, 0xcc0a26, 0xe80c2c, 0xd5b9bd, 0xe80c2c],
            [0x520000, 0, 0, 0, 0xe80c2c],
            [0xf6efe6, 0, 0, 0, 0xb02020],
        ] {
            let [ground, shade, light, pale, blood] = ink;
            let inks = Inks::of(Ink {
                ground,
                shade,
                light,
                pale,
                blood,
            });
            assert!(shines(inks.ash) > shines(inks.blood));
            assert!(shines(inks.blood) > shines(inks.night));
        }
    }
}
