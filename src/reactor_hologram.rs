//! Two projected assemblies in the unused space either side of the power cell.
//! Share its buffers. The second program reads the normal slot as edge
//! coordinates and draws the projection behind solid metal, before bloom.
use super::model::Mesh;
use crate::mc_world::{add, lerp, scale, V3};
use std::f32::consts::TAU;

struct Drawing<'a> {
    mesh: &'a mut Mesh,
    group: f32,
}

impl Drawing<'_> {
    fn face(&mut self, p: &[V3], style: f32) {
        let start = self.mesh.vertices.len() as u32;
        // A square for bent strips. The fan at a cap only outlines its outer edge.
        for (i, &[x, y, z]) in p.iter().enumerate() {
            let uv = if p.len() == 4 { [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]][i] } else { [[0., 0., 0.], [1., 1., 0.], [0., 1., 0.]][i] };
            self.mesh.vertices.push([x, y, z, uv[0], uv[1], uv[2], style, self.group]);
        }
        let a = start;
        self.mesh.indices.extend_from_slice(&[a, a + 1, a + 2]);
        if p.len() == 4 {
            self.mesh.indices.extend_from_slice(&[a + 2, a + 3, a]);
        }
    }

    /// The near bevel, the folded front skin and the return to the backing plate.
    fn plate(&mut self, p: &[V3], depth: f32) {
        let c = scale(p.iter().copied().fold([0.; 3], add), 1. / p.len() as f32);
        let rim = |v| add(lerp(v, c, 0.12), [0., 0., depth * 0.2]);
        let back = |v| add(lerp(v, c, 0.08), [0., 0., -depth]);
        for i in 0..p.len() {
            let a = p[i];
            let b = p[(i + 1) % p.len()];
            self.face(&[add(c, [0., 0., depth * 0.32]), rim(a), rim(b)], 0.);
            self.face(&[a, b, rim(b), rim(a)], 1.);
            self.face(&[a, back(a), back(b), b], 2.);
        }
    }

    // Orthogonal sections. Each hoop can be a cutaway or a continuous sleeve.
    fn hoop(&mut self, centre: V3, r: [f32; 2], width: f32, depth: f32, flat: bool, style: f32) {
        let point = |i: f32, j: f32| {
            let (s, c) = (i * TAU / 40.).sin_cos();
            let x = (r[0] - width * j) * c;
            let y = (r[1] - width * j) * s;
            let z = j * depth;
            add(centre, if flat { [x, -z, y] } else { [x, y, z] })
        };
        for i in 0..40 {
            if style == 3. && i % 10 == 0 {
                continue;
            }
            let i = i as f32;
            self.face(&[point(i, 0.), point(i + 1., 0.), point(i + 1., 1.), point(i, 1.)], style);
        }
    }

    fn socket(&mut self, c: V3, r: f32) {
        self.hoop(c, [r, r], r * 0.08, r * 0.27, false, 2.);
        let front = add(c, [0., 0., r * 0.27]);
        for (r, colour) in [(r * 0.93, 1.), (r * 0.75, 3.), (r * 0.55, 4.)] {
            self.hoop(front, [r, r], r * 0.11, 0., false, colour);
        }
        let lens = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]| add(front, [x * r * 1.1, y * r * 1.1, 0.008]));
        self.face(&lens, 7.);
    }

    fn breastplate(&mut self) {
        self.group = 0.;
        self.socket([0., 0.22, 0.32], 0.185);
        for y in [0.64, 0.68, 0.736] {
            self.hoop([0., y, -0.02], [0.284, 0.236], 0.038, 0.049, true, 2.);
        }
        for sign in [-1., 1.] {
            let mut plate = |id, p: &[V3], d| {
                self.group = id;
                self.plate(&p.iter().map(|&[x, y, z]| [x * sign, y, z]).collect::<Vec<_>>(), d);
            };
            // Collar bones, pauldrons and inset shoulder bearings.
            plate(1., &[[0., 0.48, 0.29], [0.19, 0.68, 0.13], [0.35, 0.70, -0.094], [0.65, 0.56, -0.08], [0.48, 0.47, 0.16], [0.18, 0.42, 0.29]], 0.13);
            plate(
                2.,
                &[
                    [0.55, 0.53, 0.06],
                    [0.70, 0.61, -0.044],
                    [0.90, 0.56, -0.046],
                    [1.04, 0.39, -0.05],
                    [0.99, 0.25, 0.16],
                    [0.81, 0.30, 0.26],
                    [0.68, 0.43, 0.22],
                ],
                0.28,
            );
            for j in 0..2 {
                let y = 0.28 - j as f32 * 0.16;
                plate(2., &[[0.75, y, 0.186], [0.91, y - 0.032, 0.182], [1.00, y - 0.064, 0.067], [0.968, y - 0.24, 0.07], [0.78, y - 0.15, 0.16]], 0.17);
            }
            // The breast plates wrap the aperture, leaving the central ring visible through the split.
            plate(
                1.,
                &[
                    [0.026, 0.455, 0.295],
                    [0.29, 0.40, 0.284],
                    [0.644, 0.472, 0.105],
                    [0.70, 0.235, 0.118],
                    [0.55, 0.047, 0.261],
                    [0.19, 0.005, 0.352],
                    [0.197, 0.275, 0.44],
                ],
                0.105,
            );
            plate(1., &[[0.66, 0.198, 0.099], [0.55, 0.0, 0.244], [0.207, -0.075, 0.343], [0.29, -0.149, 0.28], [0.567, -0.089, 0.211]], 0.07);
            for j in 0..4 {
                let y = -0.058 - 0.163 * j as f32;
                let x = 0.55 - 0.04 * j as f32;
                let z = 0.33 - 0.025 * j as f32;
                plate(
                    3. + j as f32,
                    &[
                        [0.013, y, z],
                        [0.142, y + 0.078, z + 0.01],
                        [x, y + 0.055, 0.055],
                        [x - 0.04, y - 0.091, 0.146],
                        [0.156, y - 0.085, z],
                        [0.013, y - 0.151, z],
                    ],
                    0.086,
                );
            }
            self.group = 2.;
            self.hoop([sign * 0.84, 0.02, 0.], [0.153, 0.207], 0.024, 0.06, true, 2.);
            self.hoop([sign * 0.84, -0.02, 0.], [0.153, 0.207], 0.009, 0., true, 3.);
            self.group = 0.;
            for j in 0..7 {
                let w = 0.32 + 0.051 * j as f32;
                self.face(
                    &[
                        [w * sign, 0.367, 0.35 - 0.39 * (w - 0.32)],
                        [(w + 0.023) * sign, 0.369, 0.347 - 0.39 * (w - 0.32)],
                        [(w + 0.066) * sign, 0.324, 0.339 - 0.39 * (w - 0.32)],
                        [(w + 0.041) * sign, 0.324, 0.341 - 0.39 * (w - 0.32)],
                    ],
                    3.,
                );
            }
        }
        for i in 0..6 {
            let rx = 0.43 - i as f32 * 0.013;
            self.hoop([0., -0.19 - 0.081 * i as f32, -0.027], [rx, 0.23], 0., 0.031, true, 2.);
        }
    }

    fn gauntlet(&mut self) {
        self.group = 10.;
        self.socket([0., 0.018, 0.158], 0.143);
        for s in [-1., 1.] {
            self.plate(
                &[
                    [s * 0.105, 0.245, 0.109],
                    [s * 0.294, 0.229, 0.031],
                    [s * 0.323, 0.07, 0.04],
                    [s * 0.237, -0.157, 0.089],
                    [s * 0.138, -0.171, 0.119],
                    [s * 0.153, 0.083, 0.14],
                ],
                0.128,
            );
        }
        self.plate(
            &[[-0.282, 0.245, 0.047], [-0.12, 0.289, 0.055], [0.107, 0.29, 0.058], [0.288, 0.233, 0.04], [0.136, 0.158, 0.14], [-0.123, 0.158, 0.14]],
            0.133,
        );
        for i in 0..3 {
            self.hoop([0., -0.177 - i as f32 * 0.051, -0.006], [0.221, 0.163], 0.009, 0.032, true, if i == 1 { 3. } else { 1. });
        }
        // Five digits with individual knuckles. The thumb comes forward
        // from the palm instead of in line with the other four fingers.
        for (finger, (x, y, angle, length, w)) in [
            (-0.242, -0.097, 0.845, 0.531, 0.092),
            (-0.217, 0.261, 0.177, 0.525, 0.066),
            (-0.066, 0.295, 0.024, 0.559, 0.069),
            (0.079, 0.278, -0.091, 0.502, 0.065),
            (0.217, 0.233, -0.241, 0.421, 0.057),
        ]
        .into_iter()
        .enumerate()
        {
            let mut base = [x, y, 0.];
            let mut h = 0.;
            for j in 0..3 {
                self.group = 11. + j as f32;
                let (s, c) = (angle as f32 - (if finger == 0 { 0.216 } else { 0.012 }) * j as f32).sin_cos();
                let len = length * [0.43, 0.316, 0.254][j];
                let rise = if finger == 0 { 0.063 } else { 0.009 * (j + 1) as f32 };
                let point = |u: f32, v: f32| [base[0] + u * w * c - s * v * len, base[1] + u * w * s + c * v * len, h + rise * v + (1. - u.abs()) * 0.024];
                let end = if j == 2 { 0.49 } else { 0.78 };
                self.plate(
                    &[
                        point(-0.74, 0.064),
                        point(-0.99, 0.24),
                        point(-0.87, 0.81),
                        point(-end, 0.971),
                        point(end, 0.971),
                        point(0.86, 0.79),
                        point(0.99, 0.23),
                        point(0.73, 0.064),
                    ],
                    w * 1.41,
                );
                self.face(&[point(-0.75, 0.), point(0.75, 0.), point(0.74, 0.091), point(-0.74, 0.091)], 2.);
                base = point(0., 1.);
                h += rise;
            }
        }
        for s in [-1., 1.] {
            self.group = 14.;
            self.plate(
                &[[0.012 * s, -0.304, 0.157], [0.23 * s, -0.32, 0.048], [0.319 * s, -0.717, 0.017], [0.199 * s, -0.814, 0.17], [0.012 * s, -0.732, 0.22]],
                0.122,
            );
            self.group = 15.;
            self.plate(&[[0.24 * s, -0.365, 0.04], [0.31 * s, -0.44, -0.045], [0.401 * s, -0.726, -0.092], [0.338 * s, -0.644, 0.079]], 0.126);
            self.face(&[[0.107 * s, -0.398, 0.18], [0.14 * s, -0.428, 0.17], [0.18 * s, -0.704, 0.18], [0.138 * s, -0.692, 0.188]], 3.);
        }
        self.group = 10.;
        self.hoop([0., -0.74, -0.011], [0.323, 0.255], 0.031, 0.033, true, 2.);
    }

    fn stand(&mut self, group: f32) {
        self.group = group;
        // A projection cone and emitting plane, cut into optical rings in the shader.
        self.face(&[[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]], 5.);
        self.face(&[[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]], 6.);
    }
}

pub(super) fn append(mesh: &mut Mesh) {
    let mut drawing = Drawing { mesh, group: 0. };
    drawing.breastplate();
    drawing.gauntlet();
    drawing.stand(0.);
    drawing.stand(10.);
}

pub(super) const VERTEX: &str = r#"
layout(location=0) in vec3 position;
layout(location=1) in vec3 face;
layout(location=2) in vec2 part;
uniform vec4 u_lens,u_deck,u_pose,u_drive,u_stage;
out vec3 local,screen,edge;
flat out int kind;
out float amount;
mat2 rotateBy(float a){float c=cos(a), s=sin(a);return mat2(c,s,-s,c);}
void main(){
    float t=u_drive.x, free=u_stage.x, ratio=u_lens.x;
    bool hand=part.y>9.;
    kind=int(part.x+.5);
    float side=hand?1.:-1., group=mod(part.y,10.);
    amount=u_deck.w*(1.-u_stage.y);
    float solo=u_stage.z;
    float explode=(.15+.61*solo+.27*u_pose.w)*(.5+.5*cos(.94*t+side*1.6));
    float size=u_deck.z*(hand?1.019:.809);
    vec2 shift=vec2(side*u_deck.x,u_deck.y+size*1.056);
    vec3 p=position;
    if(kind==5){
        p=vec3(position.x*.99,position.y*.91-.065,-.25);
    }else if(kind==6){
        p=vec3(position.x*1.12,-.985+.192*position.y,0.);
    }else{
        if(hand){
            if(group>0. && group<4.){
                float bend=group*(.074+.119*(.5+.5*sin(.92*t)));
                p.yz=vec2(.238,0.)+rotateBy(bend)*(p.yz-vec2(.238,0.));
                p.y+=group*explode*.05;
            }
            if(group>=4.) p.x+=sign(p.x)*explode*(group-3.)*.126;
            p.xy=rotateBy(-.133+.078*sin(.57*t))*p.xy;
        }else{
            if(group==2.) p.xy+=vec2(sign(p.x),.39)*explode*.28;
            if(group==1.) p.xyz+=vec3(.118*sign(p.x),.12,.105)*explode;
            if(group>=3.) p.y-=(group-2.)*explode*.042;
        }
        float yaw=side*.19+(hand?.39:.51)*sin(t*.366+side)+.25*u_pose.y;
        p.xz=rotateBy(yaw)*p.xz;
        p.yz=rotateBy(-.111+.114*cos(.67*t))*p.yz;
        p.y+=(hand?.017:.184)+.051*cos(.83*t+side);
    }
    edge=face;
    local=p;
    float w=1.-.185*p.z;
    screen=vec3(shift+p.xy*size/w,p.z);
    gl_Position=vec4(screen.x/ratio,screen.y,.947-.021*p.z,1.);
}
"#;

pub(super) const FRAGMENT: &str = r#"
in vec3 local,screen,edge;
flat in int kind;
in float amount;
uniform vec4 u_lens,u_pose,u_drive,u_stage;
layout(location=0) out vec4 colour;
float peak(float d){return exp(-d*d);}
void main(){
    vec3 ice=vec3(.054,.674,1.),gold=vec3(1.,.345,.032);
    float t=u_drive.x;
    float free=u_stage.x;
    float f=amount;
    vec3 light;
    if(kind==5){
        vec2 p=local.xy;
        float h=p.y+.984, x=p.x/(.12+h*.54);
        float beam=peak(1.57*x)*exp(-h*1.69);
        float dust=pow(max(0.,cos(73.*x+.25*t)),24.);
        light=ice*beam*(.092+.159*dust+.027*sin(17.*x-.46*t));
        light+=ice*peak(x*19.)*exp(-h*6.)*.42;
    }else if(kind==6){
        vec2 p=vec2(local.x,(local.y+.985)*6.26);
        float dist=length(p),a=atan(p.y,p.x);
        float aa=clamp(fwidth(dist),.006,.115);
        float circle=peak((dist-.59)/aa)*.193+peak((dist-.897)/aa)*.203;
        float arc=peak((dist-.766)/(.021+aa))*(.047+.743*smoothstep(.43,.58,sin(3.*a-.41*t)));
        float ticks=peak((dist-.998)/.055)*smoothstep(.55,.95,cos(72.*a));
        light=ice*(circle+arc+.316*ticks+.63*peak(dist*4.)+.032*peak(dist*1.2));
        light+=gold*peak((dist-.612)/(.018+aa))*peak(5.*sin(a+.29*t));
    }else if(kind==7){
        vec2 uv=2.*edge.xy-1.;
        float r=length(uv), a=atan(uv.y,uv.x+.0001);
        float iris=.5+.5*cos(a*12.+.46*t);
        float coils=peak((r-.566)*13.)*(.24+.42*iris);
        light=vec3(.39,.89,1.)*(1.68*peak(r*4.8)+.22*peak(r*2.)+.41*peak((r-.29)*53.)+coils);
        light*=u_drive.y*(.77+.22*u_drive.w+.08*sin(4.*t));
    }else{
        vec2 w=max(fwidth(edge.xy),vec2(.0001));
        vec2 distance=min(edge.xy,1.-edge.xy)/w;
        float d=edge.z>.5?min(distance.x,distance.y):distance.y;
        float wire=1.-smoothstep(.015,1.09,d);
        vec3 n=normalize(cross(dFdx(screen.xyz),dFdy(screen.xyz)));
        float rim=1.-abs(n.z);
        float scan=sin(.96*t+.25)*.923;
        float focus=peak((local.y-scan)*13.);
        float layer=mix(.29,1.,smoothstep(-.34,.4,local.z));
        float hatch=.59+.41*sin(236.*local.y+5.*t);
        vec3 blue=mix(vec3(.005,.235,.89),ice,.43+.57*layer);
        float strength=kind==0?.51:kind==1?.39:kind==2?.163:.49;
        float face=(kind==0?.046:.011)+.048*pow(rim,2.)+.013*hatch;
        float coupling=.26+1.26*smoothstep(.21,.98,u_drive.y);
        if(kind==3) blue=gold*coupling;
        if(kind==4) blue=vec3(.44,.91,1.)*coupling;
        light=blue*layer*(face+wire*strength)*(.77+.23*hatch);
        light+=(.044+.52*wire)*focus*layer*vec3(.29,.83,1.);
        light+=blue*peak((local.y-scan)*121.)*.39;
        float sweep=clamp((f-.28)*1.79,0.,1.);
        light*=1.-smoothstep(-1.28+2.55*sweep,-1.03+2.55*sweep,local.y);
    }
    float veil=smoothstep(.012,.43,f)*mix(.68,1.,free)*(.72+.42*u_drive.y);
    colour=vec4(light*veil,0.);
}
"#;

#[cfg(test)]
#[test]
fn reactor_projections_have_independent_emitters_and_articulated_fingers() {
    let mut m = Mesh::default();
    // The projected draw shares the buffer with an earlier opaque draw.
    m.vertices.push([0.; 8]);
    append(&mut m);
    assert_eq!(m.indices.len() % 3, 0);
    assert!(m.indices.iter().all(|i| (1..m.vertices.len()).contains(&(*i as usize))));
    let mut emitters = [[0; 3]; 2];
    let mut joints = [0; 3];
    for v in m.vertices.into_iter().skip(1) {
        assert!(v.iter().all(|x| x.is_finite()));
        assert!(v[..3].iter().all(|x| x.abs() < 1.1));
        assert!(v[3..6].iter().all(|x| (0.0..=1.0).contains(x)));
        let (kind, group) = (v[6] as usize, v[7] as usize);
        if kind >= 5 {
            emitters[group / 10][kind - 5] += 1;
        }
        if (11..=13).contains(&group) && kind == 0 {
            joints[group - 11] += 1;
        }
    }
    // A projector, optical rings and illuminated power socket in each view.
    assert_eq!(emitters, [[4; 3]; 2]);
    // Three independently moving knuckles on each of five octagonal digits.
    assert_eq!(joints, [5 * 8 * 3; 3]);
}
