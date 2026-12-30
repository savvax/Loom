use super::{Clipboard, report, wayland, x11};
use safer_ffi::prelude::*;
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixStream,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

pub(super) const PATIENCE: Duration = Duration::from_secs(2);
pub(super) const TRANSFER_TIME: Duration = Duration::from_secs(30);
const SEND_PATIENCE: Duration = Duration::from_secs(30);
pub(super) const FORMAT_LIMIT: usize = 256;

static CLIPBOARD: OnceLock<Box<dyn Clipboard>> = OnceLock::new();

#[derive(Clone, Copy)]
pub(super) struct Changes(pub(super) extern "C" fn(char_p::Raw));

impl Changes {
    pub(super) fn publish(self, formats: &[String]) {
        report(formats, self.0);
    }
}

pub(super) fn clipboard() -> Option<&'static dyn Clipboard> {
    CLIPBOARD.get().map(AsRef::as_ref)
}

fn fits_within(current: usize, added: usize, limit: usize) -> bool {
    current.checked_add(added).is_some_and(|total| total <= limit)
}

pub(super) fn receive(mut stream: UnixStream, limit: usize, time: Duration) -> Option<Vec<u8>> {
    let deadline = Instant::now() + time;
    let mut received = Vec::new();
    let mut chunk = vec![0; 1 << 16];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        stream.set_read_timeout(Some(PATIENCE.min(left)).filter(|wait| !wait.is_zero())).ok()?;
        if left.is_zero() {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Some(received),
            Ok(count) if fits_within(received.len(), count, limit) => received.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            _ => return None,
        }
    }
}

pub(super) fn send(mut file: File, data: &[u8]) {
    let mut sent = 0;
    let mut deadline = Instant::now() + SEND_PATIENCE;
    while sent < data.len() {
        match file.write(&data[sent..]) {
            Ok(count) if count > 0 => {
                sent += count;
                deadline = Instant::now() + SEND_PATIENCE;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            _ => return,
        }
    }
}

pub(super) fn png(width: u32, height: u32, premultiplied: &[u8]) -> Option<Vec<u8>> {
    let straight: Vec<u8> = premultiplied
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| {
            let whole = |value: u8| (u32::from(value) * 255 + u32::from(a) / 2).checked_div(a.into()).unwrap_or(0).min(255) as u8;
            [whole(r), whole(g), whole(b), a]
        })
        .collect();
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&straight).ok()?;
    Some(encoded)
}

pub(super) fn connect(changes: Changes) -> bool {
    let found = || wayland::connect(changes).or_else(|| x11::connect(changes));
    CLIPBOARD.get().is_some() || found().is_some_and(|clipboard| CLIPBOARD.set(clipboard).is_ok())
}

#[cfg(test)]
mod tests {
    use super::{fits_within, png, receive, send};
    use std::{
        fs::File,
        io::{Read, Write},
        os::{fd::OwnedFd, unix::net::UnixStream},
        thread,
    };

    #[test]
    fn data_arrives_whole_or_not_at_all() {
        let data: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
        for (limit, expected) in [(data.len(), Some(data.clone())), (data.len() - 1, None)] {
            let (reader, writer) = UnixStream::pair().unwrap();
            let sent = data.clone();
            let sender = thread::spawn(move || send(File::from(OwnedFd::from(writer)), &sent));
            assert_eq!(receive(reader, limit, super::TRANSFER_TIME), expected);
            sender.join().unwrap();
        }
    }

    #[test]
    fn a_silent_owner_is_given_up() {
        let (reader, _writer) = UnixStream::pair().unwrap();
        assert_eq!(receive(reader, 1, super::TRANSFER_TIME), None);
    }

    #[test]
    fn an_owner_that_never_ends_is_given_up() {
        let (reader, mut writer) = UnixStream::pair().unwrap();
        let sender = thread::spawn(move || {
            (0..500).any(|_| {
                thread::sleep(std::time::Duration::from_millis(10));
                writer.write_all(b"x").is_err()
            })
        });
        assert_eq!(receive(reader, 1 << 20, std::time::Duration::from_millis(200)), None);
        assert!(sender.join().unwrap());
    }

    #[test]
    fn a_full_pipe_that_does_not_block_gets_everything() {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        writer.set_nonblocking(true).unwrap();
        let sender = thread::spawn(move || send(File::from(OwnedFd::from(writer)), &vec![7; 1_000_000]));
        let mut received = Vec::new();
        reader.read_to_end(&mut received).unwrap();
        sender.join().unwrap();
        assert_eq!(received, vec![7; 1_000_000]);
    }

    #[test]
    fn chunks_respect_limit_without_overflow() {
        assert!(fits_within(4, 4, 8));
        assert!(!fits_within(4, 5, 8));
        assert!(!fits_within(12, 0, 10));
        assert!(!fits_within(usize::MAX - 2, 8, usize::MAX));
        assert!(!fits_within(4, usize::MAX - 2, usize::MAX));
        assert!(fits_within(4, 8, usize::MAX - 2));
    }

    #[test]
    fn a_picture_loses_its_premultiplied_alpha() {
        let encoded = png(2, 1, &[64, 0, 128, 128, 0, 0, 0, 0]).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(encoded)).read_info().unwrap();
        let mut pixels = vec![0; 8];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, [128, 0, 255, 128, 0, 0, 0, 0]);
        assert!(png(2, 2, &[0; 4]).is_none());
    }
}
