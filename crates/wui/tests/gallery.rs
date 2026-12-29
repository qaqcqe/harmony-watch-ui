//! RU-08: each gallery page matches its reference image. `WUI_UPDATE_SNAPSHOTS=1` rewrites the references.
use std::path::PathBuf;

use wui::input::Input;
use wui::render::Headless;
use wui::round::Screen;
use wui::text::Fonts;
use wui::theme::Theme;
use wui::ui::Ui;

fn write_png(path: &PathBuf, w: u32, h: u32, rgba: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn read_png(path: &PathBuf) -> Option<Vec<u8>> {
    let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some(buf)
}

#[test]
fn gallery_pages_match_their_references() {
    let fonts = Fonts::from_bytes(include_bytes!("fonts/InterVariable.ttf").to_vec(), None).unwrap();
    let theme = Theme::dark();
    let mut gpu = Headless::new((466, 466), 2.0).expect("gpu");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gallery");
    std::fs::create_dir_all(&out).unwrap();
    let update = std::env::var_os("WUI_UPDATE_SNAPSHOTS").is_some();
    for page in wui::gallery::PAGES {
        let mut input = Input::default();
        let mut ui = Ui::new(&theme, &fonts, Screen::round(233.0), &mut input, 0.25);
        wui::gallery::draw(&mut ui, page);
        let (scene, _, _) = ui.finish();
        let img = gpu.render(&fonts, &scene);
        write_png(&out.join(format!("{page}.png")), 466, 466, &img);
        let reference = dir.join(format!("{page}.png"));
        if update || !reference.exists() {
            write_png(&reference, 466, 466, &img);
            continue;
        }
        let want = read_png(&reference).expect("reference");
        let differ = img.chunks(4).zip(want.chunks(4)).filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| (*x as i32 - *y as i32).abs() > 8)).count();
        let share = differ as f32 / (466.0 * 466.0);
        assert!(share <= 0.005, "{page}: {:.2}% of pixels differ (see {})", share * 100.0, out.display());
    }
}
