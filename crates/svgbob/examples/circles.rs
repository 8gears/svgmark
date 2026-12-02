use std::{fs, io, time::Instant};

extern crate svgmark_core;

fn main() -> io::Result<()> {
    let art = include_str!("../test_data/circles.bob");
    let t1 = Instant::now();
    fs::create_dir_all("out")?;
    fs::write("out/circles.svg", svgmark_core::to_svg(art))?;
    println!("took {}ms", t1.elapsed().as_millis());
    Ok(())
}
