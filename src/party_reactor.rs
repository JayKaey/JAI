//! Back in Black. One indexed assembly and the same HDR light pyramid as
//! the block film. The export thread owns its own context and GPU objects.
#[path = "reactor_mesh.rs"]
mod model;
#[path = "reactor_hologram.rs"]
mod projection;

use super::{world, Cx, Rect};
use crate::mc_render::{as_bytes, bloom, Fbo, Program, Target, DOWN_FS, SCREEN_VS, UP_FS};
use eframe::{
    egui, egui_glow,
    glow::{self, HasContext},
};
use std::{cell::RefCell, sync::Arc};

#[derive(Clone, Copy)]
pub(super) struct Shot {
    pub lens: [f32; 4],  // aspect, projected radius, centre in clip space
    pub pose: [f32; 4],  // pitch, yaw, roll, separation
    pub drive: [f32; 4], // time, charge, impulse, heat
    pub stage: [f32; 4], // free of words, standby, solo, projection
    pub deck: [f32; 4],  // half span, projector height, model scale, deployment
}

struct Pictures {
    scene: Fbo,
    pyramid: Vec<Fbo>,
}

impl Pictures {
    unsafe fn free(self, gl: &glow::Context) {
        self.scene.free(gl);
        for f in self.pyramid {
            f.free(gl);
        }
    }

    unsafe fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Self, String> {
        let format = (glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
        let mut p = Self { scene: Fbo::new(gl, size, format, true)?, pyramid: Vec::new() };
        for level in 1..=6 {
            match Fbo::new(gl, size.map(|x| (x >> level).max(1)), format, false) {
                Ok(fbo) => p.pyramid.push(fbo),
                Err(e) => {
                    p.free(gl);
                    return Err(e);
                }
            }
        }
        Ok(p)
    }
}

struct Renderer {
    body: Program,
    shadow: Program,
    hologram: Program,
    light: Fbo,
    down: Program,
    up: Program,
    film: Program,
    vao: glow::VertexArray,
    vertices: glow::Buffer,
    indices: glow::Buffer,
    count: i32,
    projected: i32,
    pictures: Option<Pictures>,
}

impl Renderer {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let header = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330 core\n" };
        let mut programs = Vec::new();
        for (vs, fs) in [
            (SCREEN_VS, GRADE),
            (SCREEN_VS, UP_FS),
            (SCREEN_VS, DOWN_FS),
            (VERTEX, "void main(){}"),
            (VERTEX, METAL),
            (projection::VERTEX, projection::FRAGMENT),
        ] {
            match Program::new(gl, header, vs, fs) {
                Ok(p) => programs.push(p),
                Err(e) => {
                    for p in programs {
                        gl.delete_program(p.id);
                    }
                    return Err(e);
                }
            }
        }
        let mut m = model::Mesh::build();
        let count = m.indices.len() as i32;
        projection::append(&mut m);
        let vao = gl.create_vertex_array()?;
        let vertices = gl.create_buffer()?;
        let indices = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertices));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&m.vertices), glow::STATIC_DRAW);
        for (i, n, offset) in [(0, 3, 0), (1, 3, 12), (2, 2, 24)] {
            gl.enable_vertex_attrib_array(i);
            gl.vertex_attrib_pointer_f32(i, n, glow::FLOAT, false, 32, offset);
        }
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(indices));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, as_bytes(&m.indices), glow::STATIC_DRAW);
        Ok(Self {
            hologram: programs.pop().unwrap(),
            body: programs.pop().unwrap(),
            shadow: programs.pop().unwrap(),
            down: programs.pop().unwrap(),
            up: programs.pop().unwrap(),
            film: programs.pop().unwrap(),
            light: Fbo::new(gl, [2048, 2048], (glow::R8 as i32, glow::RED, glow::UNSIGNED_BYTE), true)?,
            vao,
            vertices,
            indices,
            count,
            projected: m.indices.len() as i32 - count,
            pictures: None,
        })
    }

    unsafe fn free(self, gl: &glow::Context) {
        if let Some(p) = self.pictures {
            p.free(gl);
        }
        self.light.free(gl);
        for p in [self.body, self.shadow, self.hologram, self.down, self.up, self.film] {
            gl.delete_program(p.id);
        }
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vertices);
        gl.delete_buffer(self.indices);
    }

    unsafe fn draw(&mut self, gl: &glow::Context, target: Target, shot: Shot) -> Result<(), String> {
        let [_, _, w, h] = target.viewport;
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        // Supersample the thin wire, with a bound on memory on 4K displays.
        let scale = (2640. / w.max(h) as f32).min(1.33);
        let size = [w, h].map(|x| ((x as f32 * scale).round() as i32).max(2));
        if self.pictures.as_ref().is_none_or(|p| p.scene.size != size) {
            if let Some(old) = self.pictures.take() {
                old.free(gl);
            }
            self.pictures = Some(Pictures::new(gl, size)?);
        }
        let p = self.pictures.as_ref().unwrap();
        let uniforms = |program: &mut Program| {
            gl.use_program(Some(program.id));
            program.f4(gl, "u_lens", shot.lens);
            program.f4(gl, "u_pose", shot.pose);
            program.f4(gl, "u_drive", shot.drive);
            program.f4(gl, "u_stage", shot.stage);
            program.f4(gl, "u_deck", shot.deck);
        };
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::BLEND);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LESS);
        gl.depth_mask(true);
        gl.bind_vertex_array(Some(self.vao));
        self.light.bind(gl);
        uniforms(&mut self.shadow);
        self.shadow.i1(gl, "u_cast", 1);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.draw_elements(glow::TRIANGLES, self.count, glow::UNSIGNED_INT, 0);
        p.scene.bind(gl);
        gl.clear_color(0., 0., 0., 1.);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        uniforms(&mut self.body);
        self.body.i1(gl, "u_cast", 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, self.light.depth);
        self.body.i1(gl, "u_shadow", 0);
        gl.draw_elements(glow::TRIANGLES, self.count, glow::UNSIGNED_INT, 0);
        gl.depth_mask(false);
        if shot.deck[3] > 0.001 {
            uniforms(&mut self.hologram);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE);
            gl.draw_elements(glow::TRIANGLES, self.projected, glow::UNSIGNED_INT, self.count * 4);
            gl.disable(glow::BLEND);
        }
        gl.disable(glow::DEPTH_TEST);
        bloom(gl, &p.scene, &p.pyramid, &mut self.down, &mut self.up);
        target.bind(gl);
        uniforms(&mut self.film);
        for (unit, name, tex) in [(0, "u_hdr", Some(p.scene.colour)), (1, "u_bloom", Some(p.pyramid[0].colour)), (2, "u_depth", p.scene.depth)] {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, tex);
            self.film.i1(gl, name, unit as i32);
        }
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        Ok(())
    }
}

#[derive(Default)]
struct State {
    renderer: Option<Renderer>,
    failed: bool,
}
thread_local! { static STATE:RefCell<State> = RefCell::new(State::default()); }

pub(crate) fn allocated() -> bool {
    STATE.with_borrow(|s| s.renderer.is_some() || s.failed)
}
pub(crate) fn failed() -> bool {
    STATE.with_borrow(|s| s.failed)
}

pub(crate) fn release(gl: &glow::Context) {
    if let Some(r) = STATE.take().renderer {
        unsafe {
            r.free(gl);
        }
    }
}

pub(super) fn project(cx: &mut Cx, shot: Shot) {
    if failed() {
        return;
    }
    let rect = Rect::from_center_size(cx.mid, cx.half * 2. * cx.u);
    let callback = egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        let drawn = world::with_target(gl, &info, |target| {
            // SAFETY: the painter has made this thread's context current.
            STATE.with_borrow_mut(|s| unsafe {
                if s.renderer.is_none() {
                    s.renderer = Some(Renderer::new(gl)?);
                }
                s.renderer.as_mut().unwrap().draw(gl, target, shot)
            })
        });
        if let Err(e) = drawn {
            tracing::warn!("[party] Reactor renderer unavailable: {e}");
            release(gl);
            STATE.with_borrow_mut(|s| s.failed = true);
        }
    });
    cx.out.under.push(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(callback) }));
}

const VERTEX: &str = r#"
layout(location=0) in vec3 a_pos;
layout(location=1) in vec3 a_norm;
layout(location=2) in vec2 a_piece;
uniform vec4 u_lens, u_pose, u_drive, u_stage, u_deck;
uniform int u_cast;
out vec3 localPos, worldPos, worldNorm, shadowPos;
flat out ivec2 piece;
mat2 turn(float a) { float c=cos(a), s=sin(a); return mat2(c,s,-s,c); }
void main() {
    vec3 p=a_pos, n=a_norm;
    piece=ivec2(a_piece + .5);
    int part=piece.y;
    float t=u_drive.x, f=u_stage.x, open=u_pose.w;
    localPos=p;
    vec2 shift=u_lens.zw;
    float radius=u_lens.y;
    if(part==6) {
        // A second socket slides out of the side rail for the title shot.
        p.x-=4.6*(1.-smoothstep(.42,.93,u_stage.w));
        p.xy*=1.-p.z*.187;
    } else if(part == 5) {
        // The projection optics stay level as the rotor banks in its socket.
        float scale=mix(.177,.439,f);
        p.xy=vec2(p.x*u_deck.x/2.29,u_deck.y+(p.y+.985)*scale);
        p.xy*=1.-p.z*.187;
        radius=1.; shift=vec2(0.);
    } else if(part < 8 || part>=20) {
        float rot=u_pose.z;
        if(part>=20){
            float iris=smoothstep(.12,.95,u_drive.y);
            float a=float(part-20)*.5235988;
            p.xy=turn(iris*.68)*p.xy+vec2(cos(a),sin(a))*(.195*iris);
            n.xy=turn(iris*.68)*n.xy;
            p.z-=.16*smoothstep(.2,.33,length(p.xy));
        }
        if(part == 1 || part>=20) { rot+=open*.94+.055*t; p.z+=.28*open; }
        if(part == 2) { rot-=open*.57; p.z+=.165*open; }
        if(part == 3) { p.xy*=1.+.19*open; p.z-=.27*open; }
        p.xy=turn(rot)*p.xy; n.xy=turn(rot)*n.xy;
        p.yz=turn(u_pose.x)*p.yz; n.yz=turn(u_pose.x)*n.yz;
        p.xz=turn(u_pose.y)*p.xz; n.xz=turn(u_pose.y)*n.xz;
    } else if(part>=12) {
        float progress=smoothstep(.58+float(part-12)*.08,.98,u_stage.w);
        float twist=-1.42*(1.-progress)+.075*sin(.65*t);
        p.xz=turn(twist)*p.xz; n.xz=turn(twist)*n.xz;
        p.z+=.18;
        shift=vec2(.376+(1.-progress)*1.14,0.);
        radius=clamp(u_lens.x/1.76,.64,1.08)*progress;
    } else {
        // The shoulder plates move on separate rails, clear of the line of type.
        float side=sign(p.x), close=1.-f;
        float slide=.105*open+.027*sin(t*.4+.8*side)+.18*u_stage.z;
        float bank=side*(.04*open+.057*u_drive.w);
        p.xy=turn(bank)*p.xy; n.xy=turn(bank)*n.xy;
        if(part == 8) p.y+=close*.053+slide;
        if(part == 9) p.x+=side*(close*.038+slide+.024*sin(t*.45));
        if(part == 10) p.y-=close*.037+slide;
        p.x+=side*(u_lens.x-1.778)*.57;
        if(u_lens.x<1.38){
            p.x*=mix(.54,1.,smoothstep(.2,1.38,u_lens.x));
            p.y*=1.+.24*(1.-smoothstep(.2,1.38,u_lens.x));
        }
        float parallax=u_pose.y*.055;
        p.xz=turn(parallax)*p.xz; n.xz=turn(parallax)*n.xz;
        radius=1.; shift=vec2(0.);
    }
    worldNorm=n;
    worldPos=p;
    shadowPos=vec3((p.xy+vec2(.94,-.77)*p.z)*.58,-.68*p.z);
    if(u_cast==1){
        gl_Position=part<5||part>=20?vec4(shadowPos,1.):vec4(3.,3.,1.,1.);
        return;
    }
    float w=1.-p.z*.187;
    gl_Position=vec4(p.xy*vec2(radius/u_lens.x,radius)+w*shift,.16-.46*p.z,w);
    // The visor is always in front of the assembly, even on a macro pass.
    if(part>=8 && part<12) gl_Position.z=-.66*w+.26*gl_Position.z;
}
"#;

const METAL: &str = r#"
in vec3 localPos, worldPos, worldNorm, shadowPos;
uniform sampler2D u_shadow;
flat in ivec2 piece;
uniform vec4 u_drive, u_pose, u_stage, u_lens;
layout(location=0) out vec4 colour;

float random(vec2 p) {
    vec3 q=fract(p.xyx*vec3(.1031,.1030,.0973));
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
float sq(float x){return x*x;}
float peak(float x){return exp(-x*x);}
float hex(vec2 p) {
    vec2 k=vec2(1.,1.73205);
    vec2 a=mod(p,k)-.5*k;
    vec2 b=mod(p-.5*k,k)-.5*k;
    vec2 q=abs(dot(a,a)<dot(b,b)?a:b);
    float d=max(dot(q,vec2(.5,.866025)),q.x);
    float aa=clamp(fwidth(d),.012,.1);
    return 1.-smoothstep(.402-aa,.402+aa,d);
}
// Reflected overhead soft boxes and two long strip lights. Broad sources
// keep the silhouette and curvature readable, even without the emitter.
vec3 studio(vec3 v, vec3 p, float rough, float time) {
    vec3 q=normalize(v+p*.52);
    float s=sin(time*.35);
    float h=q.y+.32*q.x+.035*s;
    float sun=peak((h-.58)/(.065+rough*.36))*smoothstep(-.2,.3,q.z);
    float ribbon=peak((q.x + q.y*.36+.2+.48*sin(.43*time))/(.023+.18*rough));
    float edge=peak((q.x - .27*q.y-.81)/(.04+.19*rough));
    float floorLight=peak((h+.71)/(.038+rough*.37));
    vec3 sky=mix(vec3(.008,.013,.022),vec3(.27,.39,.61),smoothstep(.18,.8,h));
    sky+=vec3(.09,.12,.17)*smoothstep(.32,.54,q.z)*peak((h-.07)/.18);
    sky+=vec3(3.2,3.8,4.4)*sun;
    sky+=vec3(2.45,2.12,1.71)*ribbon*smoothstep(-.58,.26,q.y);
    sky+=vec3(1.9,2.45,3.5)*edge;
    sky+=vec3(.92,.56,.31)*floorLight;
    return sky;
}

float direct(vec3 n){
    float incidence=clamp(dot(n,normalize(vec3(-.94,.77,1.))),0.,1.);
    vec3 st=shadowPos*.5+.5;
    float bias=.00027+.0013*(1.-incidence);
    float light=0.;
    for(int i=0;i<12;i++){
        float a=float(i)*2.399963;
        vec2 delta=vec2(cos(a),sin(a))*sqrt(float(i))*.00042;
        float depth=texture(u_shadow,st.xy+delta).r;
        light+=step(st.z-bias,depth);
    }
    return light/12.;
}

void main(){
    int mat=piece.x;
    bool shell=piece.y>=8 && piece.y<20;
    float t=u_drive.x, power=u_drive.y, beat=u_drive.z, heat=u_drive.w;
    vec3 p=localPos;
    float r=length(p.xy), a=atan(p.y,p.x+.00001);
    vec3 n=normalize(worldNorm);
    vec3 v=normalize(vec3(0.,0.,5.35)-worldPos);
    if(dot(n,v)<0.) n=-n;
    float f=1.-max(0.,dot(n,v));
    vec3 ray=reflect(-v,n);
    float arc=fract(.25-a/6.2831853+1.);
    float sector=floor(arc*12.);
    float current=power*(.86+.14*sin(16.*a-3.*t))*(1.+.12*beat);
    float coil=mix(.025,1.,smoothstep(0.,.14,power*1.14-sector/12.));
    float hot=.15+.85*power;
    vec3 azure=vec3(.06,.68,1.22);
    vec3 bright=vec3(.46,1.4,1.92);
    vec3 env=studio(ray,worldPos,.20,t);
    if(mat==12||mat==13) {
        float height=p.y+(mat==12?.143:-.105);
        float horizon=height+.023*sin(3.*p.x+t*.62);
        float glint=peak(8.*(p.x-.29*p.y-.61*sin(.59*t)));
        vec3 pigment=mat==12?vec3(.99,.52,.135):vec3(.72,.86,1.);
        float light=.48+1.01*smoothstep(-.007,.036,horizon)+.63*peak((height+.074)*19.);
        if(piece.y==12) { pigment=vec3(.15,.83,1.27); light=1.2; }
        light*=.89+.19*random(floor(vec2(p.x*62.,p.y*881.)));
        colour=vec4(pigment*(light+.74*env)+glint*vec3(1.,.85,.61),1.);
        return;
    }
    if(mat==9) {
        // The central optic is a convex lens over a perforated tungsten screen.
        vec2 uv=p.xy+(v.xy-worldPos.xy*.1)*.025;
        float g=hex(uv*49.);
        float d=length(uv);
        float beam=.45 + 13.5*peak(d*10.) + 4.6*peak((d-.18)*117.);
        float mesh=mix(.19,1.,g);
        vec3 bulb=mix(azure,bright,smoothstep(.02,.85,1.-d*4.6));
        colour=vec4(.076*env + bulb*beam*mesh*(.07+current*1.26),1.);
        return;
    }
    if(mat==7) {
        // A glass body over a recessed light guide. Broken angles in the
        // quartz spread its filaments into narrow overlapping caustics.
        float x = r>.51 ? (r-.55)/.22 : (r-.317)/.128;
        float phase=13.*a+sin(28.*a+t)*.56+sin(10.*x+t*.9);
        float light=.18+1.27*peak((x-.51)*4.);
        light+=2.9*peak((x-.14)*28.)+2.6*peak((x-.86)*28.);
        light+=1.36*peak((x-.48-.12*sin(phase-t*.74))*45.);
        light+=1.8*peak((x-.56-.095*cos(phase+t*.48))*68.);
        float trace=.5+.5*cos(120.*a+4.*sin(phase)+5.*x);
        float caustic=.25+.18*trace + .48*sq(sin(phase+x*17.));
        vec3 tube=mix(azure,bright,.46*peak((x-.48)*6.));
        float amps=(r>.51 ? coil : hot)*(.45+.85*power)*(1.+.14*beat);
        vec3 shade=tube*light*caustic*amps;
        colour=vec4(shade+env*(.04+pow(f,4.)*.83)+azure*.17*peak((x-.63)*54.),1.);
        return;
    }
    if(mat==8 || mat==10) {
        vec3 led=mat==8?bright:vec3(1.7,.43,.045);
        float on=shell?hot:coil;
        colour=vec4(led*on*(shell?2.16:1.55),1.);
        return;
    }
    vec3 k=vec3(.034,.043,.059);
    float rough=.43;
    if(mat==1) { k=vec3(.27,.32,.38); rough=.29; }
    if(mat==2) { k=vec3(.78,.84,.9); rough=.115; }
    if(mat==3) { k=vec3(.94,.238,.062); rough=.25; }
    if(mat==4) { k=vec3(.97,.61,.215); rough=.21; }
    if(mat==5) { k=vec3(.45,.009,.009); rough=.16; }
    if(mat==6) { k=vec3(.62,.67,.71); rough=.49; }
    if(mat==11) { k=vec3(.09,.12,.17)*(1.-.94*hex(p.xy*61.)); }
    float grain=random(floor(vec2(r*1190.+p.z*310.,a*25.)));
    float brush=sin(r*1320.+p.z*280.)*(1.-smoothstep(1.2,3.4,fwidth(r)*665.));
    if(mat==3) { grain=random(floor(p.xy*410.)); brush=0.; }
    vec3 lit=studio(ray,worldPos,rough,t);
    float diffuse=.022+.42*max(dot(n,normalize(vec3(-.69,.75,.66))),0.);
    vec3 base=k*(diffuse*.24+lit*(.76-rough*.45));
    float fresnel=pow(f,4.);
    base+=lit*fresnel*.63;
    float lathe=sin(r*697.+p.z*340.+sin(a*16.)*.3);
    base*=.86+.25*grain+.09*brush+.042*lathe;
    // The varnish has its own white highlight above the red flakes.
    if(mat==5) {
        float fleck=random(floor(p.xy*820.));
        float coat=.6+.4*fleck;
        base=k*(lit*.53*coat + diffuse*.33);
        base+=studio(ray,worldPos,.045,t)*(.026+.51*fresnel);
        base+=k*peak((p.y+.35*p.x-.21*sin(t*.3))/.3)*.22;
    }
    if(mat==6) base=mix(base,k*diffuse,.63);
    if(piece.y==5||piece.y==6){
        float falloff=peak((abs(p.x)-2.29)*2.65)*peak((p.y+.97)*4.7);
        float edge=peak((p.y+1.732-.195*abs(p.x))*7.);
        float sweep=peak(5.*(abs(p.x)-1.44-1.24*sin(.73*t)));
        float glint=pow(1.-abs(n.z),2.)+.82*pow(abs(n.y),5.);
        base+=k*(.055+.134*edge+.36*sweep*(.225+glint)+.19*glint);
        base+=azure*(.25+.75*hot)*(k+vec3(.082))*(.92*falloff+.083*edge+.49*glint);
        base*=.53+.47*smoothstep(-.79,-.08,p.z);
    }else if(!shell) {
        float shadow=direct(n);
        base*=.14+.86*shadow;
        // Light reflected from the ring of glass and the recessed optic.
        float dx=(r-.66);
        float scatter=.010/(dx*dx+.011+sq(p.z-.06));
        float optic=.007/(sq(r-.185)+.012);
        float grazing=peak((abs(dx)-.14)*22.);
        float shine=pow(max(0.,dot(ray,normalize(vec3(-worldPos.xy,.035)))),8.);
        float inner=1.-smoothstep(.77,1.09,r);
        vec3 bounce=azure*(.13*scatter+.27*optic+.31*shine+.13*grazing);
        if(mat==3) {
            base+=vec3(.057,.012,.006)*shadow;
            base+=vec3(.61,.12,.019)*pow(max(0.,ray.y),5.);
            bounce*=.24;
        }
        base+=bounce*mix(vec3(.12),k,.64)*inner*current;
        base*=.53+.47*smoothstep(-.09,.135,p.z);
        base*=1.-.65*peak((r-1.02)*64.);
    } else {
        base+=azure*k*.083*hot*pow(max(0.,1.7-abs(p.x)),2.);
        base*=.48+.38*u_stage.x+.22*heat;
    }
    colour=vec4(base,1.);
}
"#;

const GRADE: &str = r#"
in vec2 v_uv;
uniform sampler2D u_hdr,u_bloom,u_depth;
uniform vec4 u_lens,u_drive,u_stage,u_pose;
layout(location=0) out vec4 colour;
float peak(float x){return exp(-x*x);}
float noise(vec2 p) {
    vec3 n=fract(p.xyx*vec3(.1031,.1030,.0973));
    n+=dot(n,n.yzx+33.33);
    return fract((n.x+n.y)*n.z);
}
vec3 film(vec3 x) {
    x=max(vec3(0.),x);
    vec3 c=(x*(2.51*x+.03))/(x*(2.43*x+.59)+.14);
    return pow(clamp(c,0.,1.),vec3(.462));
}
float field(vec2 p) {
    vec2 i=floor(p), u=fract(p);
    u=u*u*(3.-2.*u);
    return mix(mix(noise(i),noise(i+vec2(1.,0.)),u.x),mix(noise(i+vec2(0.,1.)),noise(i+1.),u.x),u.y);
}
// A bank of high clouds seen through smoked glass. Time, rather than the
// audio envelope, sets the camera roll and the velocity at each depth.
vec3 horizon(vec2 p,float t,float heat) {
    float angle=.13*sin(t*.169)+.095*cos(t*.244);
    float alt=p.y+.15+angle*p.x-.096*cos(t*.215);
    float far=abs(alt);
    vec2 uv=vec2(p.x*1.7+.129*t,alt*10.-.17*t);
    float fog=field(uv)*.56+field(2.4*uv+.24*t)*.28+field(5.9*uv+.74*t)*.16;
    float light=peak(alt*6.+fog*1.6-.81);
    vec3 tint=mix(vec3(.006,.026,.057),vec3(.155,.028,.009),heat);
    vec3 edge=mix(vec3(.011,.067,.129),vec3(.68,.15,.033),heat);
    vec3 mist=tint*(.27+.79*fog)*peak(far*1.45);
    mist+=edge*light*(.34+.3*fog);
    mist+=edge*peak((alt+.008)*102.)*.49;
    float sky=1.-u_stage.x;
    return mist*sky*(.16+.84*smoothstep(.35,1.51,abs(p.x)));
}
// Short-range occlusion between the windings, insulators and flanges.
// At the rim this also shades the underside of overlapping plates.
float contacts(vec2 uv,float z) {
    float cover=0.;
    vec2 scale=vec2(1./u_lens.x,1.)*max(.35,u_lens.y);
    for(int i=0;i<12;i++){
        float k=float(i);
        float angle=k*2.399963;
        float len=.0027+.00022*k*k;
        vec2 d=vec2(cos(angle),sin(angle))*len*scale;
        float h=z-texture(u_depth,uv+d).r;
        cover+=smoothstep(.0008,len*.68+.0009,h)*(1.-smoothstep(.034,.12,h));
    }
    return max(.23,1.-cover*.091);
}
void main() {
    vec2 s=v_uv*2.-1.;
    vec2 ratio=vec2(u_lens.x,1.);
    vec2 p=s*ratio;
    vec2 o=(s-u_lens.zw)*ratio;
    float t=u_drive.x, power=u_drive.y;
    float f=u_stage.x;
    float d=length(o);
    vec2 px=1./vec2(textureSize(u_hdr,0));
    vec3 c=texture(u_hdr,v_uv).rgb;
    // Small reconstruction filter for subpixel metalwork and the grille.
    vec2 q=px*.44;
    c=c*.46+.135*(texture(u_hdr,v_uv+q).rgb+texture(u_hdr,v_uv-q).rgb
        +texture(u_hdr,v_uv+vec2(q.x,-q.y)).rgb+texture(u_hdr,v_uv+vec2(-q.x,q.y)).rgb);
    float z=texture(u_depth,v_uv).r;
    if(z<.999) {
        c*=contacts(v_uv,z);
    } else {
        vec3 steel=vec3(.008,.018,.032), oxblood=vec3(.053,.006,.003);
        float side=.6+.33*sin(.23*t+p.x*2.2);
        float sky=peak((p.y+.13-.18*sin(p.x*3.+t*.22))*2.1);
        c+=mix(steel,oxblood,u_drive.w)*(.18+.64*side*sky);
        c+=vec3(.022,.048,.077)*peak((d-u_lens.y)*2.)*f;
        c+=oxblood*.5*peak((abs(s.y)-.92)*5.);
        c+=horizon(p,t,u_drive.w);
    }
    vec3 light=texture(u_bloom,v_uv).rgb;
    c+=light*.071;
    float gleam=peak(o.y*294.)+.18*peak(o.y*72.);
    c+=vec3(.07,.38,.72)*gleam*peak(o.x/(.97*u_lens.y))*power*power;
    c+=vec3(.025,.073,.12)*peak(d/(u_lens.y*.43+.014))*power;
    c*=1.-.53*pow(clamp(dot(s*vec2(.55,.65),s*vec2(.55,.65)),0.,1.),1.8);
    c*=1.-.84*(1.-f)*peak(s.y*2.72)*peak(s.x*1.35);
    c*=1.-.81*smoothstep(.72,1.,abs(s.y))*smoothstep(.28,.92,abs(s.x));
    c*=1.-.94*smoothstep(.74,.97,s.y)*(1.-smoothstep(.19,.34,abs(s.x)));
    vec3 outRgb=film(c*.84);
    outRgb+=(noise(floor(gl_FragCoord.xy))-.5)*.011;
    colour=vec4(outRgb*(1.-.59*u_stage.y),1.);
}
"#;

#[cfg(test)]
#[test]
fn reactor_windings_and_armour_are_finite_indexed_surfaces() {
    use crate::mc_world::len;
    let m = model::Mesh::build();
    assert_eq!(m.indices.len() % 3, 0);
    assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
    let mut copper = 0;
    for v in m.vertices {
        assert!(v.iter().all(|x| x.is_finite()));
        assert!((len([v[3], v[4], v[5]]) - 1.).abs() < 0.002, "{v:?}");
        if v[6] == 3. {
            copper += 1;
        }
    }
    assert!(copper > 20_000);
}
