// In-room light pass. All coordinates are normalized, in display space.
struct Lens {state:vec4<f32>, motion:vec4<f32>, crop:vec4<f32>, eyes:vec4<f32>}
@group(2) @binding(0) var<uniform> lens:Lens;
@group(2) @binding(1) var scene:texture_2d<f32>;
@group(2) @binding(2) var linear_sampler:sampler;

fn hash(p:vec2<f32>)->f32 {
    let q=fract(vec3<f32>(p.xyx)*vec3<f32>(.1031,.1030,.0973));
    let w=q+dot(q,q.yzx+33.33);
    return fract((w.x+w.y)*w.z);
}
fn dust(uv:vec2<f32>, t:f32, scale:f32)->f32 {
    let p=uv*vec2<f32>(1.78,1.)*scale+vec2<f32>(t*.087,t*.16);
    let cell=floor(p);
    let seed=hash(cell);
    let drift=vec2<f32>(sin(t*.7+seed*54.),cos(t*.43+seed*33.))*.115;
    let center=.23+.54*vec2<f32>(seed,hash(cell+19.))+drift;
    let radius=length(fract(p)-center);
    return (1.-smoothstep(.0,.009+.018*seed,radius))*smoothstep(.42,.91,seed)*
           (.45+.45*sin(seed*78.+t*.84));
}
// Soft penumbra cast across the wall. Stagger the joints as the fingers curl.
fn hand(uv:vec2<f32>, amount:f32,t:f32)->f32 {
    let v=uv-vec2<f32>(-.31+.38*amount,.29+.036*sin(t*2.));
    let q=vec2<f32>(v.x-.23*v.y,v.y+.23*v.x);
    var d=length(q*vec2<f32>(.83,1.))-.077;
    for(var i=0;i<4;i++){
        let k=f32(i)-1.5;
        let len=.23-.034*k*k-.024*k;
        let u=clamp((q.x-.028)/len,0.,1.);
        let curve=.035*k+u*k*.024-.043*sin(3.14*u)+u*u*(.082-.057*amount+.018*sin(t*4.+k));
        let point=vec2<f32>(.028+len*u,curve);
        d=min(d,length(point-q)-.023*(1.-.89*u));
    }
    return 1.-smoothstep(-.009,.019,d);
}
fn haze(p:vec2<f32>)->f32{
    let i=floor(p);
    let f=smoothstep(vec2<f32>(0.),vec2<f32>(1.),fract(p));
    return mix(mix(hash(i),hash(i+vec2<f32>(1,0)),f.x),
               mix(hash(i+vec2<f32>(0,1)),hash(i+1.),f.x),f.y);
}
fn sky(uv:vec2<f32>,t:f32,src:vec3<f32>,gallery:bool)->vec3<f32>{
    let pos=uv*vec2<f32>(5.,19.)+vec2<f32>(-.13*t,.035*t);
    let smoke=haze(pos)*.62+haze(pos*2.17+.06*t)*.28+haze(pos*4.8)*.1;
    let cloud=exp(-pow(abs((uv.y-.418)*13.),2.))*smoke;
    let embers=dust(vec2<f32>(uv.x,1.-uv.y),t,8.);
    let glow=vec3<f32>(.82,.05,.02);
    if gallery {
        let px=uv*vec2<f32>(1024.,768.);
        let distanceEye=min(length(px-lens.eyes.xy),length(px-lens.eyes.zw));
        let pulse=.64+.29*sin(2.6*t)+.07*sin(7.*t);
        let flicker=exp(-distanceEye*distanceEye/82.)*pulse;
        let spot=exp(-pow(abs(uv.x-.74-.09*sin(t*.83))*8.,2.));
        let area=smoothstep(.44,.53,uv.x)*(1.-smoothstep(.68,.75,uv.y));
        let gleam=vec3<f32>(.72,.06,.04)*spot*area*src*.49;
        let line=lens.motion.z*1.32-.16;
        let height=uv.y+.12*(uv.x-.72);
        let fade=1.-area*.83*smoothstep(line-.18,line+.08,height);
        let sweep=area*exp(-abs(height-line)*14.);
        return src*fade+gleam+vec3<f32>(.52,.04,.02)*sweep*(src+.008)+glow*(flicker*.185+embers*.24*area)+vec3<f32>(.023,.006,.001)*cloud*area;
    }
    let window=length((uv-vec2<f32>(.612,.381))*vec2<f32>(1.7,1.));
    let lamp=exp(-window*42.)*(.35+.09*sin(t*3.)+.04*sin(t*8.));
    let horizon=1.-smoothstep(.44,.52,uv.y);
    let backlight=vec3<f32>(.24,.037,.014)*cloud*(.42+.58*src.r);
    let fog=vec3<f32>(.055,.009,.012)*smoke*smoke*horizon;
    return src+backlight+fog+glow*(lamp+.48*embers)*horizon;
}
@fragment
fn fragment(@location(2) uv:vec2<f32>)->@location(0) vec4<f32>{
    let t=lens.state.x;
    let lamp=lens.state.y;
    let stress=lens.state.z;
    let shadow=lens.state.w;
    let aim=lens.motion.xy;
    let run=lens.motion.z;
    let mode=lens.motion.w;
    if mode>1.5 {
        let src=textureSampleLevel(scene,linear_sampler,uv,0.).rgb;
        return vec4<f32>(sky(uv,t,src,mode>2.5),1.);
    }
    let drift=vec2<f32>(sin(t*1.24),sin(t*1.72+.6));
    let pulse=pow(max(sin(t*7.2),0.),6.)*stress;
    let p=uv-.5;
    let edge=smoothstep(.26,.71,length(p));
    let motes=dust(uv,t,9.)+.7*dust(uv+2.7,t*1.4,15.);
    let x=uv.x+.17*(uv.y-.5);
    let right=(t>16. && t<40.);
    let side=select(x,1.-x,right);
    let wall=vec2<f32>(select(uv.x,1.-uv.x,right),uv.y);
    var fingers=0.;
    if shadow>.05 && wall.x<.5 {fingers=hand(wall,shadow,t)*shadow;}
    let reach=.32*shadow+.016*sin(2.1*t+uv.y*8.);
    let shade=(1.-smoothstep(reach-.16,reach+.09,side))*shadow;
    let dark=edge*(.32+.20*stress)+(shade*.23+fingers*.68)*(1.-lamp*.97);
    // Moonlight crossing the slats, with slowly moving scatter in the air.
    let ray=uv.x+.40*uv.y-aim.x*.041+sin(t*.41)*.021;
    let band=exp(-pow(abs(ray-.60)*5.2,2.))*(1.-.66*lamp);
    let slats=.5+.5*sin(ray*83.+1.6*sin(ray*13.));
    let shaft=band*(.29+.71*slats)*(1.-smoothstep(.1,.94,uv.y));
    let mist=haze(uv*vec2<f32>(6.,11.)+vec2<f32>(t*.078,t*.013));
    let cool=vec3<f32>(.40,.63,1.);
    let particles=motes*(.16*shaft+.010);
    let air=cool*(shaft*(.003+.011*mist)+particles);
    let bleed=vec3<f32>(.009,.0004,.0001)*edge*(stress*.55+pulse);
    let base=textureSampleLevel(scene,linear_sampler,uv,0.);
    if base.a<.998{
        let opacity=clamp(dark+.012+particles,.001,.84);
        return vec4<f32>((air+bleed)/opacity,opacity);
    }
    let safe=smoothstep(.085,.17,uv.y)*(1.-smoothstep(.84,.98,uv.y));
    let sway=drift*(.0018+.0015*stress)+vec2<f32>(sin(t*12.),cos(t*23.))*.004*run;
    let pos=mix(uv,p*(.991-.011*run-.003*pulse)+.5+sway,safe);
    let st=vec2<f32>(lens.crop.x+pos.x*lens.crop.y,pos.y);
    let tex=textureSampleLevel(scene,linear_sampler,st,0.).rgb*lens.crop.w;
    let luma=dot(tex,vec3<f32>(.213,.715,.072));
    let metal=smoothstep(.06,.67,luma);
    let ambient=mix(vec3<f32>(.80,1.09,1.44),vec3<f32>(1.08,1.,.95),metal);
    let light=ambient*(1.+shaft*.43);
    let exposed=tex*light*(1.-min(.84,dark));
    let mapped=exposed/(1.+max(vec3<f32>(0.),exposed-.57)*.81);
    let coverage=mix(.3,1.,safe);
    return vec4<f32>(mix(tex,mapped+air+bleed,coverage),1.);
}
