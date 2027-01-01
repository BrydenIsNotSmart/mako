//! The index tells us which whole pictures ffmpeg's fps filter would keep. Give its decoder just
//! those packets in a short Matroska, with one picture per second. Never search through the film
//! for an index. Anything missing, ambiguous or too large sends us back to the ordinary reader.
use std::{fs::File, io::{Read, Seek, SeekFrom, Write}, path::Path};

const MB: usize = 1 << 20;
const MAX_KEYS: usize = 100_000;
struct Source<'a> { file: File, end: u64, left: usize, reads: usize, proceed: &'a dyn Fn() -> bool }
impl<'a> Source<'a> {
    fn open(path: &Path, proceed: &'a dyn Fn() -> bool) -> Option<Self> {
        if !proceed() { return None; }
        let file = File::open(path).ok()?;
        let end = file.metadata().ok()?.len();
        (end < 1 << 54).then_some(Self { file, end, left: 32 * MB, reads: 50_000, proceed })
    }
    fn read(&mut self, at: u64, len: usize) -> Option<Vec<u8>> {
        if at.checked_add(len as u64)? > self.end || len > 16 * MB || !(self.proceed)() { return None; }
        self.reads = self.reads.checked_sub(1)?;
        self.left = self.left.checked_sub(len)?;
        self.file.seek(SeekFrom::Start(at)).ok()?;
        let mut b = vec![0; len];
        for chunk in b.chunks_mut(256 * 1024) {
            if !(self.proceed)() { return None; }
            self.file.read_exact(chunk).ok()?;
        }
        Some(b)
    }
    fn index(&mut self) -> Option<Index> {
        let head = self.read(0, 16)?;
        if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) { matroska(self) }
        else if &head[4..8] == b"ftyp" { mp4(self) }
        else { None }
    }
}

struct Index { track: u8, entry: Vec<u8>, keys: Vec<Key> }
#[derive(Clone, Copy)]
struct Key { seconds: f64, at: u64, packet: Packet }
#[derive(Clone, Copy)]
enum Packet { Cluster { ticks: u64, relative: Option<u64> }, Sample(usize) }

/// The first few seconds usually include the header. For an unfamiliar format try the end
/// (often where the index lives), then estimate the resume point from the length.
pub fn warm(path: &Path, position: f64, duration: f64, proceed: impl Fn() -> bool) -> Option<()> {
    let mut src = Source::open(path, &proceed)?;
    let index = src.index();
    src.left += 32 * MB;
    let head = src.end.min((4 * MB) as u64) as usize;
    src.read(0, head)?;
    if index.is_none() && src.end > 8 * MB as u64 { src.read(src.end - 4 * MB as u64, 4 * MB)?; }
    let guess = if duration > 0.0 { (src.end as f64 * (position / duration).clamp(0.0, 1.0)) as u64 } else { 0 };
    let mut at = guess.saturating_sub(2 * MB as u64);
    let mut end = src.end;
    if let Some(i) = index {
        if let Some(k) = i.keys.iter().rev().find(|k| k.seconds <= position) { at = k.at; }
        if let Some(k) = i.keys.iter().find(|k| k.seconds > position + 8.0 && k.at > at) { end = k.at; }
    }
    at = at.max(head as u64);
    while at < end && src.left > 0 {
        let n = (end - at).min(src.left.min(MB) as u64) as usize;
        src.read(at, n)?; at += n as u64;
    }
    Some(())
}

// EBML integers are big endian. A size's first set bit says how many bytes to read, including itself.
fn number(b: &[u8]) -> Option<u64> {
    if !(1..=8).contains(&b.len()) { return None; }
    Some(b.iter().fold(0, |n, &x| n << 8 | x as u64))
}
fn vint(b: &[u8], id: bool) -> Option<(u64, usize)> {
    let n = b.first()?.leading_zeros() as usize + 1;
    let v = number(b.get(..n)?)?;
    if id { return (n <= 4).then_some((v, n)); }
    let mask = (1u64 << (7 * n)) - 1;
    (v & mask != mask).then_some((v & mask, n))
}
fn header(b: &[u8]) -> Option<(u64, usize, u64)> {
    let (id, a) = vint(b, true)?;
    let (len, z) = vint(&b[a..], false)?;
    Some((id, a + z, len))
}
fn element<'a>(b: &mut &'a [u8]) -> Option<(u64, &'a [u8])> {
    let (id, h, len) = header(b)?;
    let (data, rest) = b[h..].split_at_checked(usize::try_from(len).ok()?)?;
    *b = rest; Some((id, data))
}
fn field(mut b: &[u8], want: u64) -> Option<&[u8]> {
    while !b.is_empty() { let (id, data) = element(&mut b)?; if id == want { return Some(data); } }
    None
}
fn section(src: &mut Source, at: u64, want: u64, end: u64) -> Option<(u64, u64)> {
    let (id, h, size) = header(&src.read(at, 12)?)?;
    let start = at + h as u64;
    (id == want && start + size <= end).then_some((start, start + size))
}
fn matroska(src: &mut Source) -> Option<Index> {
    let (_, at) = section(src, 0, 0x1a45dfa3, src.end)?;
    let (base, end) = section(src, at, 0x18538067, src.end)?;
    let (start, stop) = section(src, base, 0x114d9b74, end)?;
    let seek = src.read(start, usize::try_from(stop - start).ok()?)?;
    let mut get = |want| {
        let mut rest = seek.as_slice();
        while !rest.is_empty() {
            let (id, item) = element(&mut rest)?;
            if id != 0x4dbb || number(field(item, 0x53ab)?)? != want { continue; }
            let at = base.checked_add(number(field(item, 0x53ac)?)?)?;
            let (a, b) = section(src, at, want, end)?;
            return src.read(a, usize::try_from(b - a).ok()?);
        }
        None
    };
    let info = get(0x1549a966)?;
    let scale = number(field(&info, 0x2ad7b1).unwrap_or(&[0x0f, 0x42, 0x40]))? as f64 / 1e9;
    let tracks = get(0x1654ae6b)?;
    let mut rest = tracks.as_slice();
    let entry = loop {
        let (id, e) = element(&mut rest)?;
        if id == 0xae && number(field(e, 0x83)?)? == 1 { break e; }
    };
    let track = u8::try_from(number(field(entry, 0xd7)?)?).ok()?;
    if !(1..127).contains(&track) || entry.len() > MB || field(entry, 0x6d80).is_some() || field(entry, 0x23314f).is_some() { return None; }
    if !matches!(field(entry, 0x86)?, b"V_MPEGH/ISO/HEVC" | b"V_MPEG4/ISO/AVC" | b"V_AV1" | b"V_VP9") { return None; }
    let cues = get(0x1c53bb6b)?;
    let mut rest = cues.as_slice();
    let mut keys = Vec::new();
    while !rest.is_empty() {
        let (id, mut point) = element(&mut rest)?;
        if id != 0xbb { continue; }
        let ticks = number(field(point, 0xb3)?)?;
        while !point.is_empty() {
            let (id, pos) = element(&mut point)?;
            if id != 0xb7 || number(field(pos, 0xf7)?)? != track as u64 { continue; }
            let at = base.checked_add(number(field(pos, 0xf1)?)?)?;
            if at >= end || keys.len() >= MAX_KEYS { return None; }
            let relative = match field(pos, 0xf0) { Some(x) => Some(number(x)?), None => None };
            keys.push(Key { seconds: ticks as f64 * scale, at, packet: Packet::Cluster { ticks, relative } });
        }
    }
    Some(Index { track, entry: entry.to_vec(), keys })
}

/// CueRelativePosition is optional. Without it, walk just the block headers in this cluster,
/// checking both the track and timestamp before believing a keyframe flag.
fn block(src: &mut Source, track: u8, at: u64, ticks: u64, relative: Option<u64>) -> Option<Vec<u8>> {
    let (start, end) = section(src, at, 0x1f43b675, src.end)?;
    let first = src.read(start, 256.min((end - start) as usize))?;
    let time = number(field(&first, 0xe7)?)?;
    let mut pos = start.checked_add(relative.unwrap_or(0))?;
    for _ in 0..256 {
        if pos >= end { break; }
        let head = src.read(pos, 16.min((end - pos) as usize))?;
        let (id, h, len) = header(&head)?;
        let data = pos + h as u64;
        pos = data + len;
        if pos > end { return None; }
        if id == 0xa3 {
            let (n, bytes) = vint(&head[h..], false)?;
            let h = head.get(h + bytes..h + bytes + 3)?;
            let delta = i16::from_be_bytes([h[0], h[1]]);
            if n == track as u64 && time.checked_add_signed(delta as i64)? == ticks {
                if h[2] & 0x86 != 0x80 || len <= bytes as u64 + 3 || len > 16 * MB as u64 { return None; }
                return src.read(data + bytes as u64 + 3, len as usize - bytes - 3);
            }
        }
        if relative.is_some() { break; }
    }
    None
}

// All the packets fit in a four-byte EBML size. Keep the original track (including colour,
// rotation and codec settings), but leave audio, attachments and unrelated metadata behind.
fn put(out: &mut impl Write, id: &[u8], data: &[u8]) -> Option<()> {
    if data.len() >= 0x0fff_ffff { return None; }
    out.write_all(id).ok()?;
    out.write_all(&(0x1000_0000 | data.len() as u32).to_be_bytes()).ok()?;
    out.write_all(data).ok()
}
fn start(out: &mut File, entry: &[u8]) -> Option<()> {
    let mut head = Vec::new();
    put(&mut head, &[0x42, 0x82], b"matroska")?;
    put(out, &[0x1a, 0x45, 0xdf, 0xa3], &head)?;
    out.write_all(&[0x18, 0x53, 0x80, 0x67, 0x01, 255, 255, 255, 255, 255, 255, 255]).ok()?;
    let mut info = Vec::new();
    put(&mut info, &[0x2a, 0xd7, 0xb1], &[0x0f, 0x42, 0x40])?;
    put(out, &[0x15, 0x49, 0xa9, 0x66], &info)?;
    let mut tracks = Vec::new();
    put(&mut tracks, &[0xae], entry)?;
    put(out, &[0x16, 0x54, 0xae, 0x6b], &tracks)
}
pub fn sample(path: &Path, to: &Path, every: f64, duration: f64, proceed: impl Fn() -> bool) -> Option<usize> {
    let mut src = Source::open(path, &proceed)?;
    let Index { track, entry, keys } = src.index()?;
    let count = (duration / every).round() as usize;
    if !(2..=10_000).contains(&count) || keys.first()?.seconds > 0.5 || duration - keys.last()?.seconds > every ||
        keys.last()?.seconds > duration + 0.5 || keys.windows(2).any(|k| k[0].seconds >= k[1].seconds || k[1].seconds - k[0].seconds > every + 0.01) { return None; }
    let hevc = if field(&entry, 0x86)? == b"V_MPEGH/ISO/HEVC" {
        Some((field(&entry, 0x63a2)?.get(21)? & 3) as usize + 1)
    } else { None };
    let mut out = File::create(to).ok()?;
    start(&mut out, &entry)?;
    src.left = 512 * MB;
    for n in 0..count {
        // A key exactly halfway through belongs to the following picture (fps rounds ties up).
        let middle = (n as f64 + 0.5) * every;
        let i = keys.partition_point(|k| k.seconds < middle);
        let key = keys[i.checked_sub(1)?];
        let mut data = match key.packet {
            Packet::Cluster { ticks, relative } => block(&mut src, track, key.at, ticks, relative)?,
            Packet::Sample(len) => src.read(key.at, len)?,
        };
        if let Some(width) = hevc { independent(&mut data, width)?; }
        let mut cluster = Vec::new();
        put(&mut cluster, &[0xe7], &(n as u32 * 1000).to_be_bytes())?;
        let mut frame = Vec::with_capacity(4 + data.len());
        frame.extend([track | 0x80, 0, 0, 0x80]); frame.extend(data);
        put(&mut cluster, &[0xa3], &frame)?;
        put(&mut out, &[0x1f, 0x43, 0xb6, 0x75], &cluster)?;
    }
    Some(count)
}

/// HEVC clean random access pictures keep their old picture order numbers. Without the
/// intervening frames the decoder can reorder them across jumps. Mark the splice as a
/// broken link (BLA_W_LP has the same slice syntax as CRA) in the temporary copy only.
fn independent(mut data: &mut [u8], width: usize) -> Option<()> {
    while !data.is_empty() {
        let len = usize::try_from(number(data.get(..width)?)?).ok()?;
        let (nal, rest) = data[width..].split_at_mut_checked(len)?;
        if nal.len() < 2 { return None; }
        if (nal[0] >> 1) & 63 == 21 { nal[0] = 32 | (nal[0] & 1); }
        data = rest;
    }
    Some(())
}

// One ordinary, unfragmented MP4. Skip mdat by its length. All the sample tables must fit
// inside moov, and all the media they point at must be inside mdat.
fn atom(b: &[u8]) -> Option<(&[u8], usize, u64)> {
    let size = number(b.get(..4)?)?;
    let (h, len) = if size == 1 { (16, number(b.get(8..16)?)?) } else { (8, size) };
    if len < h as u64 { return None; }
    Some((b.get(4..8)?, h, len))
}
fn child<'a>(rest: &mut &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    let (id, h, size) = atom(rest)?;
    let (b, after) = rest.split_at_checked(usize::try_from(size).ok()?)?;
    *rest = after; Some((id, &b[h..]))
}
fn find<'a>(mut rest: &'a [u8], want: &[u8]) -> Option<&'a [u8]> {
    while !rest.is_empty() { let (id, b) = child(&mut rest)?; if id == want { return Some(b); } }
    None
}
fn word(b: &[u8], at: usize) -> Option<usize> { Some(number(b.get(at..at + 4)?)? as usize) }
fn rows(b: &[u8], width: usize) -> Option<&[u8]> {
    let n = word(b, 4)?;
    let data = b.get(8..)?;
    (n.checked_mul(width)? == data.len()).then_some(data)
}
fn mp4(src: &mut Source) -> Option<Index> {
    let (mut at, mut moov, mut media) = (0, None, None);
    for _ in 0..64 {
        if at == src.end { break; }
        let head = src.read(at, (src.end - at).min(16) as usize)?;
        let (id, h, len) = atom(&head)?;
        let start = at + h as u64;
        at = at.checked_add(len)?;
        if at > src.end { return None; }
        match id {
            b"moov" if moov.is_none() => moov = Some(src.read(start, usize::try_from(at - start).ok()?)?),
            b"mdat" if media.is_none() => media = Some((start, at)),
            b"moov" | b"mdat" | b"moof" => return None,
            _ => {}
        }
    }
    let moov = moov?;
    if at != src.end || find(&moov, b"mvex").is_some() { return None; }
    let mut rest = moov.as_slice();
    loop {
        let (id, trak) = child(&mut rest)?;
        if id != b"trak" { continue; }
        let mdia = find(trak, b"mdia")?;
        if find(mdia, b"hdlr")?.get(8..12)? != b"vide" { continue; }
        let tk = find(trak, b"tkhd")?;
        let m = if *tk.first()? == 1 { 52 } else { 40 };
        if word(tk, m)? != 65536 || word(tk, m + 16)? != 65536 { return None; }
        let md = find(mdia, b"mdhd")?;
        let scale = word(md, if *md.first()? == 1 { 20 } else { 12 })?;
        let table = find(find(mdia, b"minf")?, b"stbl")?;
        let entry = video_entry(find(table, b"stsd")?)?;
        let keys = samples(table, media?, scale)?;
        // A simple edit that removes the decode delay is common. Other edits move the time line.
        if let Some(ed) = find(trak, b"edts") {
            let list = find(ed, b"elst")?;
            let width = if *list.first()? == 1 { 8 } else { 4 };
            if word(list, 4)? != 1 || number(list.get(8 + width..8 + 2 * width)?)? != (keys.first()?.seconds * scale as f64).round() as u64 || word(list, 8 + 2 * width)? != 65536 { return None; }
        }
        let zero = keys.first()?.seconds;
        return Some(Index { track: 1, entry, keys: keys.into_iter().map(|mut k| { k.seconds -= zero; k }).collect() });
    }
}
fn video_entry(stsd: &[u8]) -> Option<Vec<u8>> {
    if word(stsd, 4)? != 1 { return None; }
    let (kind, sample) = child(&mut stsd.get(8..)?)?;
    let (codec, config): (&[u8], &[u8]) = match kind {
        b"avc1" => (b"V_MPEG4/ISO/AVC", b"avcC"),
        b"hvc1" | b"hev1" => (b"V_MPEGH/ISO/HEVC", b"hvcC"),
        _ => return None,
    };
    let extra = sample.get(78..)?;
    // Let ffmpeg keep any special display or colour information we cannot carry across.
    for tag in [b"dvcC", b"dvvC", b"colr", b"clli", b"mdcv", b"fiel"] { if find(extra, tag).is_some() { return None; } }
    let mut video = Vec::new();
    put(&mut video, &[0xb0], &sample[24..26])?;
    put(&mut video, &[0xba], &sample[26..28])?;
    let mut entry = Vec::new();
    for tag in [0xd7, 0x83] { put(&mut entry, &[tag], &[1])?; }
    put(&mut entry, &[0x73, 0xc5], &[1])?;
    put(&mut entry, &[0x86], codec)?;
    put(&mut entry, &[0x63, 0xa2], find(extra, config)?)?;
    put(&mut entry, &[0xe0], &video)?;
    Some(entry)
}

/// Expand time runs as we go, never allocating by a sample count from the file.
struct Runs<'a> { data: &'a [u8], left: usize, value: usize }
impl<'a> Runs<'a> {
    fn new(b: &'a [u8]) -> Option<Self> { Some(Self { data: rows(b, 8)?, left: 0, value: 0 }) }
    fn next(&mut self) -> Option<usize> {
        if self.left == 0 {
            self.left = word(self.data, 0)?; self.value = word(self.data, 4)?;
            self.data = &self.data[8..];
        }
        self.left = self.left.checked_sub(1)?; Some(self.value)
    }
    fn done(&self) -> bool { self.left == 0 && self.data.is_empty() }
}
fn samples(table: &[u8], (start, end): (u64, u64), scale: usize) -> Option<Vec<Key>> {
    let (offsets, width) = if let Some(b) = find(table, b"stco") { (rows(b, 4)?, 4) } else { (rows(find(table, b"co64")?, 8)?, 8) };
    let mut chunks = rows(find(table, b"stsc")?, 12)?;
    let sizes = find(table, b"stsz")?;
    let fixed = word(sizes, 4)?;
    let count = word(sizes, 8)?;
    let mut sync = rows(find(table, b"stss")?, 4)?;
    let mut time = Runs::new(find(table, b"stts")?)?;
    let mut shifts = match find(table, b"ctts") { Some(b) if b.first() == Some(&0) => Some(Runs::new(b)?), Some(_) => return None, None => None };
    if scale == 0 || count > 2_000_000 || word(sync, 0)? != 1 || word(chunks, 0)? != 1 { return None; }
    let (mut sample, mut dts, mut per, mut keys) = (0usize, 0u64, 0usize, Vec::new());
    for (i, offset) in offsets.chunks_exact(width).enumerate() {
        if !chunks.is_empty() && word(chunks, 0)? == i + 1 {
            per = word(chunks, 4)?;
            if word(chunks, 8)? != 1 || per == 0 { return None; }
            chunks = &chunks[12..];
        }
        if per > count - sample { return None; }
        let mut at = number(offset)?;
        if at < start { return None; }
        for _ in 0..per {
            let size = if fixed == 0 { word(sizes, 12 + sample * 4)? } else { fixed };
            if size == 0 || at.checked_add(size as u64)? > end { return None; }
            sample += 1;
            let shift = match &mut shifts { Some(s) => s.next()?, None => 0 };
            if !sync.is_empty() && word(sync, 0)? == sample {
                if keys.len() >= MAX_KEYS { return None; }
                keys.push(Key { at, seconds: (dts + shift as u64) as f64 / scale as f64, packet: Packet::Sample(size) });
                sync = &sync[4..];
            }
            at += size as u64; dts += time.next()? as u64;
        }
    }
    (sample == count && chunks.is_empty() && sync.is_empty() && time.done() && shifts.as_ref().is_none_or(Runs::done)).then_some(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn short_or_oversized_headers() {
        for head in [&[0u8; 12][..], &[0xa3, 0xff], &[0xa3, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe], &[0x1f, 0x43]] {
            assert!(element(&mut &head[..]).is_none());
        }
        assert!(child(&mut &b"\0\0\0\x01moov\xff\xff\xff\xff\xff\xff\xff\xff"[..]).is_none());
        assert!(child(&mut &b"\0\0\0\0trak"[..]).is_none());
    }
    #[test] fn hevc_splices_preserve_the_other_units() {
        let mut data = [0, 3, 78, 1, 2, 0, 3, 42, 1, 3];
        independent(&mut data, 2).unwrap();
        assert_eq!(data, [0, 3, 78, 1, 2, 0, 3, 32, 1, 3]);
        assert!(independent(&mut data[..9], 2).is_none());
        assert!(independent(&mut [0, 0], 2).is_none());
    }
}
