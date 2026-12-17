//! Rasterize the product icons at build time. The running desktop only needs
//! the 16x16 coverage masks, not an SVG parser or a second graphics stack.
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};
fn main() {
    let dir = PathBuf::from("../../public/assets/icons");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for name in [
        "sidebar-show",
        "folder",
        "list-add",
        "edit-find",
        "utilities-terminal",
        "caption-minimize",
        "caption-maximize",
        "caption-restore",
        "caption-close",
        "window-close",
        "view-more-horizontal",
        "document-edit",
        "go-next",
        "codex",
        "document-new",
        "go-previous",
    ] {
        let path = dir.join(format!("{name}.svg"));
        println!("cargo:rerun-if-changed={}", path.display());
        let tree =
            usvg::Tree::from_data(&fs::read(path).unwrap(), &usvg::Options::default()).unwrap();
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
