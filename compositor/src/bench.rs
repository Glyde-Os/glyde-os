//! `glyde bench [picture.ppm] [hour] [key=value...]`: the Living Road drawn off-screen on the
//! real graphics chip, timed. Development only: no window, no session.

use std::time::Instant;

use smithay::{
    backend::{
        allocator::{gbm::GbmDevice, Fourcc},
        egl::{EGLContext, EGLDisplay},
        renderer::{damage::OutputDamageTracker, element::Kind, gles::{element::PixelShaderElement, GlesRenderer, GlesTexture}, Bind, Offscreen},
    },
    utils::{Rectangle, Transform},
};

use crate::road::Scene;

pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let node = std::fs::OpenOptions::new().read(true).write(true).open("/dev/dri/renderD128")?;
    let gbm = GbmDevice::new(node)?;
    // Safety: as in udev.rs, the display outlives its context here
    let egl = unsafe { EGLDisplay::new(gbm)? };
    let context = EGLContext::new(&egl)?;
    let mut r = unsafe { GlesRenderer::new(context)? };
    let program = crate::road::compile(&mut r)?;

    let cabin_program = crate::road::compile_cabin(&mut r)?;
    let mut lit = 1.0f32;
    let mut cabin_on = true;
    // road=0: the car alone, on nothing (FILE.pam: RGBA); under=N: the dash's top N px from the bottom (0: the car at the very bottom)
    let (mut road_on, mut under) = (true, 52i32);
    let mut accent = [1.0, 0.55, 0.08];
    // mode=1: the lake, 2: the lake standing still
    let mut mode = 0u8;
    // frames=N: N pictures in a row at 30 a second (FILE-0000.ppm..., or FILE - to stdout), the car
    // rolling on at `step` a frame (at rest, as on the desktop)
    let (mut frames, mut step, mut fade) = (0usize, 1.3f32 / 30.0, 0usize);
    let mut scene = Scene { dials: [0.42, 0.61, 0.87], battery: true, hour: 23.0, speed: 0.45, lights: 1.0, dist: 37.0, time: 12.0, pass: -1.0, ..Default::default() };
    for a in args.iter().skip(1) {
        let Some((k, v)) = a.split_once('=') else { continue };
        let x: f32 = v.parse().unwrap_or(0.0);
        match k {
            "hour" => scene.hour = x,
            // a sign beside the road, this many minutes ahead (sign2, sign3: more)
            "sign" => scene.signs[0] = crate::agenda::nearness(x),
            "sign2" => scene.signs[1] = crate::agenda::nearness(x),
            "sign3" => scene.signs[2] = crate::agenda::nearness(x),
            "rain" => scene.rain = x,
            "snow" => scene.snow = x,
            "fog" => scene.fog = x,
            "pass" => scene.pass = x,
            // cars=0: no traffic and no car ahead
            "cars" => scene.no_cars = if x > 0.0 { 0.0 } else { 1.0 },
            "bass" => scene.bass = x,
            "level" => scene.level = x,
            "net" => scene.net = x,
            "curve" => scene.curve = x,
            "lights" => scene.lights = x,
            "dist" => scene.dist = x,
            "time" => scene.time = x,
            "cpu" => scene.dials[0] = x,
            "ram" => scene.dials[1] = x,
            "bat" => scene.dials[2] = x,
            "lit" => lit = x,
            "cabin" => cabin_on = x > 0.0,
            "road" => road_on = x > 0.0,
            "under" => under = x as i32,
            "ar" => accent[0] = x,
            "ag" => accent[1] = x,
            "ab" => accent[2] = x,
            "mode" => mode = x as u8,
            "frames" => frames = x as usize,
            "step" => step = x,
            "fade" => fade = x as usize,
            _ => {}
        }
    }
    for i in 0..crate::road::HIST {
        let x = i as f32;
        scene.hist[0][i] = (0.40 + 0.22 * (x * 0.7).sin() + 0.14 * (x * 1.9 + 1.0).sin()).clamp(0.0, 1.0);
        scene.hist[1][i] = (0.25 + 0.30 * (x * 0.45 + 2.0).sin().max(0.0) + 0.10 * (x * 2.7).sin()).clamp(0.0, 1.0);
        scene.hist[2][i] = 0.55 + 0.04 * (x * 0.3).sin();
    }
    scene.clock = scene.hour + 0.37;
    scene.vol = 0.6;
    // w=, h=: another size (pictures for wallpapers)
    let num = |k: &str, d: i32| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=')?.parse().ok()).unwrap_or(d);
    let (w, h) = (num("w", 1920), num("h", 1080));
    let mut tex: GlesTexture = r.create_buffer(Fourcc::Abgr8888, (w, h).into())?;
    let mut shapes = crate::shapes::Shapes::default();
    let area = Rectangle::from_size((w, h).into());
    let mut shader = PixelShaderElement::new(program, area, Some(vec![area]), 1.0, scene.uniforms_as(accent, mode), Kind::Unspecified);
    let around = crate::road::cabin_area(area.size, h - under);
    let mut cabin = PixelShaderElement::new(cabin_program, around, Some(crate::road::cabin_solid(around, h)), 1.0, scene.cabin_uniforms(accent, h, lit), Kind::Unspecified);
    let mut draw = |r: &mut GlesRenderer, tex: &mut GlesTexture, scene: &Scene| -> Result<(), Box<dyn std::error::Error>> {
        shader.update_uniforms(scene.uniforms_as(accent, mode));
        let mut els = Vec::new();
        if cabin_on {
            cabin.update_uniforms(scene.cabin_uniforms(accent, h, lit));
            els.push(crate::render::CockpitElement::Road(cabin.clone()));
        }
        if road_on && mode > 0 {
            els.push(crate::render::CockpitElement::Road(shader.clone()));
        } else if road_on {
            scene.elements(r, &mut shapes, &shader, area, accent, &mut els);
        }
        let mut fb = r.bind(tex)?;
        let mut damage = OutputDamageTracker::new((w, h), 1.0, Transform::Normal);
        damage.render_output(r, &mut fb, 0, &els, if road_on { crate::cockpit::bg() } else { [0.0; 4] })?.sync.wait()?;
        Ok(())
    };
    let grab = |r: &mut GlesRenderer, tex: &mut GlesTexture| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        use smithay::backend::renderer::ExportMem;
        let fb = r.bind(tex)?;
        let map = r.copy_framebuffer(&fb, Rectangle::from_size((w, h).into()), Fourcc::Abgr8888)?;
        let px = r.map_texture(&map)?;
        Ok(match road_on {
            true => px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
            // straight (not premultiplied) RGBA, as PAM wants it
            false => px.chunks_exact(4).flat_map(|p| {
                let un = |c: u8| if p[3] == 0 { 0 } else { ((c as u32 * 255 + p[3] as u32 / 2) / p[3] as u32).min(255) as u8 };
                [un(p[0]), un(p[1]), un(p[2]), p[3]]
            }).collect(),
        })
    };
    let ppm = |px: &[u8]| match road_on {
        true => [format!("P6\n{w} {h}\n255\n").as_bytes(), px].concat(),
        false => [format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").as_bytes(), px].concat(),
    };
    if frames > 0 {
        // FILE "-": all of them, one after another, to stdout (for ffmpeg's image2pipe).
        // fade=F: the first F frames fade in from the ones after the last, so the row loops seamlessly.
        use std::io::Write;
        let base = args.first().filter(|p| !p.contains('=')).ok_or("frames=N needs a FILE (or -)")?.clone();
        let base = base.trim_end_matches(".ppm").to_string();
        let mut out = std::io::stdout().lock();
        let start = scene.clone();
        let at = |i: usize| {
            let mut s = start.clone();
            s.dist = start.dist + step * i as f32;
            s.time = start.time + i as f32 / 30.0;
            s
        };
        for i in 0..frames {
            draw(&mut r, &mut tex, &at(i))?;
            let mut rgb = grab(&mut r, &mut tex)?;
            if i < fade {
                draw(&mut r, &mut tex, &at(frames + i))?;
                let after = grab(&mut r, &mut tex)?;
                let k = (i as f32 + 0.5) / fade as f32;
                let k = k * k * (3.0 - 2.0 * k);
                rgb.iter_mut().zip(after).for_each(|(a, b)| *a = (*a as f32 * k + b as f32 * (1.0 - k)).round() as u8);
            }
            match base.as_str() {
                "-" => out.write_all(&ppm(&rgb))?,
                _ => std::fs::write(format!("{base}-{i:04}.ppm"), ppm(&rgb))?,
            }
        }
        return Ok(());
    }
    for _ in 0..5 {
        draw(&mut r, &mut tex, &scene)?;
    }
    let n = 120;
    let start = Instant::now();
    for i in 0..n {
        scene.dist += 0.05;
        scene.time += i as f32 * 0.0001;
        draw(&mut r, &mut tex, &scene)?;
    }
    println!("{:.2} ms a frame at {w}x{h}", start.elapsed().as_secs_f64() * 1000.0 / n as f64);
    if let Some(path) = args.first().filter(|p| !p.contains('=')) {
        let rgb = grab(&mut r, &mut tex)?;
        std::fs::write(path, ppm(&rgb))?;
    }
    Ok(())
}
