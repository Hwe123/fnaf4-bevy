// Screen-space bidirectional motion compensation. Textures decode to linear light.
struct Pose { hit:vec4<f32>, travel:vec4<f32> }
@group(2) @binding(0) var<uniform> pose: Pose;
@group(2) @binding(1) var a: texture_2d<f32>;
@group(2) @binding(2) var b: texture_2d<f32>;
@group(2) @binding(3) var vectors: texture_2d<f32>;
@group(2) @binding(4) var linear_sampler: sampler;

fn velocity(p: vec2<f32>) -> vec4<f32> {
    let x = textureSampleLevel(vectors,linear_sampler,p,0.0)*255.0-128.0;
    return x*abs(x)/64.0/vec4<f32>(1024.,768.,1024.,768.);
}
fn detail(img: texture_2d<f32>, p: vec2<f32>) -> vec3<f32> {
    let d = vec2<f32>(0.85/1024.,0.85/768.);
    let c = textureSampleLevel(img,linear_sampler,p,0.).rgb;
    let blur = (textureSampleLevel(img,linear_sampler,p+d,0.).rgb+
                textureSampleLevel(img,linear_sampler,p-d,0.).rgb+
                textureSampleLevel(img,linear_sampler,p+vec2<f32>(d.x,-d.y),0.).rgb+
                textureSampleLevel(img,linear_sampler,p-vec2<f32>(d.x,-d.y),0.).rgb)*0.25;
    let sharp = c + clamp((c-blur)*0.25,-c*0.15,c*0.18);
    if pose.hit.z<.002 {return sharp;}
    // Brief radial streaks at contact, preserving detail around the centre.
    let r=p-.5;
    let offset=r*pose.hit.z*.031*dot(r,r);
    let outer=textureSampleLevel(img,linear_sampler,p+offset,0.).rgb;
    let inner=textureSampleLevel(img,linear_sampler,p-offset,0.).rgb;
    let streak=mix(sharp,(outer+inner)*.5,.46*pose.hit.z);
    let edge=smoothstep(.09,.44,dot(r,r));
    return streak*(1.-edge*pose.hit.z*.49)+pose.hit.z*vec3<f32>(.17,.051,.022)*max(blur-.055,vec3<f32>(0.));
}
@fragment
fn fragment(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let kick=vec2<f32>(sin(pose.hit.w)*.004,cos(pose.hit.w*.8)*.009)*pose.hit.z;
    let stride=pose.travel.x*12.;
    let amount=pose.travel.y;
    let bank=amount*.007*sin(stride);
    let q=uv-.5;
    let rolled=q+vec2<f32>(-q.y,q.x)*bank;
    let step_offset=vec2<f32>(sin(stride)*.003,cos(2.*stride)*.005)*amount;
    let p = rolled/(pose.hit.y+.019*amount)+.5+kick+step_offset;
    let t = pose.hit.x;
    if t <= 0.0 {return vec4<f32>(detail(a,p),1.);}
    let v = velocity(p);
    let left = p - t*velocity(p-t*v.xy).xy;
    let right = p - (1.-t)*velocity(p-(1.-t)*v.zw).zw;
    let ca = detail(a,left);
    let cb = detail(b,right);
    // Prefer the nearer source near disocclusions instead of leaving double edges.
    let err = length((velocity(left).xy+velocity(right).zw)*vec2<f32>(1024.,768.));
    let w = mix(t,smoothstep(0.24,0.76,t),smoothstep(1.,8.,err));
    return vec4<f32>(mix(ca,cb,w),1.);
}
