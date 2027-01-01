use std::{collections::HashMap, fs::File, io::{BufWriter, Read}};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let mut input = std::io::stdin().lock();
    let (mut head, mut pic, mut last) = ([0u8; 4], vec![0u8; w * h * 3], Vec::<u8>::new());
    if a[1].ends_with(".png") {
        input.read_exact(&mut head).unwrap();
        input.read_exact(&mut pic).unwrap();
        let mut e = png::Encoder::new(BufWriter::new(File::create(&a[1]).unwrap()), w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        e.write_header().unwrap().write_image_data(&pic).unwrap();
        return;
    }
    let mut out = gif::Encoder::new(BufWriter::new(File::create(&a[1]).unwrap()), w as u16, h as u16, &[]).unwrap();
    out.set_repeat(gif::Repeat::Infinite).unwrap();
    let (mut left, mut n, mut total) = (0u32, 0, 0u32);
    while input.read_exact(&mut head).is_ok() {
        input.read_exact(&mut pic).unwrap();
        // Hundredths, with what was cut off carried to the next one.
        let ms = u32::from_le_bytes(head) + left;
        let delay = (ms / 10).max(2);
        left = ms.saturating_sub(delay * 10);
        total += delay;
        let same = |i: usize| !last.is_empty() && pic[i * 3..i * 3 + 3] == last[i * 3..i * 3 + 3];
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h { for x in 0..w { if !same(y * w + x) {
            x0 = x0.min(x); x1 = x1.max(x + 1); y0 = y0.min(y); y1 = y1.max(y + 1);
        } } }
        if x1 == 0 { (x0, y0, x1, y1) = (0, 0, 1, 1); }
        let mut count: HashMap<[u8; 3], u32> = HashMap::new();
        for y in y0..y1 { for x in x0..x1 { let i = y * w + x; if !same(i) {
            *count.entry([pic[i * 3], pic[i * 3 + 1], pic[i * 3 + 2]]).or_default() += 1;
        } } }
        let (palette, of) = reduce(&count);
        let mut px = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 { for x in x0..x1 { let i = y * w + x;
            px.push(if same(i) { 255 } else { of[&[pic[i * 3], pic[i * 3 + 1], pic[i * 3 + 2]]] });
        } }
        out.write_frame(&gif::Frame {
            delay: delay as u16, dispose: gif::DisposalMethod::Keep, transparent: Some(255),
            left: x0 as u16, top: y0 as u16, width: (x1 - x0) as u16, height: (y1 - y0) as u16,
            palette: Some(palette), buffer: px.into(), ..Default::default()
        }).unwrap();
        last.clone_from(&pic);
        n += 1;
    }
    drop(out);
    eprintln!("{}: {w}x{h}, {n} frames, {:.1} s, {:.2} MB", a[1], total as f32 / 100.0, std::fs::metadata(&a[1]).unwrap().len() as f32 / 1e6);
}
/// At most 255 colours: the box with the most spread is halved until there are enough.
fn reduce(count: &HashMap<[u8; 3], u32>) -> (Vec<u8>, HashMap<[u8; 3], u8>) {
    let mut all: Vec<_> = count.iter().map(|(c, n)| (*c, *n)).collect();
    all.sort();
    let score = |b: &Vec<([u8; 3], u32)>| (0..3).map(|k| {
        let n: f64 = b.iter().map(|p| (p.1 as f64).sqrt()).sum();
        let m = b.iter().map(|p| p.0[k] as f64 * (p.1 as f64).sqrt()).sum::<f64>() / n;
        (b.iter().map(|p| (p.0[k] as f64 - m).powi(2) * (p.1 as f64).sqrt()).sum::<f64>(), k, m)
    }).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let mut boxes = vec![(score(&all), all)];
    while boxes.len() < 255 {
        let (at, _) = boxes.iter().enumerate().max_by(|a, b| a.1.0.0.total_cmp(&b.1.0.0)).unwrap();
        if boxes[at].0.0 <= 1e-3 { break; }
        let ((_, k, m), b) = boxes.swap_remove(at);
        let (lo, hi): (Vec<_>, Vec<_>) = b.into_iter().partition(|p| (p.0[k] as f64) <= m);
        boxes.push((score(&lo), lo));
        boxes.push((score(&hi), hi));
    }
    let (mut palette, mut of) = (Vec::new(), HashMap::new());
    for (i, (_, b)) in boxes.iter().enumerate() {
        // The colour there is most of, so that large areas stay exact.
        palette.extend(b.iter().max_by_key(|p| p.1).unwrap().0);
        for p in b { of.insert(p.0, i as u8); }
    }
    palette.resize(256 * 3, 0);
    (palette, of)
}
