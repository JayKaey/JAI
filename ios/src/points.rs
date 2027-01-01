//! The points on the pane for the fingers (Sir, 2027-01-01: they should "react to the touch", "in like a sphere"): at rest a flat grid.
//! Under a finger they rise to half a ball, which glides after it, is drawn out by its speed and sinks where the finger was lifted; two
//! that come near each other flow into one. Points alone, in one colour, and no lines between them, nor waves. Drawn by the graphics chip,
//! on a thread of its own, and only while something moves.

/// A ball under a finger.
#[derive(Clone, Debug)]
pub struct Ball {
    /// The finger's name, where it is, and whether it is down.
    of: u32,
    finger: [f32; 2],
    down: bool,
    /// Where the ball is, and how fast it runs (points a second).
    pub at: [f32; 2],
    pub runs: [f32; 2],
    /// How large it is (1: whole): beside another finger there is less room for it.
    pub wide: f32,
    /// How far it has risen (1: whole; a little more for a moment), and how fast it does.
    pub high: f32,
    speed: f32,
}

#[derive(Default)]
pub struct Points {
    pub balls: Vec<Ball>,
}

/// As many as the chip is told of.
pub const MOST: usize = 10;
/// How large half a ball is (points from its middle to its edge).
pub const LARGE: f32 = 88.0;

impl Ball {
    /// How much longer than wide it is at this speed.
    pub fn drawn_out(&self) -> f32 {
        1.0 + (self.runs[0].hypot(self.runs[1]) / 3200.0).min(0.34)
    }
}

impl Points {
    /// So much later (s), with these fingers down (a name each, and where it is). Whether anything still moves.
    pub fn step(&mut self, dt: f32, fingers: &[(u32, [f32; 2])]) -> bool {
        for ball in &mut self.balls {
            ball.down = false;
        }
        // (Beside another finger it is a little smaller: so one sees how the two find each other, and part again.)
        let room = |at: [f32; 2]| fingers.iter().filter(|(_, other)| *other != at).map(|(_, other)| 0.4 * (other[0] - at[0]).hypot(other[1] - at[1]) / LARGE).fold(1.0f32, f32::min).max(0.76);
        for (of, at) in fingers {
            if let Some(ball) = self.balls.iter_mut().find(|ball| ball.of == *of) {
                (ball.down, ball.finger) = (true, *at);
            } else {
                self.balls.push(Ball { of: *of, finger: *at, down: true, at: *at, runs: [0.0; 2], wide: room(*at), high: 0.0, speed: 0.0 });
            }
        }
        // (Springs: it overshoots a little as it rises and as it comes to rest, and sinks softly.)
        const PIECE: f32 = 1.0 / 240.0;
        for _ in 0..(dt.clamp(0.0, 0.1) / PIECE).ceil() as usize {
            for ball in &mut self.balls {
                let (pull, brake) = if ball.down { (420.0, 24.0) } else { (150.0, 19.0) };
                ball.speed += (pull * (f32::from(u8::from(ball.down)) - ball.high) - brake * ball.speed) * PIECE;
                ball.high += ball.speed * PIECE;
                for way in 0..2 {
                    let away = ball.finger[way] - ball.at[way];
                    ball.runs[way] += (900.0 * away - 40.0 * ball.runs[way]) * PIECE;
                    ball.at[way] += ball.runs[way] * PIECE;
                }
                // (However fast the finger is, it stays under the ball.)
                let far = (ball.finger[0] - ball.at[0]).hypot(ball.finger[1] - ball.at[1]);
                if ball.down && far > 64.0 {
                    ball.at = std::array::from_fn(|way| ball.finger[way] - (ball.finger[way] - ball.at[way]) * 64.0 / far);
                }
            }
        }
        for ball in &mut self.balls {
            if ball.down {
                ball.wide += (room(ball.finger) - ball.wide) * (1.0 - (-14.0 * dt.max(0.0)).exp());
            }
        }
        self.balls.retain(|ball| ball.down || ball.high > 0.004);
        let rests = |ball: &Ball| ball.down && (ball.high - 1.0).abs() < 0.002 && ball.speed.abs() < 0.02 && ball.runs[0].hypot(ball.runs[1]) < 1.0 && (ball.finger[0] - ball.at[0]).hypot(ball.finger[1] - ball.at[1]) < 0.2 && (room(ball.finger) - ball.wide).abs() < 0.002;
        !self.balls.iter().all(rests)
    }
}

#[cfg(target_os = "ios")]
pub use drawn::Grid;

#[cfg(target_os = "ios")]
mod drawn {
    use super::{Points, LARGE, MOST};
    use crate::him::{bytes, hex, Place};
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::ProtocolObject;
    use objc2_core_foundation::CGSize;
    use objc2_foundation::NSString;
    use objc2_metal::*;
    use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer, CATransaction};
    use std::sync::{Arc, Condvar, Mutex, MutexGuard};
    use std::time::Instant;

    const SHADERS: &str = "
#include <metal_stdlib>
using namespace metal;
struct All { float2 size; float2 from; float4 ink; float step; float large; uint across; uint down; uint balls; float spare[3]; };
struct Ball { float2 at; float high; float drawn; float2 runs; float wide; float spare; };
struct Spot { float4 at [[position]]; float2 of; float4 light; float soft; };
constant float2 CORNERS[6] = { float2(-1, -1), float2(1, -1), float2(-1, 1), float2(-1, 1), float2(1, -1), float2(1, 1) };

// How high the ground is at a point (1: as high as half a ball), and which way it slopes down. Each ball is a drop: what two of them that
// are near each other give together is one ground.
struct Ground { float high; float2 slope; };
static Ground ground(float2 p, constant All &a, constant Ball *balls) {
    float f = 0; float2 falls = float2(0);
    for (uint i = 0; i < a.balls; i++) {
        float2 d = p - balls[i].at; float fast = length(balls[i].runs), far = 1.5 * a.large * balls[i].wide;
        // (Drawn out the way it runs, and as much narrower.)
        float2 u = fast > 1.0 ? balls[i].runs / fast : float2(1, 0), side = float2(-u.y, u.x), as = float2(balls[i].drawn, 1.0 / sqrt(balls[i].drawn)) * far;
        float2 q = float2(dot(d, u), dot(d, side)) / as; float s = dot(q, q); if (s >= 1.0) { continue; }
        f += balls[i].high * (1.0 - s) * (1.0 - s); q /= as; falls += balls[i].high * 4.0 * (1.0 - s) * (u * q.x + side * q.y);
    }
    Ground g; g.high = 0; g.slope = float2(0); float root = sqrt(max(f, 0.0)), up = (root - 0.5556) / 0.4444; if (up <= 0.0) { return g; }
    g.high = min(sqrt(up), 1.3); g.slope = falls / (2.0 * root * 0.4444) * a.large * 0.5; return g;
}
vertex Spot point(uint v [[vertex_id]], uint n [[instance_id]], constant All &a [[buffer(0)]], constant Ball *balls [[buffer(1)]]) {
    // (Where the ground has risen, one more lies in the middle of every four.)
    uint x = n % a.across, y = n / a.across; bool always = x % 2 == 0 && y % 2 == 0, more = x % 2 == 1 && y % 2 == 1; float2 p = a.from + float2(x, y) * a.step * 0.5, at = p; Ground g = ground(p, a, balls);
    float risen = smoothstep(0.0, 0.5, g.high), there = always ? 1.0 : more ? risen : 0.0; Spot s; s.at = float4(2, 2, 2, 1); s.of = float2(0); s.light = float4(0); s.soft = 1; if (there < 0.01) { return s; }
    // (Seen from above and a little from the front: wide apart on top, close together where it is steep, and what lies behind it is hidden.)
    float steep = length(g.slope); if (steep > 0.01) { float m = min(steep, 1.0); at += g.slope / steep * a.large * 0.62 * (sin(m * 1.5708) - m) * risen; }
    at.y -= 0.36 * a.large * g.high; float3 looks = normalize(float3(g.slope, max(g.high, 0.02))); there *= mix(1.0, smoothstep(-0.02, 0.22, dot(looks, float3(0, 0.339, 0.941))), risen);
    float lamp = max(0.0, dot(looks, normalize(float3(-0.55, -0.35, 0.76)))), lit = saturate(0.16 + 0.84 * lamp * lamp) * risen, top = min(g.high, 1.0);
    float half_ = 1.05 + 0.2 * lit + 0.3 * top, seen = mix(0.34, 1.0, lit) * there, room = half_ * (1.0 + 3.0 * lit) + 1.0; float2 on = at + CORNERS[v] * room;
    s.at = float4(2.0 * on.x / a.size.x - 1.0, 1.0 - 2.0 * on.y / a.size.y, 0.0, 1.0); s.of = CORNERS[v] * room; s.soft = half_; s.light = float4(a.ink.rgb * seen, seen); return s;
}
fragment float4 dot_(Spot s [[stage_in]]) {
    float r = length(s.of), core = 1.0 - smoothstep(s.soft - 0.5, s.soft + 0.5, r), glow = exp(-r * r / (s.soft * s.soft * 3.4)) * 0.26 * saturate((s.light.a - 0.34) * 1.5);
    return s.light * saturate(core + glow);
}";

    /// How far apart the points stand.
    const STEP: f32 = 22.0;

    #[repr(C)]
    struct All {
        size: [f32; 2],
        from: [f32; 2],
        ink: [f32; 4],
        step: f32,
        large: f32,
        across: u32,
        down: u32,
        balls: u32,
        spare: [f32; 3],
    }

    /// What the fingers' page says: how large the pane is, its colour, and the fingers on it.
    #[derive(Default)]
    struct Said {
        size: (f64, f64),
        sharp: f64,
        ink: [f32; 4],
        fingers: Vec<(u32, [f32; 2])>,
        new: bool,
    }

    pub struct Grid {
        pub layer: Retained<CAMetalLayer>,
        said: Arc<(Mutex<Said>, Condvar)>,
    }

    impl Grid {
        pub fn new() -> Self {
            let grid = Self { layer: CAMetalLayer::new(), said: Arc::default() };
            grid.layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            grid.layer.setFramebufferOnly(true);
            grid.layer.setOpaque(false);
            let (place, said) = (Place(grid.layer.clone()), Arc::clone(&grid.said));
            let _ = std::thread::Builder::new().name("points".into()).spawn(move || draws(place, &said));
            grid
        }

        fn says(&self, what: impl FnOnce(&mut Said)) {
            let mut said: MutexGuard<'_, Said> = self.said.0.lock().unwrap_or_else(|e| e.into_inner());
            what(&mut said);
            said.new = true;
            self.said.1.notify_one();
        }

        pub fn stands(&self, size: (f64, f64), sharp: f64) {
            self.says(|said| (said.size, said.sharp) = (size, sharp));
        }

        /// The colour of the points, and of the balls they make (Sir, 2027-01-01: "in the color of the points"): "#eef3f7".
        pub fn dresses(&self, ink: &str) {
            let c = hex(ink);
            self.says(|said| said.ink = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255].map(|part| f32::from(part) / 255.0));
        }

        pub fn fingers(&self, all: Vec<(u32, [f32; 2])>) {
            self.says(|said| said.fingers = all);
        }
    }

    fn draws(Place(layer): Place, said: &(Mutex<Said>, Condvar)) {
        // SAFETY: how urgent this thread is, as the one of the fingers.
        unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
        let Some((orders, way)) = autoreleasepool(|_| {
            let chip = MTLCreateSystemDefaultDevice()?;
            let library = chip.newLibraryWithSource_options_error(&NSString::from_str(SHADERS), None).map_err(|e| eprintln!("points: {e}")).ok()?;
            let way = MTLRenderPipelineDescriptor::new();
            way.setVertexFunction(library.newFunctionWithName(&NSString::from_str("point")).as_deref());
            way.setFragmentFunction(library.newFunctionWithName(&NSString::from_str("dot_")).as_deref());
            // SAFETY: the first colour there always is.
            let colour = unsafe { way.colorAttachments().objectAtIndexedSubscript(0) };
            colour.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            colour.setBlendingEnabled(true);
            colour.setSourceRGBBlendFactor(MTLBlendFactor::One);
            colour.setSourceAlphaBlendFactor(MTLBlendFactor::One);
            colour.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            colour.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            let way = chip.newRenderPipelineStateWithDescriptor_error(&way).map_err(|e| eprintln!("points: {e}")).ok()?;
            layer.setDevice(Some(&chip));
            Some((chip.newCommandQueue()?, way))
        }) else { return };
        let (mut points, mut last, mut moves) = (Points::default(), Instant::now(), false);
        loop {
            let (size, sharp, ink, fingers) = {
                let mut all = said.0.lock().unwrap_or_else(|e| e.into_inner());
                while !all.new && !moves {
                    all = said.1.wait(all).unwrap_or_else(|e| e.into_inner());
                    last = Instant::now();
                }
                all.new = false;
                (all.size, all.sharp, all.ink, all.fingers.clone())
            };
            let dt = last.elapsed().as_secs_f32();
            last = Instant::now();
            moves = points.step(dt, &fingers);
            if size.0 < 1.0 || size.1 < 1.0 {
                continue;
            }
            autoreleasepool(|_| {
                let large = CGSize::new(size.0 * sharp, size.1 * sharp);
                if layer.drawableSize() != large {
                    CATransaction::begin();
                    CATransaction::setDisableActions(true);
                    layer.setDrawableSize(large);
                    CATransaction::commit();
                }
                let Some(onto) = layer.nextDrawable() else { return };
                let (wide, high) = (size.0 as f32, size.1 as f32);
                // (With those between them, which lie there where the ground has risen.)
                let (across, down) = ((wide / STEP) as u32 * 2 + 1, (high / STEP) as u32 * 2 + 1);
                let all = All { size: [wide, high], from: [(wide - (across - 1) as f32 * STEP / 2.0) / 2.0, (high - (down - 1) as f32 * STEP / 2.0) / 2.0], ink, step: STEP, large: LARGE, across, down, balls: points.balls.len().min(MOST) as u32, spare: [0.0; 3] };
                let mut balls: Vec<[f32; 8]> = points.balls.iter().take(MOST).map(|ball| [ball.at[0], ball.at[1], ball.high.max(0.0), ball.drawn_out(), ball.runs[0], ball.runs[1], ball.wide, 0.0]).collect();
                // (The list may not be empty for the chip.)
                if balls.is_empty() {
                    balls.push([0.0; 8]);
                }
                let pass = MTLRenderPassDescriptor::renderPassDescriptor();
                // SAFETY: the first colour there always is.
                let colour = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
                colour.setTexture(Some(&onto.texture()));
                colour.setLoadAction(MTLLoadAction::Clear);
                colour.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
                colour.setStoreAction(MTLStoreAction::Store);
                let Some(order) = orders.commandBuffer() else { return };
                let Some(pen) = order.renderCommandEncoderWithDescriptor(&pass) else { return };
                for (n, what) in [bytes(std::slice::from_ref(&all)), bytes(&balls)].into_iter().enumerate() {
                    if let Some((from, long)) = what {
                        // SAFETY: that many bytes lie there, and they are copied.
                        unsafe { pen.setVertexBytes_length_atIndex(from, long, n) };
                    }
                }
                pen.setRenderPipelineState(&way);
                // SAFETY: six corners for each point, made by the chip itself.
                unsafe { pen.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::Triangle, 0, 6, (across * down) as usize) };
                pen.endEncoding();
                order.presentDrawable(ProtocolObject::from_ref(&*onto));
                order.commit();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many seconds at 120 pictures each, with these fingers; whether it still moves, and how high the first ball ever was.
    fn goes(points: &mut Points, secs: f32, fingers: &[(u32, [f32; 2])]) -> (bool, f32) {
        let (mut moves, mut top) = (true, 0.0f32);
        for _ in 0..(secs * 120.0) as usize {
            moves = points.step(1.0 / 120.0, fingers);
            top = top.max(points.balls.first().map_or(0.0, |ball| ball.high));
        }
        (moves, top)
    }

    #[test]
    fn a_ball_rises_under_a_finger_and_sinks_when_it_is_gone() {
        let mut points = Points::default();
        assert!(!points.step(0.01, &[]), "nothing moves by itself");
        let finger = [(7, [100.0, 200.0])];
        let (_, top) = goes(&mut points, 0.25, &finger);
        assert!((1.0..1.2).contains(&top), "{top}");
        // A finger that rests costs nothing after a moment.
        assert!(!goes(&mut points, 1.5, &finger).0);
        assert!((points.balls[0].high - 1.0).abs() < 0.01);
        // It moves: the ball runs after it, drawn out, and is there in a moment.
        goes(&mut points, 0.05, &[(7, [160.0, 200.0])]);
        let ball = &points.balls[0];
        assert!(ball.at[0] > 100.0 && ball.at[0] < 160.0 && ball.runs[0] > 200.0 && ball.drawn_out() > 1.05, "{ball:?}");
        goes(&mut points, 0.6, &[(7, [160.0, 200.0])]);
        let ball = &points.balls[0];
        assert!((ball.at[0] - 160.0).abs() < 1.0 && ball.drawn_out() < 1.01, "{ball:?}");
        let (moves, _) = goes(&mut points, 2.0, &[]);
        assert!(!moves && points.balls.is_empty());
    }

    /// However fast a finger runs, it never loses its ball; lifted in full run, the ball sinks there.
    #[test]
    fn a_ball_never_loses_its_finger_and_stays_where_that_was_lifted() {
        let mut points = Points::default();
        for n in 0..60 {
            let at = [n as f32 * 20.0, 300.0];
            points.step(1.0 / 120.0, &[(1, at)]);
            assert!((points.balls[0].at[0] - at[0]).abs() <= 64.1, "{:?}", points.balls[0]);
        }
        for _ in 0..30 {
            points.step(1.0 / 120.0, &[]);
            assert!(points.balls.iter().all(|ball| (ball.at[0] - 1180.0).abs() < 70.0), "{:?}", points.balls);
        }
        assert!(!goes(&mut points, 2.5, &[]).0 && points.balls.is_empty());
    }

    #[test]
    fn beside_another_finger_it_is_a_little_smaller() {
        let mut points = Points::default();
        goes(&mut points, 0.5, &[(1, [100.0, 300.0]), (2, [170.0, 300.0])]);
        assert!(points.balls.iter().all(|ball| (0.75..0.78).contains(&ball.wide)), "{:?}", points.balls);
        let (moves, _) = goes(&mut points, 1.5, &[(1, [60.0, 300.0]), (2, [320.0, 300.0])]);
        assert!(points.balls.iter().all(|ball| ball.wide > 0.99) && !moves);
    }

    #[test]
    fn many_fingers_at_once_keep_their_balls_in_bounds() {
        let mut points = Points::default();
        for n in 0..600u32 {
            let fingers: Vec<_> = (0..n % 12).map(|k| (n / 7 * 20 + k, [n as f32 * 15.0, k as f32 * 40.0])).collect();
            points.step(1.0 / 120.0, &fingers);
            assert!(points.balls.iter().all(|ball| ball.high.is_finite() && ball.high < 1.3 && ball.at[0].is_finite()));
        }
    }
}
