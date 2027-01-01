//! The sky behind the words. A low-resolution pass through the cloud banks,
//! a full-resolution horizon and sea, then solid scenery in camera space.
//! The cloud image reuses the second bloom level before the downsample.
use super::{
    projection::{self, Pictures},
    Cue,
};
use crate::mc_render::{bloom, Program, Target, DOWN_FS, SCREEN_VS, UP_FS};
use egui_glow::glow::{self, HasContext};

#[path = "rhapsody_stage.rs"]
mod set;

pub(crate) struct Stage {
    sky: Program,
    weather: Program,
    scenery: Program,
    down: Program,
    up: Program,
    grade: Program,
    vao: glow::VertexArray,
    noise: glow::Texture,
    pictures: Option<Pictures>,
}

impl projection::Renderer for Stage {
    type Shot = Cue;

    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let [weather, sky, scenery, down, up, grade] = projection::programs(
            gl,
            [
                (SCREEN_VS, &[COMMON, CLOUDS].concat()),
                (SCREEN_VS, &[COMMON, SKY].concat()),
                (&[COMMON, set::VERTEX].concat(), &[COMMON, set::FRAGMENT].concat()),
                (SCREEN_VS, DOWN_FS),
                (SCREEN_VS, UP_FS),
                (SCREEN_VS, &[COMMON, FILM].concat()),
            ],
        )?;
        let vao = gl.create_vertex_array()?;
        let noise = gl.create_texture()?;
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(noise));
        let data: Vec<u8> = (0..256 * 256).map(|i| (super::rnd(i, 41) * 256.) as u8).collect();
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, 256, 256, 0, glow::RED, glow::UNSIGNED_BYTE, Some(&data));
        for mode in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, mode, glow::LINEAR as i32);
        }
        Ok(Self { sky, weather, scenery, down, up, grade, vao, noise, pictures: None })
    }

    unsafe fn free(self, gl: &glow::Context) {
        if let Some(p) = self.pictures {
            p.free(gl);
        }
        gl.delete_vertex_array(self.vao);
        gl.delete_texture(self.noise);
        for p in [self.weather, self.sky, self.scenery, self.down, self.up, self.grade] {
            gl.delete_program(p.id);
        }
    }

    unsafe fn draw(&mut self, gl: &glow::Context, target: Target, shot: Cue) -> Result<(), String> {
        let [_, _, w, h] = target.viewport;
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let scale = (2380. / w.max(h) as f32).min(1.12);
        let size = [w, h].map(|x| ((x as f32 * scale).round() as i32).max(2));
        let p = Pictures::sized(gl, &mut self.pictures, size)?;
        let use_shot = |prog: &mut Program| {
            gl.use_program(Some(prog.id));
            prog.f2(gl, "u_size", size.map(|v| v as f32));
            prog.f4(gl, "u_clock", shot.clock);
            prog.f4(gl, "u_light", shot.light);
            prog.f4(gl, "u_scene", shot.scene);
            prog.i1(gl, "u_noise", 0);
        };
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::BLEND);
        gl.disable(glow::DEPTH_TEST);
        gl.bind_vertex_array(Some(self.vao));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.noise));
        p.pyramid[1].bind(gl);
        use_shot(&mut self.weather);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);

        p.scene.bind(gl);
        use_shot(&mut self.sky);
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, Some(p.pyramid[1].colour));
        self.sky.i1(gl, "u_clouds", 1);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LESS);
        gl.depth_mask(true);
        use_shot(&mut self.scenery);
        for mirrored in [true, false] {
            gl.clear(glow::DEPTH_BUFFER_BIT);
            self.scenery.i1(gl, "u_mirror", mirrored as i32);
            if mirrored {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            }
            gl.draw_arrays_instanced(glow::TRIANGLES, 0, 36, set::PIECES);
            gl.disable(glow::BLEND);
        }
        gl.depth_mask(false);
        gl.disable(glow::DEPTH_TEST);

        bloom(gl, &p.scene, &p.pyramid, &mut self.down, &mut self.up);
        target.bind(gl);
        use_shot(&mut self.grade);
        for (unit, name, tex) in [
            (0, "u_hdr", Some(p.scene.colour)),
            (1, "u_bloom", Some(p.pyramid[0].colour)),
            (2, "u_depth", p.scene.depth),
            (3, "u_noise", Some(self.noise)),
        ] {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, tex);
            self.grade.i1(gl, name, unit as i32);
        }
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        Ok(())
    }
}

const COMMON: &str = r#"
uniform sampler2D u_noise;
uniform vec2 u_size;
uniform int u_mirror;
uniform vec4 u_clock, u_light, u_scene;
#define T u_clock.x
#define TRAVEL u_clock.y
#define FORCE u_clock.z
#define GAP u_clock.w
#define STORM u_light.x
#define RED u_light.y
#define DAWN u_light.z
#define STRIKE abs(u_light.w)
#define PATH u_scene.x
#define GATE u_scene.y
#define FALL u_scene.z
#define SUNSET u_scene.w
#define ASPECT (u_size.x/u_size.y)
const float PI = 3.14159265;
float sat(float v){return clamp(v,0.,1.);}
float sq(float v){return v*v;}
mat2 turn(float a){float c=cos(a), s=sin(a);return mat2(c,s,-s,c);}
float roll(){return 0.026*sin(0.19*T)+0.085*FORCE*sin(0.3*T)+0.25*FALL*sin(0.093*T);}
float horizon(){return -0.42+0.048*sin(0.098*T)+0.12*GAP+0.10*SUNSET;}
float focal(){return (1.66+0.12*sin(0.07*T)-0.25*FORCE)*min(ASPECT,1.);}
float water(){return -1.87-5.8*FALL;}
float grain2(vec2 p){return textureLod(u_noise,(p+0.5)/256.,0.).r;}
float hash(float n){return fract(sin(n*0.1536)*6352.512);}
float hash2(vec2 p){
    vec3 a=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973));
    a+=dot(a,a.yzx+33.33);
    return fract((a.x+a.y)*a.z);
}
float fbm(vec2 p){
    mat2 m=mat2(1.617,1.319,-1.319,1.617);
    float v=0., a=.5;
    for(int i=0;i<6;i++){v+=a*grain2(p);p=m*p+vec2(8.7,23.1);a*=.5;}
    return v;
}
vec2 skyPoint(){
    return vec2(ASPECT*(.43*cos(T*.032)-.108*sin(T*.1))*(1.-GAP*.74), .579+.083*sin(.063*T+.2)-.23*GAP+.048*SUNSET);
}
float wavelets(vec2 p,float depth){
    vec2 seaUV=vec2(p.x,focal())/max(depth,.024);
    seaUV.y+=TRAVEL*.22;
    vec2 uv=seaUV*vec2(4.5,12.)+vec2(T*.51,T*.85);
    float chop=grain2(uv*.2+7.)+.6*grain2(uv*.51-T*.4)+.34*grain2(uv*1.72);
    return (chop-.95)*smoothstep(.032,.16,depth);
}
vec3 fire(){return mix(mix(vec3(.69,.86,1.),vec3(1.,.51,.19),DAWN),vec3(1.,.165,.028),RED);}
vec3 high(){return mix(mix(vec3(.028,.155,.48),vec3(.22,.075,.39),STORM),vec3(.39,.024,.036),RED);}
vec3 gold(){return mix(vec3(1.,.54,.18),vec3(1.,.22,.065),RED);}
"#;

// The billows use the quarter-size bloom surface before the bloom pass.
// Sample actual depth along the ray, carrying the light out premultiplied.
const CLOUDS: &str = r#"
in vec2 v_uv;
out vec4 colour;
float volume(vec3 p){
    vec3 i=floor(p), f=fract(p);
    f=f*f*(3.-2.*f);
    vec2 k=i.xy+f.xy+i.z*vec2(37.,17.);
    return mix(grain2(k),grain2(k+vec2(37.,17.)),f.z);
}
float density(vec3 p){
    return .55*volume(p)+.275*volume(2.07*p)+.14*volume(4.31*p)+.07*volume(8.61*p);
}
void main(){
    vec2 q=turn(-roll())*((2.*v_uv-1.)*vec2(ASPECT,1.));
    float above=q.y-horizon();
    float side=abs(q.x)/ASPECT;
    float foot=.055+.19*side+.07*sin(q.x*4.+.08*T)+.18*STORM+.06*DAWN;
    float ceiling=1.81-.35*side-.60*STORM+.11*cos(q.x*2.+T*.14);
    float threshold=min((above-foot)*.71,(ceiling-above)*.82)+.48;
    threshold+=.17*(1.-smoothstep(0.,27.,T))-.08*STORM;
    if(above<-.02 || threshold>.95){colour=vec4(0.);return;}
    vec2 to=skyPoint()-q;
    vec3 light=normalize(vec3(to,.36));
    float scatter=1./(.15+dot(to,to));
    float furnace=exp(-abs(above)*6.);
    vec3 ambient=mix(vec3(.006,.014,.052),vec3(.039,.008,.036),RED);
    vec3 rim=mix(vec3(.34,.58,1.),gold(),max(RED,DAWN));
    vec3 shine=rim*(.25+.46*scatter)+fire()*(.65*furnace+.18*DAWN);
    vec3 result=vec3(0.);
    float trans=1.;
    vec2 wind=vec2(T*.067,-T*.012)+vec2(TRAVEL*.029,0.);
    float shift=hash2(floor(gl_FragCoord.xy));
    for(int i=0;i<14;i++){
        float f=(float(i)+shift*.63)/14.;
        vec3 p=vec3(q*vec2(2.03,2.95)*(.95+f*.79)+wind,f*4.8+.047*TRAVEL);
        float d=density(p)-threshold-.29*sq(f-.49);
        if(d>0.){
            float opacity=1.-exp(-d*3.75);
            float shadow=density(p+light*.23)-threshold-light.y*.066*sign(.75-above);
            float sun=exp(-max(0.,shadow)*10.);
            float edge=sat(1.-d*4.);
            vec3 c=ambient+shine*(sun*(.13+.43*edge)+.036*edge);
            c+=STRIKE*vec3(.52,.56,1.)*edge*edge*sat(side+.32);
            result+=trans*opacity*c;
            trans*=1.-opacity;
            if(trans<.018)break;
        }
    }
    colour=vec4(result,1.-trans)*smoothstep(-.02,.022,above);
}
"#;

const SKY: &str = r#"
in vec2 v_uv;
uniform sampler2D u_clouds;
out vec4 colour;

float line(float d,float w){return 1./(1.+sq(d/w));}
vec3 stars(vec2 p,float scale,float seed){
    vec2 k=p*scale+seed;
    vec2 cell=floor(k);
    float h=hash2(cell);
    vec2 o=.12+.76*vec2(hash2(cell+61.),hash2(cell+53.));
    vec2 d=(fract(k)-o)/scale;
    float r=length(d);
    float px=1.6/u_size.y;
    float core=max(px*.66,(.018+.016*h)/scale);
    float glint=sq(sq(sq(h)))*(.6+.36*cos(2.4*T+h*187.+cell.x*32.));
    float l=exp(-sq(r/core))*1.65+.046*line(r,core*3.);
    if(h>.927 && scale<16.){
        l+=.14*(line(d.x,px*.4)+line(d.y,px*.56))*line(r,.008)+.17*line(r,.006);
    }
    vec3 tint=mix(vec3(.38,.62,1.),vec3(1.,.79,.5),hash2(cell+28.));
    return tint*l*(.09+3.4*glint)*smoothstep(.24,.74,h);
}
vec3 meteor(vec2 q,float seed){
    float age=mod(T+seed,9.5+seed*.82);
    vec2 d=turn(-.44-.13*sin(seed))*(q-vec2(ASPECT*(.69-.19*seed),.74-.041*seed));
    d.x+=age*.51;
    float trail=smoothstep(-.003,0.,d.x)*exp(-max(d.x,0.)*14.);
    float k=(line(d.y,.00094)*trail+1.5*line(length(d),.004))*smoothstep(0.,.26,age)*(1.-smoothstep(.47,1.77,age));
    return k*vec3(.69,.85,1.25);
}

// The near arc of the ring passes in front of the sphere. The far arc
// disappears at its limb and dims where the sphere eclipses the light.
vec3 planet(vec3 sky,vec2 p){
    float radius=(.183+.107*GAP+.039*sin(T*.045)+.054*RED)*min(ASPECT,1.)*(1.-.91*smoothstep(315.,328.,T));
    vec2 q=(p-skyPoint())/radius;
    float r=length(q);
    float aa=1.85/(u_size.y*radius);
    vec2 belt=turn(-.28-.17*sin(.023*T))*q;
    belt.y/=.20+.105*sin(.036*T);
    float v=length(belt);
    float bands=.21+.74*grain2(vec2(v*172.,19.))+.18*sin(v*86.);
    float rings=smoothstep(1.19,1.24,v)*(1.-smoothstep(2.47,2.52,v))*bands;
    rings*=.17+.83*smoothstep(.02,.05,abs(v-1.92));
    rings*=.28+.72*smoothstep(0.,.24,abs(v-2.27));
    rings+=.29*line(v-2.71,aa*1.6)+.13*line(v-1.12,aa*1.7);
    vec3 sun=fire();
    vec3 ringTint=mix(vec3(.69,.55,.44),sun,.52);
    rings*=.58+.22*sin(3.2*belt.x/max(v,.1));
    float rim=exp(-abs(1.-r)*7.);
    sky+=sun*(.064*exp(-r*.64)+.051*rim);
    if(belt.y>0.)sky+=rings*ringTint;
    if(r<1.+aa){
        vec3 n=vec3(q,sqrt(max(0.,1.-r*r)));
        vec3 key=normalize(vec3(-.72,.35,-.32-.97*RED+.22*DAWN));
        float angle=dot(n,key);
        vec2 uv=turn(.39)*n.xy+vec2(.014*T,.11)*n.z;
        float strata=fbm(uv*vec2(3.3,18.));
        float cloud=fbm(uv*vec2(3.,7.)+strata*.51);
        vec3 stone=vec3(.004,.006,.02)+high()*.044*cloud;
        stone+=sun*(.13+.84*strata*cloud)*smoothstep(-.02,.16,angle)*(.1+sat(angle))*(1.-RED);
        stone+=sun*(.045+.61*sat(angle+.34))*rim*rim;
        sky=mix(stone,sky,smoothstep(1.-aa,1.+aa,r));
    }
    if(belt.y<=0.)sky+=rings*ringTint*mix(.24,1.,smoothstep(-.8,.7,-q.x));
    float corona=1.26+.54*fbm(normalize(q+.001)*7.5+T*.08);
    sky+=sun*line(r-1.,aa*1.7)*(.34+2.55*RED+DAWN);
    sky+=sun*RED*exp(-abs(r-1.)*7./corona)*corona*.5;
    return sky;
}

float segment(vec2 p,vec2 a,vec2 b){
    vec2 d=b-a;
    return length(p-a-d*sat(dot(p-a,d)/max(dot(d,d),1.e-7)));
}
// Measure the shortest distance to a crooked channel. This keeps a fork
// continuous even where the discharge turns almost horizontal.
float kink(float y,float seed){
    return .35*(grain2(vec2(y*2.9,seed))-.5)+.095*(grain2(vec2(y*14.,seed+5.))-.5)
        +.036*(grain2(vec2(y*61.,seed+9.))-.5);
}
float arc(vec2 p,float seed){
    float y=(floor(p.y*64.)-1.)/64.;
    float d=1.;
    vec2 a=vec2(kink(y,seed),y);
    for(int i=1;i<=3;i++){
        y+=1./64.;
        vec2 b=vec2(kink(y,seed),y);
        d=min(d,segment(p,a,b));
        a=b;
    }
    return d;
}
float lightning(vec2 p){
    float x=ASPECT*(.71+.077*sin(.4*T));
    float seed=11.+.55*sin(.11*T);
    vec2 bolt=vec2(p.x*sign(u_light.w)-x,p.y-horizon());
    if(abs(bolt.x)>.68 || bolt.y<0.)return 0.;
    float gap=arc(bolt,seed);
    float px=max(1.05/u_size.y,.0013);
    float b=1.44*line(gap,px)+.16*line(gap,.009)+.044*line(gap,.049);
    for(int i=1;i<=4;i++){
        float fork=.1875+.25*float(i);
        vec2 d=turn(.77*cos(float(i)*2.8))*(bolt-vec2(kink(fork,seed),fork));
        d.x+=kink(0.,seed+fork);
        if(d.y<0. && d.y>-.51){
            float f=arc(d,seed+fork);
            b+=.62*line(f,.69*px)*smoothstep(-.51,0.,d.y);
        }
    }
    return b*smoothstep(0.,.24,bolt.y);
}

// The last orbit contracts into a single point. The stars, following
// one another, pick out a small crown in the space it leaves behind.
vec3 constellation(vec2 p){
    const vec2 points[13]=vec2[13](
        vec2(-.71,-.32),vec2(-1.,.26),vec2(-.58,.01),vec2(-.48,.47),
        vec2(-.27,.14),vec2(.02,.66),vec2(.28,.11),vec2(.51,.42),
        vec2(.55,-.02),vec2(.98,.28),vec2(.73,-.34),vec2(.29,-.39),vec2(-.26,-.37));
    vec2 mid=vec2(.09*ASPECT*sin(T*.122),.54-.18*GAP);
    float scale=(.39+.079*GAP)*min(1.13,ASPECT*1.6);
    vec2 q=turn(.08*sin(T*.098))*(p-mid);
    if(abs(q.x)>scale*1.42 || abs(q.y)>scale)return vec3(0.);
    float pen=(T-318.)*1.16;
    float px=1.6/u_size.y;
    vec3 outLight=vec3(0.);
    for(int i=0;i<13;i++){
        vec2 a=points[i]*scale, b=points[(i+1)%13]*scale;
        float age=pen-float(i);
        float on=smoothstep(-.4,.15,age)*(1.-smoothstep(349.4,352.3,T));
        vec2 d=q-a;
        float r=length(d);
        float trace=segment(q,a,mix(a,b,sat(age)));
        float power=.63+.37*sin(T*1.38+31.*float(i));
        float ray=(line(d.x,px*.62)+line(d.y,px*.62))*line(r,.012);
        float flare=(.73+.68*power)*(ray+3.1*line(r,max(.0031,px))+.16*line(r,.014));
        outLight+=on*mix(vec3(1.,.61,.21),vec3(.76,.87,1.),power)*flare;
        outLight+=gold()*.71*line(trace,px*.61)*on*(1.-smoothstep(346.,349.7,T));
    }
    return outLight;
}

// Shallow grazing angles break the sky's reflection into long streaks.
vec3 sea(vec2 p,float depth,vec3 horizonLight){
    float n=wavelets(p,depth);
    float x=p.x-skyPoint().x+.31*n;
    float reflection=line(x,.09+.4*depth);
    vec3 surface=high()*(.13+.116*n)+horizonLight*exp(-depth*4.)*.36;
    surface+=fire()*(.34+DAWN)*reflection*(.076+smoothstep(.16,.40,n)*1.25);
    surface+=vec3(.3,.52,.86)*STRIKE*smoothstep(.15,.55,n);
    return mix(horizonLight,surface,smoothstep(.003,.084,depth));
}
void main(){
    vec2 q=turn(-roll())*((2.*v_uv-1.)*vec2(ASPECT,1.));
    float y=q.y-horizon();
    float x=q.x-skyPoint().x;
    float dx=line(x,.32+.1*GAP);
    vec3 mist=fire()*(.16+.42*dx+.62*DAWN+.39*RED)+high()*.41;
    if(y<0.){
        colour=vec4(sea(q,-y,mist),1.);
        return;
    }
    vec2 u=turn(.39+.127*sin(.019*T))*q;
    u.y-=.50+.1*sin(T*.043);
    u.x+=.006*T;
    vec2 drift=vec2(T*.0031,TRAVEL*.00072);
    float dust=fbm(u*3.1+drift);
    float lane=u.y-.48*(dust-.49);
    float vein=fbm(u*7.9+drift*2.+dust*.81);
    float milky=line(lane,.14+.39*dust)*dust*vein;
    vec3 aurora=mix(vec3(.035,.18,.64),vec3(.49,.12,.43),sat(.51+u.x*.64));
    aurora=mix(aurora,vec3(1.,.092,.039),RED);
    vec3 sky=vec3(.0015,.004,.018)+high()*(.076+.035*dust);
    sky+=aurora*milky*milky*4.8;
    sky+=mix(vec3(.34,.19,.59),gold(),DAWN)*(.7+vein)*sq(milky)*smoothstep(.24,.62,dust);
    sky+=fire()*line(lane+.011,.042)*sq(milky)*2.;
    vec2 st=u+drift;
    vec3 lights=stars(st,7.,2.)+stars(st*.97,17.,17.)*.79+stars(st*.95,35.,9.)*(.25+milky*3.2);
    lights+=meteor(q,0.)+meteor(q,3.)+meteor(q,7.);
    sky+=lights*(1.-.54*STORM-.29*DAWN);
    sky+=mist*(.47*exp(-2.87*y)+.52*exp(-14.*y));
    sky+=fire()*dx*.23*DAWN*line(y,.37);
    if(T<328.)sky=mix(planet(sky,q),sky,smoothstep(322.,328.,T));
    vec4 billows=texture(u_clouds,v_uv);
    sky=sky*(1.-billows.a)+billows.rgb;
    // Light shafts are cut out by the very same clouds that hide the rim.
    vec2 lamp=skyPoint()+vec2(-.14,.085);
    vec2 toward=turn(roll())*(lamp-q)/vec2(2.*ASPECT,2.);
    if(q.y<lamp.y && T<328.){
        float shafts=0., shade=0.;
        float start=hash2(floor(gl_FragCoord.xy));
        for(int i=0;i<12;i++){
            float t=(float(i)+start)/12.;
            float cloud=texture(u_clouds,v_uv+t*toward).a;
            shade+=.38*cloud;
            shafts+=cloud*exp(-shade)*(.48+t)*t;
        }
        sky+=fire()*shafts*(.018+.046*DAWN+.04*STRIKE)*line(lamp.x-q.x,.74)
            *smoothstep(.0,.32,lamp.y-q.y)*(1.-smoothstep(315.,328.,T));
    }
    if(T>317. && T<352.3)sky+=constellation(q);
    sky+=mist*(.096*exp(-4.7*y)+.71*exp(-62.*y));
    if(STRIKE>.001)sky+=vec3(1.8,2.1,3.8)*STRIKE*lightning(q);
    colour=vec4(sky,1.);
}
"#;

const FILM: &str = r#"
in vec2 v_uv;
uniform sampler2D u_hdr, u_bloom, u_depth;
out vec4 colour;
void main(){
    vec2 uv=v_uv;
    vec2 p=uv*2.-1.;
    vec2 q=turn(-roll())*(p*vec2(ASPECT,1.));
    float z=.36/(2.003-2.*texture(u_depth,uv).r);
    float depth=horizon()-q.y;
    if(depth>0. && depth*z>-water()*focal()){
        float ripple=wavelets(q,depth);
        uv+=vec2(.007,.028)*ripple;
    }
    vec2 a=vec2(.42,.42)/u_size;
    vec3 c=texture(u_hdr,uv).rgb*.56+.11*(
        texture(u_hdr,uv+a).rgb+texture(u_hdr,uv-a).rgb+
        texture(u_hdr,uv+vec2(a.x,-a.y)).rgb+texture(u_hdr,uv+vec2(-a.x,a.y)).rgb);
    if(z<4.2){
        vec2 radius=vec2((1.-smoothstep(.4,4.2,z))*.009)/vec2(ASPECT,1.);
        for(int i=1;i<=12;i++){
            float theta=float(i)*2.399963;
            c+=texture(u_hdr,uv+radius*sqrt(float(i)/12.)*vec2(cos(theta),sin(theta))).rgb;
        }
        c/=13.;
    }
    c+=texture(u_bloom,uv).rgb*.093;
    float edge=dot(p,p);
    float shade=exp(-pow(abs(p.y*3.8),2.8)-pow(abs(p.x*1.23),4.));
    c*=1.-.89*shade*(1.-GAP);
    c*=.93-.29*edge;
    // The final gong sends a single wave of light through the lake.
    float ring=T-349.1;
    if(ring>0.){
        float d=length((q-vec2(skyPoint().x,horizon()))*vec2(1.,1.65));
        c+=fire()*.58*exp(-abs(d-.59*ring)*20.-1.3*ring);
    }
    c*=1.-.91*SUNSET*smoothstep(350.,354.,T);
    vec3 film=clamp((c*(2.51*c+.03))/(c*(2.43*c+.59)+.14),0.,1.);
    vec3 result=pow(film,vec3(.49));
    result+=(hash2(floor(gl_FragCoord.xy))-.5)*.011;
    colour=vec4(result,1.);
}
"#;
