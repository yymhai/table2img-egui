use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};

fn main() {
    let mut db = fontdb::Database::new();
    db.load_font_file("C:/Windows/Fonts/msyh.ttc").unwrap();
    let mut fs = FontSystem::new_with_locale_and_db("zh-CN".to_string(), db);
    let size = 29.0f32;
    let metrics = Metrics::new(size, size * 1.2);
    let mut buf = Buffer::new(&mut fs, metrics);
    buf.set_size(&mut fs, None, None);
    let attrs = Attrs::new()
        .family(Family::Name("Microsoft YaHei"))
        .metrics(Metrics::new(size, size * 1.2))
        .weight(Weight::NORMAL);
    buf.set_text(&mut fs, "数量 47.8", &attrs, Shaping::Advanced);
    buf.shape_until_scroll(&mut fs, true);
    let mut cache = SwashCache::new();
    let run = buf.layout_runs().next().expect("no run");
    println!("line_w={} line_y={}", run.line_w, run.line_y);
    for g in run.glyphs.iter() {
        println!(
            "glyph id={} font_size={} x={} y={} w={} font_id={:?}",
            g.glyph_id, g.font_size, g.x, g.y, g.w, g.font_id
        );
        let phys = g.physical((10.0, 30.0), 1.0);
        println!("  cache key = {:?}", phys.cache_key);
        let img = cache.get_image(&mut fs, phys.cache_key);
        match img {
            Some(i) => println!(
                "  image placement=({},{},{},{}) data_len={} content={:?}",
                i.placement.left,
                i.placement.top,
                i.placement.width,
                i.placement.height,
                i.data.len(),
                i.content
            ),
            None => println!("  image None"),
        }
    }
}
