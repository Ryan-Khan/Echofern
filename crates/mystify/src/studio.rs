//! Original Studio 95 desktop, printed grids and stereo illustrations.
use super::*;

pub const POCKET_PANEL: Color = Color::hex(0x102d4b);
const SEA_GLASS: Color = Color::hex(0x007e7c);

pub fn sea_lens(base: Material, blur: Option<f32>, player: bool) -> Material {
    Material {
        tint: Some(SEA_GLASS.fade(if player { 0.40 } else { 0.36 })),
        blur: blur.unwrap_or(16.).clamp(0., 64.),
        saturation: 1.38,
        refraction: 22.,
        depth: 16.,
        dark_range: if player { (0.025, 0.25) } else { (0.035, 0.33) },
        rim: 0.92,
        ..base
    }
}

pub const PAPER: Color = Color::hex(0xf8f4e8);
pub const PINE: Color = Color::hex(0x142a23);

/// Grid lines are anchored to the sheet, so they never move relative to its border.
pub fn grid(p: &mut Painter<'_>, a: Rect, step: f32, color: Color) {
    for i in 1..(a.width() / step).ceil() as i32 {
        p.fill(sub(a, step * i as f32, 0., 1., a.height()), 0., color);
    }
    for i in 1..(a.height() / step).ceil() as i32 {
        p.fill(sub(a, 0., step * i as f32, a.width(), 1.), 0., color);
    }
}

/// The three layers share the same grid for crisp, stepped edges at any DPI.
fn cloud(p: &mut Painter<'_>, x: f32, y: f32, u: f32, opacity: f32) {
    for (l, t, w, h, c) in [
        (4, 10, 40, 2, 0x76b7ae),
        (1, 9, 45, 2, 0xb7dfce),
        (5, 7, 37, 3, 0xdde9da),
        (11, 4, 25, 5, 0xe7eee0),
        (15, 2, 14, 6, 0xfffbed),
        (18, 0, 8, 3, 0xfffbed),
        (13, 3, 5, 3, 0xfffbed),
        (8, 5, 11, 3, 0xfffbed),
        (4, 7, 10, 2, 0xfffbed),
        (0, 9, 8, 1, 0xfffbed),
        (27, 3, 5, 3, 0xfffbed),
        (31, 5, 5, 3, 0xfffbed),
        (35, 6, 4, 3, 0xfffbed),
        (38, 8, 5, 1, 0xfffbed),
        (22, 8, 11, 2, 0xc5e0cf),
        (20, 9, 3, 1, 0xc5e0cf),
        (30, 7, 4, 1, 0xc5e0cf),
        (7, 13, 21, 1, 0x91d0c0),
        (31, 13, 6, 1, 0x91d0c0),
        (45, 12, 7, 1, 0xb8e3d5),
    ] {
        p.fill(
            rect(
                x + l as f32 * u,
                y + t as f32 * u,
                w as f32 * u,
                h as f32 * u,
            ),
            0.,
            Color::hex(c).fade(opacity),
        );
    }
}

pub fn win95(p: &mut Painter<'_>, a: Rect, setup: bool) {
    let (w, h) = (a.width(), a.height());
    let u = (w / 240.).round().clamp(2., 10.);
    let (high, low) = if setup {
        (0x14549a, 0x4cc6dc)
    } else {
        (0x123a78, 0x1599ba)
    };
    p.gradient(a, 0., Color::hex(high), Color::hex(low), vec2(0., 1.));
    for i in 0..32 {
        let (x, y) = (
            ((i * 73 + 13) % 199) as f32 * w / 199.,
            ((i * i * 27 + 21) % 197) as f32 * h / 197.,
        );
        let c = PAPER.fade(if i % 3 == 0 { 0.55 } else { 0.21 });
        p.fill(sub(a, x, y, 2., 2.), 0., c);
        if i % 3 == 0 {
            p.fill(sub(a, x - 3., y, 8., 2.), 0., c);
            p.fill(sub(a, x, y - 3., 2., 8.), 0., c);
        }
    }
    for (x, y, scale) in [
        (-0.05, 0.10, 1.),
        (0.16, 0.03, 0.49),
        (0.78, 0.055, 0.63),
        (0.94, 0.35, 0.97),
        (0.18, 0.33, 1.31),
        (0.49, 0.45, 1.64),
        (0.66, 0.18, 1.47),
        (0.33, 0.69, 1.64),
        (0.03, 0.54, 0.54),
        (-0.09, 0.79, 1.54),
        (0.17, 0.88, 0.77),
        (0.68, 0.87, 0.71),
        (0.81, 0.73, 1.29),
    ] {
        cloud(
            p,
            (a.left() + w * x).round(),
            (a.top() + h * y).round(),
            (scale * u).round().max(1.),
            if setup { 0.93 } else { 0.48 },
        );
    }
    let icons = [
        Icon::Desktop,
        Icon::Music,
        Icon::Star,
        Icon::Mic,
        Icon::Folder,
        Icon::Heart,
        Icon::Devices,
        Icon::Photo,
        Icon::Clock,
        Icon::Bell,
    ];
    for (i, (x, y)) in [
        (0.045, 0.043),
        (0.12, 0.24),
        (0.24, 0.032),
        (0.29, 0.081),
        (0.37, 0.043),
        (0.555, 0.028),
        (0.792, 0.028),
        (0.895, 0.072),
        (0.961, 0.041),
        (0.93, 0.28),
        (0.13, 0.65),
        (0.39, 0.38),
        (0.78, 0.61),
        (0.82, 0.941),
        (0.31, 0.96),
        (0.955, 0.84),
        (0.078, 0.94),
        (0.54, 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        // Keep both ends of the window title bar free of decorative icons.
        if y * h < 54. && (x * w < 144. || x * w > w - 124.) {
            continue;
        }
        // Leave the launchers, compact toolbar and transport strip clear.
        if !setup
            && (y * h > h - 130.
                || (y * h < 105.
                    && y * h > 29.
                    && (css::spotify() || x * w < 330. || x * w > w - 105.)))
        {
            continue;
        }
        let size = if i % 3 == 0 { 30. } else { 24. };
        p.icon(
            a.min + vec2(x * w, y * h),
            size,
            icons[i % icons.len()],
            WHITE.fade(if setup { 0.94 } else { 0.78 }),
        );
    }
}

/// Refract the wallpaper before drawing type or the controls on top of the lens.
pub fn studio_sheet(p: &mut Painter<'_>, a: Rect, alpha: f32, blur: f32) {
    studio_lens(p, a, alpha, blur, 18., StudioSurface::Grid);
}

/// Peripheral panes diffuse the wallpaper without overlaying the center grid.
pub fn studio_frost(p: &mut Painter<'_>, a: Rect, blur: f32, radius: f32, sea_glass: bool) {
    let (surface, scale) = if sea_glass && css::active().panel == Some(POCKET_PANEL) {
        (StudioSurface::Sea, 0.88)
    } else {
        (StudioSurface::Frost, 1.65)
    };
    studio_lens(p, a, 1., (blur * scale).clamp(0., 64.), radius, surface);
}

#[derive(PartialEq)]
enum StudioSurface {
    Grid,
    Frost,
    Sea,
}

fn studio_lens(p: &mut Painter<'_>, a: Rect, alpha: f32, blur: f32, radius: f32, surface: StudioSurface) {
    let material = Material {
        blur,
        refraction: 14.,
        depth: 15.,
        outer_refraction: 3.,
        outer_depth: 4.,
        saturation: 1.25,
        dispersion: 0.12,
        shadow: 0.24,
        dark_range: (0.28, 0.47),
        tint: None,
        glass_tint_response: 0.,
        ..Material::CLEAR
    };
    let sea = surface == StudioSurface::Sea;
    let material = if sea { sea_lens(material, Some(blur), a.width() > a.height()) } else { material };
    p.backdrop_glass(&Glass::new(a, radius, material).presence(alpha).darkness(1.));
    if surface == StudioSurface::Grid {
        p.gradient(a, radius, Color::hex(0x163e69).fade(0.55 * alpha),
                   Color::hex(0x031731).fade(0.74 * alpha), vec2(0.28, 1.));
        grid(p, a.shrink(6.), 24., Color::hex(0xa1d7ff).fade(0.047 * alpha));
    } else if sea {
        p.gradient(a, radius, Color::hex(0x9dffe9).fade(0.08 * alpha),
                   Color::hex(0x001f36).fade(0.30 * alpha), vec2(0.35, 1.));
    } else {
        let panel = css::active().panel.unwrap_or(POCKET_PANEL);
        let light = panel.lerp(accent_color(), 0.19);
        p.gradient(a, radius, light.fade(0.50 * alpha),
                   panel.lerp(Color::BLACK, 0.34).fade(0.70 * alpha), vec2(0.15, 1.));
    }
    p.stroke(a, radius, 1., Color::hex(0xd5faff).fade(0.48 * alpha));
    p.stroke(
        a.shrink(1.),
        radius - 1.,
        1.,
        Color::hex(0xb7dcff).fade(0.13 * alpha),
    );
}
pub fn track_tint(title: &str) -> Color {
    let key = title
        .bytes()
        .fold(5381u32, |v, b| v.wrapping_mul(33) ^ b as u32);
    Color::hex(
        [
            0x53d9fb, 0xffb660, 0xff8278, 0x59ebc2, 0x84adff, 0xffdc7d, 0x68d197,
        ][key as usize % 7],
    )
}
/// Small panes on the frosted library. Only the selected one has a lit base.
pub fn launcher(p: &mut Painter<'_>, a: Rect, t: f32, h: f32) {
    let glow = accent_color();
    let radius = css::active().button_radius.unwrap_or(13.);
    p.gradient(
        a,
        radius,
        Color::white(0.2 + 0.12 * h).lerp(glow.lerp(WHITE, 0.35).fade(0.96), t),
        glow
            .fade(0.13 + 0.2 * h)
            .lerp(glow.lerp(ink_color(), 0.13).fade(0.93), t),
        vec2(0.22, 1.),
    );
    p.stroke(a, radius, 1., Color::white(0.28 + 0.25 * h).lerp(WHITE, t));
    p.fill(sub(a, 11., 1., a.width() - 22., 1.), 1., WHITE.fade(0.32));
    p.fill(
        sub(a, 0.32 * a.width(), a.height() - 3., a.width() * 0.36, 2.),
        1.,
        glow.lerp(WHITE, t).fade(t),
    );
}

pub fn title_strip(p: &mut Painter<'_>, a: Rect) {
    p.gradient(
        a,
        11.,
        Color::hex(0x0e345d).fade(0.76),
        Color::hex(0x59d8ff).fade(0.28),
        vec2(1., 0.),
    );
    p.stroke(a, 11., 1., Color::white(0.33));
    for (i, c) in [0xf16a3d, 0xfbc458, 0x79c892].into_iter().enumerate() {
        let x = 12. + i as f32 * 15.;
        let y = (a.height() / 2. - 5.).round();
        p.fill(sub(a, x - 1., y - 1., 12., 12.), 6., Color::hex(0x10211b));
        p.fill(sub(a, x, y, 10., 10.), 5., Color::hex(c));
        p.fill(sub(a, x + 2., y + 1., 4., 2.), 1., Color::white(0.64));
    }
    for i in 0..7 {
        let x = a.width() - 39. + i as f32 * 4.;
        p.fill(sub(a, x, a.height() * 0.5 - 6., 2., 12.), 0., PINE);
        p.fill(
            sub(a, x + 2., a.height() * 0.5 - 6., 1., 12.),
            0.,
            PAPER.fade(0.5),
        );
    }
}

/// A twin-speaker portable stereo with a tuning scale, tape and transport keys.
pub fn stereo(p: &mut Painter<'_>, a: Rect) {
    let u = (a.width() / 62.).min(a.height() / 36.);
    let draw = |x: i32, y: i32, w: i32, h: i32| {
        let left = (a.center().x + (x - 31) as f32 * u).round();
        let top = (a.center().y + (y - 18) as f32 * u).round();
        rect(
            left,
            top,
            ((a.center().x + (x + w - 31) as f32 * u).round() - left).max(1.),
            ((a.center().y + (y + h - 18) as f32 * u).round() - top).max(1.),
        )
    };
    let mut t = |x, y, w, h, c| p.fill(draw(x, y, w, h), 0., Color::hex(c));
    let black = 0x0c201b;
    let shell = 0xeae4cd;
    let white = 0xfffdf3;
    for (x, y, w, h, c) in [
        (8, 0, 46, 3, black),
        (8, 2, 3, 6, black),
        (51, 2, 3, 6, black),
        (10, 1, 42, 1, 0x788073),
        (16, 5, 4, 3, 0xd75625),
        (21, 5, 4, 3, black),
        (26, 5, 4, 3, black),
        (31, 5, 4, 3, black),
        (36, 5, 4, 3, black),
        (1, 7, 60, 28, black),
        (0, 8, 62, 26, black),
        (3, 35, 7, 1, black),
        (52, 35, 7, 1, black),
        (1, 8, 60, 25, shell),
        (1, 8, 60, 1, white),
        (1, 9, 1, 23, white),
        (60, 9, 1, 24, 0x998c72),
        (2, 32, 58, 1, 0xb9ac91),
        (2, 33, 58, 1, 0x786e5b),
        (3, 10, 47, 4, black),
        (4, 11, 45, 2, 0x355b48),
        (32, 10, 1, 4, 0xff7e2c),
        (52, 10, 7, 4, 0xad4d23),
        (52, 10, 6, 3, 0xff8b3a),
        (22, 16, 18, 12, black),
        (23, 17, 16, 10, 0x978c71),
        (24, 18, 14, 8, 0xf4eedc),
        (24, 19, 14, 2, 0xe9692d),
        (25, 21, 12, 4, black),
        (26, 22, 2, 2, white),
        (34, 22, 2, 2, white),
        (30, 22, 2, 2, 0x987b50),
        (22, 29, 18, 2, black),
        (23, 29, 4, 1, 0xe66b38),
        (28, 29, 11, 1, 0xaba996),
    ] {
        t(x, y, w, h, c);
    }
    for i in 0..14 {
        t(5 + 3 * i, 11, 1, if i % 4 == 0 { 2 } else { 1 }, 0xd6d8b5);
    }
    for x in [12, 50] {
        for (w, h, c) in [
            (9, 5, black),
            (7, 7, black),
            (5, 8, black),
            (7, 5, 0x405345),
            (5, 6, 0x405345),
            (6, 4, black),
            (4, 5, black),
            (3, 2, 0x857f6f),
            (2, 3, 0x857f6f),
            (2, 2, 0xbeb9a3),
        ] {
            t(x - w, 23 - h, w * 2, h * 2, c);
        }
        t(x - 1, 21, 2, 1, white);
    }
}

pub fn tape_banner(ui: &mut Ui, n: usize) {
    let a = row(ui, 108.);
    let w = a.width();
    let mut p = ui.painter();
    p.gradient(
        a,
        14.,
        Color::hex(0xfff9e6).fade(0.94),
        Color::hex(0xc6f2ff).fade(0.80),
        vec2(0.87, 0.3),
    );
    grid(&mut p, a.shrink(4.), 16., Color::hex(0x857758).fade(0.13));
    p.stroke(a, 14., 1., Color::white(0.86));
    stereo(&mut p, sub(a, 14., 8., 155., 90.));
    if w > 558. {
        let width = (w - 438.).min(238.);
        let display = sub(a, w - width - 26., 30., width, 50.);
        p.fill(display.expand(10.), 9., Color::hex(0x365268));
        p.stroke(display.expand(10.), 9., 1., WHITE);
        p.fill(display.expand(7.), 6., POCKET_PANEL);
        spectrum(&mut p, display);
    }
    let x = 184.;
    p.fill(sub(a, x, 15., 106., 19.), 2., Color::hex(0x164d73));
    drop(p);
    center(
        ui,
        sub(a, x, 15., 106., 19.),
        "PLAYLIST",
        12.,
        Weight::Bold,
        Color::hex(0xfff9e9),
    );
    let title = if w > 412. { "Stereo 95" } else { "Stereo" };
    text(
        ui,
        sub(a, x, 36., w - x - 5., 33.),
        title,
        20.,
        Weight::Bold,
        PINE,
    );
    let label = if n == 1 {
        "1 song".into()
    } else {
        format!("{n} songs")
    };
    text(
        ui,
        sub(a, x, 69., w - x - 5., 23.),
        &label,
        15.,
        Weight::Medium,
        Color::hex(0x284969),
    );
}

/// Two pixel landscapes. Draw at a fixed logical resolution so large windows stay inexpensive.
pub fn landscape(p: &mut Painter<'_>, a: Rect, id: &str) {
    let forest = id == "pine-bay";
    let (sky, horizon, light, far, near) = if forest {
        (0x052737, 0x5ed8ae, 0xfff6bd, 0x28776b, 0x0a413c)
    } else {
        (0x421b30, 0xff8753, 0xffda80, 0x983b3c, 0x491f2c)
    };
    p.gradient(a, 0., Color::hex(sky), Color::hex(horizon), vec2(0., 0.82));
    let (w, h) = (a.width(), a.height());
    let u = (w.min(h) / 150.).round().max(2.);
    let mut block = |x: f32, y: f32, width: f32, height: f32, color: Color| {
        p.fill(sub(a, x, y, width, height), 0., color);
    };
    for i in 1..46 {
        let x = (i * 89 % 157) as f32 / 157. * w;
        let y = (i * i * 27 % 179) as f32 / 179. * h * 0.54;
        let c = Color::hex(light).fade(if i % 6 == 0 { 0.9 } else { 0.44 });
        block(x, y, u * 0.5, u * 0.5, c);
        if i % 6 == 0 {
            block(x - u, y, u * 2.5, u * 0.5, c);
            block(x, y - u, u * 0.5, u * 2.5, c);
        }
    }
    let radius = if forest { 9 } else { 12 };
    for i in -radius..=radius {
        let span = (((radius * radius - i * i) as f32).sqrt().round() + 0.5) * u;
        let stripe = if !forest && i > 0 && i % 2 == 0 { 0.35 } else { 1. };
        block(w * 0.90 - span, h * 0.22 + i as f32 * u, 2. * span, u * stripe, Color::hex(light));
    }
    for layer in 0..2 {
        let c = Color::hex(if layer == 0 { far } else { near });
        let stride = if forest { 3. } else { 7. + layer as f32 * 4. };
        for i in 0..(w / (u * stride)).ceil() as i32 {
            let x = i as f32 * u * stride;
            let seed = (i * 47 + i * i * 11 + layer * 41) % 97;
            let y = if forest {
                let ridge = (x / w * 13. + layer as f32 * 2.).sin() * 0.065 + (x / w * 24.).cos() * 0.025;
                h * (0.62 + ridge + 0.17 * layer as f32)
            } else {
                h * (0.42 + seed as f32 * 0.0028 + 0.19 * layer as f32)
            };
            let y = (y / u).round() * u;
            block(x, y, stride * u + 0.5, h - y, c);
            if forest {
                let size = u * (0.7 + seed as f32 * 0.014) * (1. + layer as f32 * 0.5);
                for j in 0..7 {
                    let half = [0.5, 1.5, 1., 2., 1.5, 2.5, 0.5][j];
                    block(x - half * size, y - (7 - j) as f32 * size, 2. * half * size, size + 0.5, c);
                }
            } else {
                if seed % 3 == 0 {
                    block(x + u, y - 2. * u, u * 4., u * 2., c);
                    block(x + 2. * u, y - 6. * u, u * 0.5, u * 4., c);
                }
                for j in 0..8 {
                    if (seed + j * 5) % 7 < 3 {
                        block(x + 1.5 * u, y + (j * 3 + 2) as f32 * u, (stride - 4.) * u, u, Color::hex(light).fade(0.58));
                    }
                }
            }
        }
    }
}
