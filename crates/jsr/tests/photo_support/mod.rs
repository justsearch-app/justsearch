//! A photo as a camera writes it: a plain picture with its day and position.

/// `taken` as "2023:10:14 12:33:05"; degrees north and east.
pub fn jpeg(taken: Option<&str>, position: Option<(f64, f64)>) -> Vec<u8> {
    let short = |n: u16| n.to_le_bytes().to_vec();
    let long = |n: u32| n.to_le_bytes().to_vec();
    let field = |tag: u16, kind: u16, count: usize, value: Vec<u8>| {
        [short(tag), short(kind), long(count as u32), value].concat()
    };
    let angle = |value: f64| {
        let seconds = (value.abs() * 3600.0).round() as u32;
        [seconds / 3600, seconds / 60 % 60, seconds % 60]
            .iter()
            .flat_map(|&n| [long(n), long(1)].concat())
            .collect::<Vec<u8>>()
    };
    // Two directories named by the first; the values they point to follow.
    let (exposure, place) = (38u32, 56u32);
    let (day, north, east) = (110u32, 130u32, 154u32);
    let mut block = [b"II".to_vec(), short(42), long(8), short(2)].concat();
    block.extend(field(
        if taken.is_some() { 0x8769 } else { 0x9999 },
        4,
        1,
        long(exposure),
    ));
    block.extend(field(
        if position.is_some() { 0x8825 } else { 0x9998 },
        4,
        1,
        long(place),
    ));
    block.extend(long(0));
    block.extend([short(1), field(0x9003, 2, 20, long(day)), long(0)].concat());
    let (lat, lon) = position.unwrap_or_default();
    let toward = |c: u8| vec![c, 0, 0, 0];
    block.extend(short(4));
    block.extend(field(1, 2, 2, toward(if lat < 0.0 { b'S' } else { b'N' })));
    block.extend(field(2, 5, 3, long(north)));
    block.extend(field(3, 2, 2, toward(if lon < 0.0 { b'W' } else { b'E' })));
    block.extend(field(4, 5, 3, long(east)));
    block.extend(long(0));
    assert_eq!(block.len(), day as usize);
    block.extend(format!("{}\0", taken.unwrap_or("0000:00:00 00:00:00")).bytes());
    block.extend(angle(lat));
    block.extend(angle(lon));
    let plain = include_bytes!("../data/plain.jpg");
    let length = (block.len() + 8) as u16;
    [
        &plain[..2],
        b"\xff\xe1",
        &length.to_be_bytes(),
        b"Exif\0\0",
        &block,
        &plain[2..],
    ]
    .concat()
}
