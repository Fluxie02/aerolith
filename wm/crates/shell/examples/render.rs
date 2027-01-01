//! `cargo run --release --example render -- <dir>`: every surface and panel as
//! it would appear on screen.

mod common;

use aerolith_shell::{Job, Painter, Surface, Ui};
use aerolith_types::{Panel, Rect};
use std::path::Path;

/// Blends premultiplied BGRA onto the premultiplied RGBA frame.
fn composite(frame: &mut [u8], fw: i32, fh: i32, pic: &common::Picture, x: i32, y: i32) {
    for py in 0..pic.height as i32 {
        for px in 0..pic.width as i32 {
            let (dx, dy) = (x + px, y + py);
            if dx < 0 || dy < 0 || dx >= fw || dy >= fh {
                continue;
            }
            let s = ((py * pic.width as i32 + px) * 4) as usize;
            let d = ((dy * fw + dx) * 4) as usize;
            let src = &pic.pixels[s..s + 4];
            let inv = 255 - src[3] as u32;
            for (i, c) in [src[2], src[1], src[0], src[3]].into_iter().enumerate() {
                frame[d + i] = (c as u32 + frame[d + i] as u32 * inv / 255).min(255) as u8;
            }
        }
    }
}

struct Shot<'a> {
    name: &'a str,
    surfaces: &'a [Surface],
    panel: Option<Panel>,
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "render".into());
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).expect("create output directory");
    let only = std::env::args().nth(2);
    let mut painter = Painter::new();

    use Surface::{Bar, Ground, Lock, Notices, Osd};
    let base: &[Surface] = &[Ground, Bar];
    let mut shots = vec![
        Shot {
            name: "desktop",
            surfaces: &[Ground, Bar],
            panel: None,
        },
        Shot {
            name: "notices-osd",
            surfaces: &[Ground, Bar, Notices, Osd],
            panel: None,
        },
        Shot {
            name: "hatch-open",
            surfaces: &[Ground, Bar],
            panel: None,
        },
        Shot {
            name: "lock",
            surfaces: &[Lock],
            panel: None,
        },
    ];
    for (name, panel) in [
        ("launcher", Panel::Launcher),
        ("overview", Panel::Overview),
        ("system", Panel::System),
        ("controls", Panel::Controls),
        ("notifications", Panel::Notifications),
        ("session", Panel::Session),
        ("settings", Panel::Settings),
        ("help", Panel::Help),
    ] {
        shots.push(Shot {
            name,
            surfaces: base,
            panel: Some(panel),
        });
    }

    // `RENDER_EXTRA=1`: a small laptop with large text, and a wallpaper.
    let extra = std::env::var_os("RENDER_EXTRA").is_some();
    let sizes: &[(&str, i32, i32, f64)] = if extra {
        &[
            ("small", 1280, 720, 1.0),
            ("tiny", 800, 600, 1.0),
            ("1080p", 1920, 1080, 1.0),
        ]
    } else {
        &[
            ("1080p", 1920, 1080, 1.0),
            ("4k", 2560, 1440, 1.5),
            ("tall", 1080, 1920, 1.0),
            ("720p", 1280, 720, 1.0),
            ("wide", 3440, 1440, 1.0),
        ]
    };
    let schemes: &[(&str, bool)] = if extra {
        &[("limb", false)]
    } else {
        &[
            ("limb", false),
            ("iris", false),
            ("cinder", false),
            ("limb", true),
        ]
    };
    for &(scheme, oled) in schemes {
        for &(size_name, w, h, scale) in sizes {
            // Everything in one scheme; the others only show the main views.
            let main_scheme = scheme == "limb" && !oled;
            if !main_scheme && size_name != "1080p" {
                continue;
            }
            for shot in &shots {
                if matches!(size_name, "720p" | "wide") && shot.name != "desktop" {
                    continue;
                }
                if !main_scheme && !["desktop", "launcher", "settings"].contains(&shot.name) {
                    continue;
                }
                let tag = format!(
                    "{}-{}-{}{}.png",
                    shot.name,
                    size_name,
                    scheme,
                    if oled { "-oled" } else { "" }
                );
                if only.as_ref().is_some_and(|o| !tag.contains(o.as_str())) {
                    continue;
                }
                let mut model = common::model(dir, scheme, (w, h), scale);
                model.hatch_open = shot.name == "hatch-open";
                if extra {
                    let mut config = (*model.config).clone();
                    if size_name == "1080p" {
                        config.desktop.wallpaper = Some(wallpaper(dir));
                    } else {
                        config.theme.text_size = 150;
                    }
                    model.config = std::sync::Arc::new(config);
                }
                let mut ui = Ui::new(model, None);
                feed(&mut ui);
                if let Some(p) = shot.panel {
                    ui.open(p);
                }
                let (fw, fh) = (
                    (w as f64 * scale).round() as i32,
                    (h as f64 * scale).round() as i32,
                );
                let mut frame = vec![0u8; (fw * fh * 4) as usize];
                let mut surfaces = shot.surfaces.to_vec();
                if shot.panel.is_some() {
                    surfaces.push(Surface::Panel);
                }
                for surface in surfaces {
                    let Some(r): Option<Rect> = ui.placement(surface, (w, h)) else {
                        continue;
                    };
                    painter.forget(surface, "DP-1");
                    let painted = painter.paint(&Job {
                        surface,
                        output: "DP-1".into(),
                        size: (r.w, r.h),
                        scale,
                        oled,
                        model: ui.model.clone(),
                        panel: ui.view(),
                    });
                    if surface == Surface::Panel {
                        // The compositor dims what is behind a panel.
                        for p in frame.as_chunks_mut::<4>().0 {
                            for c in &mut p[..3] {
                                *c = (*c as u32 * 45 / 100) as u8;
                            }
                        }
                    }
                    let mut picture = common::Picture::default();
                    picture.apply(&painted);
                    composite(
                        &mut frame,
                        fw,
                        fh,
                        &picture,
                        (r.x as f64 * scale).round() as i32,
                        (r.y as f64 * scale).round() as i32,
                    );
                }
                for p in frame.as_chunks_mut::<4>().0 {
                    p[3] = 255;
                }
                let path = dir.join(&tag);
                image::save_buffer(
                    &path,
                    &frame,
                    fw as u32,
                    fh as u32,
                    image::ExtendedColorType::Rgba8,
                )
                .expect("write png");
                println!("{}", path.display());
            }
        }
    }
}

/// A minute of readings, so that the graphs have a history.
fn feed(ui: &mut Ui) {
    let Some(last) = ui.model.telemetry.clone() else {
        return;
    };
    for i in 0..60u32 {
        let wave = |k: f32| ((i as f32 * k).sin() + 1.0) / 2.0;
        let mut t = (*last).clone();
        if i < 59 {
            t.cpu = 8.0 + 40.0 * wave(0.31) * wave(0.07);
            t.mem_used_kib = last.mem_used_kib * u64::from(90 + i / 6) / 100;
            t.net_down = (2_400_000.0 * wave(0.19)) as u64;
        }
        ui.model.telemetry = Some(std::sync::Arc::new(t));
        ui.model_changed();
    }
}

/// A bright test picture: the worst case for reading text over it.
fn wallpaper(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("wallpaper.png");
    let (w, h) = (640u32, 360u32);
    let pixels: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x * 255 / w) as u8, (y * 255 / h) as u8, 200]
        })
        .collect();
    let _ = image::save_buffer(&path, &pixels, w, h, image::ExtendedColorType::Rgb8);
    path
}
