use super::bits::{WORD, planes};
use crate::MAX_CELLS;
use loom_wire_bytes::{decode_base64, decode_base64_into};

static PAIRS: [[u8; 2]; 4096] = pairs();

const fn pairs() -> [[u8; 2]; 4096] {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut pairs = [[0; 2]; 4096];
    let mut value = 0;
    while value < pairs.len() {
        pairs[value] = [letters[value >> 6], letters[value & 63]];
        value += 1;
    }
    pairs
}
const LARGEST: usize = 10;
const SHORT: usize = 8;

pub fn encode_gids(gids: &[u32]) -> String {
    let Some(after) = gids.get(1..) else { return String::new() };
    let mut bytes = Vec::with_capacity(64);
    let mut start = 0;
    for (block, (old, new)) in gids.chunks(WORD).zip(after.chunks(WORD)).enumerate() {
        if new.iter().fold(0, |different, gid| different | (gid ^ gids[start])) == 0 {
            continue;
        }
        let mut changes = [0; WORD];
        for (change, (old, new)) in changes.iter_mut().zip(old.iter().zip(new)) {
            *change = u8::from(old != new);
        }
        let [mut changes] = planes(&changes, 0);
        while changes != 0 {
            let end = block * WORD + changes.trailing_zeros() as usize + 1;
            push_run(end - start, gids[start], &mut bytes);
            start = end;
            changes &= changes - 1;
        }
    }
    push_run(gids.len() - start, gids[start], &mut bytes);
    base64(&bytes)
}

const STACK_GROUPS: usize = 64;

fn with_decoded<T>(text: &[u8], f: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
    let (groups, []) = text.as_chunks::<4>() else {
        return None;
    };
    if groups.len() <= STACK_GROUPS {
        let mut stack = [0u8; STACK_GROUPS * 3];
        let size = decode_base64_into(groups, &mut stack[..groups.len() * 3])?;
        f(&stack[..size])
    } else {
        let bytes = decode_base64(text)?;
        f(&bytes)
    }
}

#[inline(always)]
fn read_run(rest: &mut &[u8]) -> Option<(usize, u32)> {
    let (run, gid) = match **rest {
        [run, gid, ref after @ ..] if (run | gid) < 0x80 => {
            *rest = after;
            (run.into(), gid.into())
        }
        _ => (varint(rest)?, varint(rest)?),
    };
    Some((run as usize, gid))
}

pub fn decode_gids(text: &str, count: usize) -> Option<Vec<u32>> {
    if count > MAX_CELLS {
        return None;
    }
    if count == 0 {
        return text.is_empty().then_some(Vec::new());
    }
    let text = text.as_bytes();
    if text.len() > (count * LARGEST).div_ceil(3) * 4 + 4 {
        return None;
    }
    with_decoded(text, |bytes| build_runs(bytes, count))
}

fn build_runs(mut rest: &[u8], count: usize) -> Option<Vec<u32>> {
    let (run, gid) = read_run(&mut rest)?;
    if run == 0 || run > count {
        return None;
    }
    if run == count {
        return rest.is_empty().then(|| vec![gid; count]);
    }
    let mut gids = vec![0; count];
    if gid != 0 {
        gids[..run].fill(gid);
    }
    fill_runs(rest, &mut gids[run..]).map(|()| gids)
}

fn fill_runs(mut rest: &[u8], mut gids: &mut [u32]) -> Option<()> {
    while !gids.is_empty() {
        let (run, gid) = read_run(&mut rest)?;
        if run == 0 || run > gids.len() {
            return None;
        }
        match gids.first_chunk_mut::<SHORT>() {
            Some(cells) if run <= SHORT => *cells = [gid, gid, gid, gid, gid, gid, gid, gid],
            Some(cells) if gid == 0 => *cells = [0; SHORT],
            _ => gids[..run].fill(gid),
        }
        gids = &mut gids[run..];
    }
    rest.is_empty().then_some(())
}

fn push_run(run: usize, gid: u32, bytes: &mut Vec<u8>) {
    if run < 0x80 && gid < 0x80 {
        bytes.extend_from_slice(&[run as u8, gid as u8]);
    } else {
        push_varint(run as u32, bytes);
        push_varint(gid, bytes);
    }
}

fn push_varint(mut value: u32, bytes: &mut Vec<u8>) {
    while value >= 0x80 {
        bytes.push(value as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
}

fn varint(rest: &mut &[u8]) -> Option<u32> {
    let mut value = 0;
    for shift in (0..=28).step_by(7) {
        let (&byte, after) = rest.split_first()?;
        *rest = after;
        if shift == 28 && byte > 0x0F {
            return None;
        }
        value |= u32::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn base64(bytes: &[u8]) -> String {
    let four = |[a, b, c]: [u8; 3]| {
        let bits = u32::from_be_bytes([0, a, b, c]) as usize;
        let ([a, b], [c, d]) = (PAIRS[bits >> 12 & 4095], PAIRS[bits & 4095]);
        [a, b, c, d]
    };
    let mut text = vec![b'='; bytes.len().div_ceil(3) * 4];
    let (groups, rest) = bytes.as_chunks::<3>();
    let (whole, tail) = text.split_at_mut(groups.len() * 4);
    for (letters, group) in whole.as_chunks_mut::<4>().0.iter_mut().zip(groups) {
        *letters = four(*group);
    }
    if let Some(&first) = rest.first() {
        let letters = four([first, rest.get(1).copied().unwrap_or(0), 0]);
        tail[..=rest.len()].copy_from_slice(&letters[..=rest.len()]);
    }
    String::from_utf8(text).unwrap_or_default()
}
