//! Rasterize the product icons at build time. The running desktop only needs
//! the 16x16 coverage masks, not an SVG parser or a second graphics stack.
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=../../package.json");
    let package = fs::read_to_string("../../package.json").unwrap();
    let version = package
        .lines()
        .find(|line| line.trim_start().starts_with("\"version\""))
        .unwrap()
        .split('"')
        .nth(3)
        .unwrap();
    println!("cargo:rustc-env=LLAMP_VERSION={version}-rust");
    let dir = PathBuf::from("../../public/assets/icons");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", dir.display());
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "svg") {
            continue;
        }
        let name = path.file_stem().unwrap();
        let tree =
            usvg::Tree::from_data(&fs::read(&path).unwrap(), &usvg::Options::default()).unwrap();
        let size = tree.size();
        let mut pixels = tiny_skia::Pixmap::new(16, 16).unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(16. / size.width(), 16. / size.height()),
            &mut pixels.as_mut(),
        );
        let mask: Vec<u8> = pixels.pixels().iter().map(|p| p.alpha()).collect();
        fs::write(out.join(name), mask).unwrap();
    }
}
