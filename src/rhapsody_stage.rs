//! A miniature stage made of individual solids. The travelling piano path,
//! broken peristyle and gilded orbits pass the same camera as the debris.
//! Every piece has a stable world index, including on a backwards seek.

pub(super) const PIECES: i32 = 96 * 2 + 18 * 21 + 3 * 96 + 258;

pub(super) const VERTEX: &str = r#"
flat out mat3 v_axes;
flat out vec3 v_size;
flat out vec2 v_mat;
out vec3 v_local, v_world;

mat3 spin(float a){
    float c=cos(a), s=sin(a);
    return mat3(c,s,0., -s,c,0., 0.,0.,1.);
}
mat3 pitch(float a){
    float c=cos(a), s=sin(a);
    return mat3(1.,0.,0., 0.,c,s, 0.,-s,c);
}
mat3 yaw(float a){
    float c=cos(a), s=sin(a);
    return mat3(c,0.,-s, 0.,1.,0., s,0.,c);
}

// A step is one long ivory, with the accidental on the far edge. As the
// solo breaks over them the keys peel away one by one under gravity.
float bend(float z){
    return (.49+.065*z)*sin(z*.35+T*.13)+.6*sin(.072*T);
}
void main(){
    gl_Position=vec4(3.,3.,3.,1.);
    mat3 axes=mat3(1.);
    vec3 size, centre;
    float mat, key;
    int i=gl_InstanceID;
    if(i<192){
        if(PATH<.001)return;
        float id=float(i/2)+floor(TRAVEL/.475)-4.;
        bool black=i%2==1;
        float note=mod(id,7.);
        if(black && (note==2. || note==6.))return;
        float z=id*.475-TRAVEL+(black?.2375:0.);
        float curve=bend(z);
        key=hash(id+41.);
        float loose=smoothstep(.15+.52*key,.48+.5*key,FALL);
        vec3 dir=vec3(hash(15.+id)-.51,hash(id+109.)*1.6-.42,hash(21.+id)-.5);
        vec3 scatter=dir*(3.7+.35*z)*loose;
        scatter.y-=loose*loose*2.7 + loose*6.*(1.-smoothstep(2.4,8.,z));
        centre=vec3(curve,-1.13+.113*sin(.37*z+.64*T)+.04*z,z)+scatter;
        centre.y-=8.9*sq(1.-PATH);
        axes=yaw(-.26*(bend(z+.5)-bend(z-.5)))*spin(.054*cos(z*.31+.31*T));
        if(black)centre+=axes*vec3(-.386,.185,0.);
        axes=axes*pitch(5.*dir.x*loose)*spin(4.6*dir.y*loose);
        size=black?vec3(.666,.107,.115):vec3(1.05,.101,.225);
        mat=black?1.:0.;
    }else if((i-=192)<378){
        if(GATE<.001)return;
        float band=float(i/42)+floor(TRAVEL/5.6)-1.;
        float side=i%42<21?1.:-1.;
        float z=band*5.6-TRAVEL;
        int part=i%21;
        key=hash(band+21.*side);
        float height=3.31+key*2.9;
        // Each pair loses its footing at a different distance. The bases
        // accelerate down past the lens as the free ends swing in an arc.
        float age=FALL*(1.-smoothstep(-2.,24.+8.*key,z));
        vec3 foot=vec3(side*(4.48+.65*sin(band)+1.4*age),-1.91-6.*(1.-GATE),z);
        foot.y-=(5.4+3.1*key)*sq(age);
        float lean=age*(hash(band+side*7.)-.56)*2.7;
        axes=spin(side*(.058*sin(band*1.14)+lean))*pitch(lean*.53);
        if(part<16){
            float phi=float(part)*PI/8.;
            centre=foot+axes*vec3(.365*cos(phi),height*.5,.365*sin(phi));
            size=vec3(.054,height*.5,.081);
            axes=axes*yaw(-phi);
            mat=2.;
        }else{
            float y=part==16?.14:height+.092+float(part-17)*.161;
            float w=part==16?.545:.485+.064*float(part-17);
            size=vec3(w,part==16?.144:.079,w);
            mat=(part==17 || part==19)?3.:2.;
            float flung=max(0.,age-.35*key)*float(part-16);
            centre=foot+axes*vec3(.26*flung,y-.33*flung*flung,flung*side);
            axes=axes*yaw(.14+flung*.73)*pitch(flung*.29);
        }
    }else if((i-=378)<288){
        if(GATE<.001)return;
        float ring=float(i/96)+floor((TRAVEL+5.)/18.);
        float z=ring*18.-TRAVEL;
        float angle=float(i%96)*PI/48.+T*.033*sin(ring+1.);
        key=hash(float(i%96)+ring*96.);
        mat3 plane=spin(.24*sin(ring))*yaw(.46*sin(ring*16.)+.13*cos(T*.14))*pitch(.33*sin(T*.05+ring));
        float r=4.8+.41*sin(2.7*ring);
        vec3 hub=vec3(1.13*sin(ring*7.),.67+sin(ring)*.79-10.*sq(1.-GATE),z);
        float age=FALL*(1.-smoothstep(-7.,31.,z));
        float split=(.26*FALL+age)*smoothstep(.21,.98,key);
        float h=angle+.13*split;
        centre=hub+plane*vec3((r+2.7*split)*cos(h),(r+2.7*split)*sin(h)-4.*sq(split),split*3.1);
        axes=plane*spin(h+.89*split)*pitch((key-.3)*split*8.);
        size=vec3(i%4==0?.21:.128,r*.0313,.225);
        mat=i%4==0?3.:2.;
    }else{
        i-=288;
        key=hash(float(i)+234.);
        float h=hash(float(i)+111.);
        float side=i%2==0?1.:-1.;
        float z=mod(h*42.-TRAVEL,42.);
        float cycle=fract(hash(float(i)+19.)+T*(.052+.106*key));
        float weight=smoothstep(.0,.13,cycle)*(1.-smoothstep(.89,1.,cycle));
        float tumble=FALL*(.49+key)*weight;
        float mote=.019*sq(h)*weight;
        if(tumble+mote<.001)return;
        float radius=mote+tumble*(.023+.185*sq(sq(h)));
        radius*=1.-smoothstep(33.,42.,z);
        centre=vec3(side*(1.17+6.6*hash(float(i)+3.))+sin(T*.36+key*16.)+2.*cycle*side,
                    (9.5+key*3.2)*(1.-cycle*cycle*1.94)-3.,z);
        axes=spin(h*44.+cycle*(4.+12.*key))*pitch(cycle*14.+key)*yaw(T*.46+h);
        size=radius*vec3(.83,.52+key*2.,.18+.48*h);
        mat=(FALL<.12 || key<.20)?4.:(i%4==0?3.:2.);
    }
    if(centre.z+length(size)<.19 || centre.y+length(size)<water())return;
    // Leave an open channel for the camera as the debris passes it.
    centre.x+=centre.x*inversesqrt(.54+sq(centre.x))*FALL*3.1*(1.-smoothstep(1.,6.,centre.z));
    int corner=gl_VertexID%6;
    int side=gl_VertexID/6;
    float u=(corner==1 || corner==2 || corner==4)?1.:-1.;
    float v=(corner==0 || corner==1 || corner==3)?-1.:1.;
    float s=side%2==0?1.:-1.;
    vec3 local=side<2?vec3(s,u,v):side<4?vec3(v,s,u):vec3(u,v,s);
    v_local=local*size;
    v_size=size;
    v_axes=axes;
    v_mat=vec2(mat,key);
    v_world=centre+axes*v_local;
    float z=v_world.z;
    vec2 point=v_world.xy;
    if(u_mirror!=0)point.y=2.*water()-point.y;
    vec2 p=turn(roll())*(point*focal()+vec2(0.,horizon()*z));
    gl_Position=vec4(p.x/ASPECT,p.y,z*1.003-.36,z);
}
"#;

pub(super) const FRAGMENT: &str = r#"
flat in mat3 v_axes;
flat in vec3 v_size;
flat in vec2 v_mat;
in vec3 v_local, v_world;
out vec4 colour;
void main(){
    if(v_world.y<water())discard;
    float key=v_mat.y;
    float mat=v_mat.x;
    vec3 margins=max(vec3(0.),v_size-abs(v_local));
    float bevel=min(.023,.163*min(min(v_size.x,v_size.y),v_size.z));
    vec3 b=smoothstep(vec3(0.),vec3(bevel),bevel-margins);
    vec3 n=normalize(v_axes*(b*sign(v_local)));
    vec3 v=normalize(-v_world);
    vec3 l=normalize(vec3(skyPoint()-vec2(0.,horizon()),focal()));
    vec3 h=normalize(l+v);
    float diffuse=max(0.,dot(n,l));
    float edge=pow(1.-sat(dot(n,v)),4.);
    float mirror=pow(sat(dot(n,h)),48.);
    float top=sat(.5+.5*n.y);
    float z=v_world.z;
    vec3 tint=fire();
    vec3 hemi=mix(high()*.19,vec3(.39,.55,.72)+fire()*.32,top*top);
    vec3 aura=mix(mix(vec3(.135,.27,.54),vec3(.36,.19,.076),DAWN),vec3(.36,.044,.008),RED);
    vec3 albedo;
    float trim=0.;
    float glow=0.;
    if(mat<1.5){
        albedo=mat<.5?vec3(.83,.71,.55):vec3(.012,.018,.028);
        float border=min(max(margins.x,margins.z),max(margins.x,margins.y));
        trim=1.-smoothstep(.006,.013,abs(border-.04));
        glow=.114+.09*cos(z*.84+.72*T);
    }else{
        float patina=fbm(v_world.xy*3.+vec2(0.,TRAVEL+z));
        float marble=fbm(v_local.xy*5.+v_local.z*7.+key*59.);
        albedo=mat<2.5?vec3(.079,.093,.149)*(.42+.92*marble):vec3(.65,.31,.069)*(.63+.6*marble);
        float d=min(min(max(margins.x,margins.z),max(margins.y,margins.x)),max(margins.y,margins.z));
        trim=1.-smoothstep(.004,.012,abs(d-.029));
        glow=(.097+.056*sin(T*.62+key*2.7)+.21*STRIKE)*(.63+patina);
        if(mat==3.)glow*=2.6;
    }
    float ao=.52+.48*smoothstep(0.,.54,v_world.y-water());
    float incoming=sat(.38+.55*cos(v_world.x*2.1+z*.74));
    vec3 c=albedo*ao*(hemi*.21+tint*diffuse*(.45+.73*incoming)+aura*(.17+.53*STRIKE));
    // Broad sky reflections alongside fine gilded edges. The bright band
    // stays at the horizon as the debris turns through it.
    vec3 reflected=reflect(-v,n);
    float band=1./(1.+sq((reflected.y+.12*reflected.x-.08)/.049));
    float polish=mat==3.?.51:(mat<1.5?.22:.104);
    c+=mix(aura,tint,.39)*polish*(band+.24*top)*(edge+.38);
    c+=tint*(edge*.24+mirror*(mat<1.5?1.13:1.75)+pow(sat(dot(n,normalize(vec3(.4,.6,-.6)))),9.)*.073);
    c+=gold()*(trim*glow+max(0.,dot(b,b)-1.)*.21);
    if(mat>3.5)c=gold()*vec3(3.1,2.3,1.9);
    float distanceFog=1.-exp(-.054*max(z-3.0,0.));
    vec3 mist=aura*.47+tint*.055;
    c=mix(c,mist,distanceFog);
    c*=.43+.57*smoothstep(.22,3.8,z);
    if(u_mirror!=0){
        colour=vec4(c*.52,.46*exp(-.15*(v_world.y-water())));
    } else {
        colour=vec4(c,1.);
    }
}
"#;
