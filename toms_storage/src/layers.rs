//! Textures made from the player's own game files when the resources load, so the package holds none of them.
//! `assets/<mod>/layers.json` names, for each texture of ours, the game texture it starts from (`base`), the colours
//! it gives that texture's shades from dark to light (`ramp`; left out: the colours stay), and whether our PNG lies on
//! top (`overlay`; a pixel of alpha 1 there clears the pixel under it, one of alpha 2 is the same pixel of the game
//! texture `with`: an ore's, over another stone). Our PNG alone is only what shows if the base
//! can't be read. `parts` instead of `base` pieces the picture together: [texture, the width it is drawn at, x, y, w, h
//! there, x, y here, turn] (turn: quarter turns counterclockwise, 4 more if mirrored first). The atlas entry's `mod`
//! names another mod whose layers.json to read (an add-on without code). A resource pack's own drawing of the texture wins: its bytes aren't the ones `crc` names.
use mod_api::serde_json::{self, Value};
use mod_api::{Identifier, RegisterSpriteSourcesEvent, SpriteSourceOutput, SpriteSourceReadEvent, Tag};
use std::collections::BTreeMap;

pub fn register(mod_id: &str, event: &mut RegisterSpriteSourcesEvent<'_>) {
    event.sources.push(format!("{mod_id}:layers"));
}

pub fn answer(mod_id: &str, event: &mut SpriteSourceReadEvent<'_>) {
    if event.source.strip_suffix(":layers") != Some(mod_id) {
        return;
    }
    let other = match event.config.get("mod") {
        Some(Tag::String(name)) => name.to_string_lossy(),
        _ => mod_id.to_owned(),
    };
    let mod_id = other.as_str();
    // Block textures belong to the blocks atlas; items, armour and effect icons are listed with the items.
    let blocks = event.atlas.to_string() == "minecraft:blocks";
    let read = |ns: &str, path: String| event.resources.read(&Identifier::parse(&format!("{ns}:{path}")).ok()?);
    let Some(list) = read(mod_id, "layers.json".into()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        return;
    };
    let picture = |name: &str| decode(&read("minecraft", format!("textures/{name}.png"))?);
    let mut bases: BTreeMap<&str, Option<Image>> = BTreeMap::new();
    for (name, spec) in list.as_object().into_iter().flatten() {
        if name.starts_with("block/") != blocks {
            continue;
        }
        let made = (|| {
            let own = read(mod_id, format!("textures/{name}.png"))?;
            if spec["crc"].as_u64() != Some(crc32(&own).into()) {
                return None;
            }
            let own = decode(&own)?;
            let parts: Vec<_> = spec["parts"].as_array().into_iter().flatten().filter_map(part).collect();
            let names = [spec["base"].as_str().unwrap_or_default(), spec["with"].as_str().unwrap_or_default()];
            for name in names.into_iter().chain(parts.iter().map(|p| p.0)).filter(|n| !n.is_empty()) {
                bases.entry(name).or_insert_with(|| picture(name));
            }
            let [base, with] = names.map(|n| bases.get(n).and_then(Option::as_ref));
            let pieced = if parts.is_empty() { None } else { Some(piece(&own, &parts, |n| bases.get(n)?.as_ref())?) };
            let base = pieced.as_ref().or(base);
            let ramp = spec["ramp"].as_array().map(|r| r.iter().filter_map(|c| colour(c.as_str()?)).collect::<Vec<_>>());
            compose(base?, ramp.as_deref(), &own, spec["overlay"] == true, with)
        })();
        if let (Some(image), Ok(sprite)) = (made, Identifier::parse(&format!("{mod_id}:{name}"))) {
            event.output.push(SpriteSourceOutput::Pixels {
                sprite,
                width: image.width as u32,
                height: image.height as u32,
                rgba: image.pixels.concat(),
            });
        }
    }
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

fn colour(text: &str) -> Option<[u8; 4]> {
    Some(u32::from_str_radix(text, 16).ok()?.to_be_bytes())
}

type Part<'a> = (&'a str, [usize; 8]);

fn part(value: &Value) -> Option<Part<'_>> {
    let list = value.as_array()?;
    let mut numbers = [0; 8];
    for (to, from) in numbers.iter_mut().zip(list.get(1..9)?) {
        *to = from.as_u64()? as usize;
    }
    Some((list[0].as_str()?, numbers))
}

/// A picture of `own`'s shape, at the scale of its first part, made of parts of others.
pub fn piece<'a>(own: &Image, parts: &[Part<'_>], find: impl Fn(&str) -> Option<&'a Image>) -> Option<Image> {
    let scale = (find(parts.first()?.0)?.width / parts[0].1[0]).max(1);
    let (width, height) = (own.width * scale, own.height * scale);
    let mut pixels = vec![[0; 4]; width * height];
    for (name, [drawn, x, y, w, h, to_x, to_y, turn]) in parts {
        let from = find(name)?;
        let (across, down) = if turn % 2 == 0 { (*w, *h) } else { (*h, *w) };
        for i in 0..down * scale {
            for j in 0..across * scale {
                // Doubled coordinates of the pixel's middle; each quarter turn is undone in turn.
                let (mut u, mut v, mut tall, mut wide) = (2 * j + 1, 2 * i + 1, down * scale * 2, across * scale * 2);
                for _ in 0..turn % 4 {
                    (u, v) = (tall - v, u);
                    (tall, wide) = (wide, tall);
                }
                if *turn >= 4 {
                    u = wide - u;
                }
                let at = |c: usize, start: usize| (c + start * scale * 2) * from.width / (drawn * scale * 2);
                *pixels.get_mut((to_y * scale + i) * width + to_x * scale + j)? = *from.pixels.get(at(v, *y) * from.width + at(u, *x))?;
            }
        }
    }
    Some(Image { width, height, pixels })
}

/// `base` cut to `own`'s shape (the first frame of an animation), its shades recoloured, `own` on top. None if `own`
/// has pixels of `with` and that can't be read.
pub fn compose(base: &Image, ramp: Option<&[[u8; 4]]>, own: &Image, overlay: bool, with: Option<&Image>) -> Option<Image> {
    let width = base.width;
    let height = (width * own.height / own.width).min(base.height);
    let mut pixels = base.pixels[..width * height].to_vec();
    if let Some(ramp) = ramp.filter(|r| !r.is_empty()) {
        let shade = |p: &[u8; 4]| (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114, *p);
        let mut shades: Vec<_> = pixels.iter().filter(|p| p[3] != 0).map(shade).collect();
        shades.sort_unstable();
        shades.dedup();
        let last = shades.len().saturating_sub(1).max(1);
        for p in pixels.iter_mut().filter(|p| p[3] != 0) {
            let at = shades.binary_search(&shade(p)).unwrap_or(0);
            *p = ramp[(at * (ramp.len() - 1) + last / 2) / last];
        }
    }
    if overlay {
        for (i, p) in pixels.iter_mut().enumerate() {
            let (x, y) = (i % width * own.width / width, i / width * own.height / height);
            match own.pixels[y * own.width + x] {
                [.., 0] => {}
                [.., 1] => *p = [0; 4],
                [.., 2] => {
                    let with = with?;
                    let (x, y) = (i % width * with.width / width, i / width * with.width / width);
                    *p = *with.pixels.get(y * with.width + x)?;
                }
                over => *p = over,
            }
        }
    }
    Some(Image { width, height, pixels })
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, b| (0..8).fold(crc ^ *b as u32, |c, _| (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())))
}

/// A PNG of any colour type, 1 to 16 bits a channel, not interlaced.
pub fn decode(png: &[u8]) -> Option<Image> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut header, mut palette, mut clear, mut data) = (None, &[][..], &[][..], Vec::new());
    while rest.len() >= 12 {
        let len = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
        let body = rest.get(8..len.checked_add(8)?)?;
        match &rest[4..8] {
            b"IHDR" => header = Some(body),
            b"PLTE" => palette = body,
            b"tRNS" => clear = body,
            b"IDAT" => data.extend_from_slice(body),
            _ => {}
        }
        rest = rest.get(len + 12..)?;
    }
    let h = header.filter(|h| h.len() == 13 && h[12] == 0)?;
    let side = |at: usize| u32::from_be_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]) as usize;
    let (width, height, bits, kind) = (side(0), side(4), h[8] as usize, h[9]);
    let channels = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) || !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let (row, step) = ((width * channels * bits).div_ceil(8), (channels * bits).div_ceil(8));
    let mut raw = inflate(data.get(2..)?, (row + 1) * height)?;
    let mut before = vec![0u8; row];
    let mut pixels = Vec::with_capacity(width * height);
    for line in raw.chunks_exact_mut(row + 1) {
        let (filter, line) = line.split_first_mut()?;
        for i in 0..row {
            let (a, c) = if i >= step { (line[i - step], before[i - step]) } else { (0, 0) };
            let b = before[i];
            line[i] = line[i].wrapping_add(match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => {
                    let near = |v: u8| (a as i32 + b as i32 - c as i32 - v as i32).abs();
                    if near(a) <= near(b) && near(a) <= near(c) { a } else if near(b) <= near(c) { b } else { c }
                }
                _ => return None,
            });
        }
        // A sample as the file has it, and as 0..=255.
        let sample = |i: usize| match bits {
            16 => u16::from_be_bytes([line[i * 2], line[i * 2 + 1]]),
            8 => line[i] as u16,
            _ => (line[i * bits / 8] >> (8 - bits - i * bits % 8)) as u16 & ((1 << bits) - 1),
        };
        let level = |v: u16| if bits == 16 { (v >> 8) as u8 } else { (v as u32 * 255 / ((1 << bits) - 1)) as u8 };
        let keyed = |i: usize| {
            clear.len() >= channels * 2
                && (0..channels).all(|c| sample(i + c) == u16::from_be_bytes([clear[c * 2], clear[c * 2 + 1]]))
        };
        for x in 0..width {
            let i = x * channels;
            let v = |c: usize| level(sample(i + c));
            pixels.push(match kind {
                0 => [v(0), v(0), v(0), if keyed(i) { 0 } else { 255 }],
                2 => [v(0), v(1), v(2), if keyed(i) { 0 } else { 255 }],
                3 => {
                    let at = sample(i) as usize;
                    let c = palette.get(at * 3..at * 3 + 3)?;
                    [c[0], c[1], c[2], clear.get(at).copied().unwrap_or(255)]
                }
                4 => [v(0), v(0), v(0), v(1)],
                _ => [v(0), v(1), v(2), v(3)],
            });
        }
        before.copy_from_slice(line);
    }
    Some(Image { width, height, pixels })
}

/// Deflate (RFC 1951): `size` bytes, or none if the data is broken or holds another number.
fn inflate(data: &[u8], size: usize) -> Option<Vec<u8>> {
    struct Bits<'a>(&'a [u8], usize);
    impl Bits<'_> {
        fn take(&mut self, n: usize) -> Option<usize> {
            (0..n).try_fold(0, |v, i| {
                let bit = self.0.get(self.1 / 8)? >> (self.1 % 8) & 1;
                self.1 += 1;
                Some(v | (bit as usize) << i)
            })
        }
        /// The next symbol of a canonical Huffman code: symbols per length, then the symbols in order.
        fn symbol(&mut self, (counts, symbols): &([usize; 16], Vec<usize>)) -> Option<usize> {
            let (mut code, mut first, mut index) = (0, 0, 0);
            for count in &counts[1..] {
                code |= self.take(1)?;
                if code < first + count {
                    return symbols.get(index + code - first).copied();
                }
                index += count;
                first = (first + count) << 1;
                code <<= 1;
            }
            None
        }
    }
    fn table(lengths: &[usize]) -> ([usize; 16], Vec<usize>) {
        let mut counts = [0; 16];
        lengths.iter().filter(|l| **l > 0).for_each(|l| counts[*l] += 1);
        let mut symbols: Vec<usize> = (0..lengths.len()).filter(|s| lengths[*s] > 0).collect();
        symbols.sort_by_key(|s| lengths[*s]);
        (counts, symbols)
    }
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut bits = Bits(data, 0);
    let mut out: Vec<u8> = Vec::with_capacity(size);
    loop {
        let last = bits.take(1)? == 1;
        let (literals, distances) = match bits.take(2)? {
            0 => {
                let at = bits.1.div_ceil(8);
                let len = u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]) as usize;
                out.extend_from_slice(data.get(at + 4..at + 4 + len)?);
                bits.1 = (at + 4 + len) * 8;
                if out.len() > size {
                    return None;
                }
                if last {
                    break;
                }
                continue;
            }
            1 => {
                let l: Vec<usize> = (0..288).map(|s| if s < 144 { 8 } else if s < 256 { 9 } else if s < 280 { 7 } else { 8 }).collect();
                (table(&l), table(&[5; 30]))
            }
            2 => {
                let (l, d, c) = (bits.take(5)? + 257, bits.take(5)? + 1, bits.take(4)? + 4);
                let mut codes = [0; 19];
                for at in &ORDER[..c] {
                    codes[*at] = bits.take(3)?;
                }
                let codes = table(&codes);
                let mut lengths = Vec::with_capacity(l + d);
                while lengths.len() < l + d {
                    let (value, times) = match bits.symbol(&codes)? {
                        16 => (*lengths.last()?, 3 + bits.take(2)?),
                        17 => (0, 3 + bits.take(3)?),
                        18 => (0, 11 + bits.take(7)?),
                        len => (len, 1),
                    };
                    lengths.extend(std::iter::repeat_n(value, times));
                }
                (table(&lengths[..l]), table(lengths.get(l..l + d)?))
            }
            _ => return None,
        };
        loop {
            match bits.symbol(&literals)? {
                byte @ 0..=255 => out.push(byte as u8),
                256 => break,
                code => {
                    let code = code - 257;
                    let len = match code {
                        0..=7 => code + 3,
                        8..=27 => ((4 + code % 4) << (code / 4 - 1)) + 3 + bits.take(code / 4 - 1)?,
                        28 => 258,
                        _ => return None,
                    };
                    let code = bits.symbol(&distances)?;
                    let back = match code {
                        0..=3 => code + 1,
                        4..=29 => ((2 + code % 2) << (code / 2 - 1)) + 1 + bits.take(code / 2 - 1)?,
                        _ => return None,
                    };
                    let from = out.len().checked_sub(back)?;
                    for i in from..from + len {
                        out.push(out[i]);
                    }
                }
            }
            if out.len() > size {
                return None;
            }
        }
        if last {
            break;
        }
    }
    (out.len() == size).then_some(out)
}
