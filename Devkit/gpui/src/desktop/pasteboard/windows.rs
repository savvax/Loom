use super::Contents;
use std::{
    cell::Cell,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const DEVICE_BITMAP: u32 = 2;
const BITMAP: u32 = 8;
const TEXT: u32 = 13;
const FILES: u32 = 15;
const BITMAP_V5: u32 = 17;
const PLAIN: &str = "CF_UNICODETEXT";
pub(super) const UTF8: &str = "text/plain;charset=utf-8";
const STANDARD: [(&str, u32); 4] = [(PLAIN, TEXT), ("CF_HDROP", FILES), ("CF_DIB", BITMAP), ("CF_DIBV5", BITMAP_V5)];
const LINK: &str = "UniformResourceLocatorW";
const PICTURES: [&str; 5] = ["PNG", "JFIF", "image/jpeg", "image/tiff", "Portable Document Format"];
const MARKS: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
const TERMINATED: [&str; 4] = ["HTML Format", "Rich Text Format", MARKS[0], "org.nspasteboard.ConcealedType"];
const LIMIT: usize = 4 << 20;
const LINK_LIMIT: usize = 128 << 10;
const PICTURE_LIMIT: usize = 64 << 20;
const BITMAP_LIMIT: usize = 128 << 20;
const HEADER: usize = 124;
const FIELDS: usize = 12;
const PATIENCE: Duration = Duration::from_millis(100);
const PAUSE: Duration = Duration::from_millis(5);

pub(super) trait System: Send + Sync {
    type Owner;
    fn sequence(&self) -> u32;
    fn formats(&self) -> Vec<u32>;
    fn name(&self, format: u32) -> Option<String>;
    fn register(&self, name: &str) -> Option<u32>;
    fn open(&self, writing: bool) -> Option<Self::Owner>;
    fn close(&self, owner: Self::Owner) -> bool;
    fn empty(&self) -> bool;
    fn size(&self, format: u32) -> usize;
    fn read(&self, format: u32, size: usize, bytes: &mut [u8]) -> bool;
    fn write(&self, format: u32, bytes: &[u8]) -> bool;
}

type Offers = Vec<(u32, Arc<[u8]>)>;

enum Stage<O> {
    Over,
    Trying(Instant),
    Busy(Instant),
    Failed,
    Read,
    Pending(O, Offers, Option<u32>),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Turn {
    Over,
    Try,
    Done,
}

pub(super) struct Board<S: System> {
    system: S,
    stage: Cell<Stage<S::Owner>>,
}

impl<S: System> Board<S> {
    pub(super) const fn new(system: S) -> Self {
        Self { system, stage: Cell::new(Stage::Over) }
    }

    pub(super) fn sequence(&self) -> u32 {
        self.system.sequence()
    }

    pub(super) fn turn(&self, cancelled: bool) -> Turn {
        match self.stage.replace(Stage::Over) {
            Stage::Pending(owner, offers, expected) => {
                let written = !cancelled && self.write(offers, expected);
                let closed = self.system.close(owner);
                if written && closed { Turn::Done } else { Turn::Over }
            }
            Stage::Read if !cancelled => Turn::Done,
            Stage::Over if !cancelled => {
                self.stage.set(Stage::Trying(Instant::now() + PATIENCE));
                Turn::Try
            }
            Stage::Busy(end) if !cancelled => {
                self.stage.set(Stage::Trying(end));
                Turn::Try
            }
            _ => Turn::Over,
        }
    }

    pub(super) fn publish(&self, contents: Contents, expected: Option<u32>) -> bool {
        let Some(offers) = self.offers(contents) else { return false };
        let Some(owner) = self.open(true) else { return false };
        self.stage.set(Stage::Pending(owner, offers, expected));
        true
    }

    fn write(&self, offers: Offers, expected: Option<u32>) -> bool {
        if expected.is_some_and(|expected| expected != self.system.sequence()) || !self.system.empty() {
            return false;
        }
        for (format, bytes) in offers {
            if !self.system.write(format, &bytes) {
                self.system.empty();
                return false;
            }
        }
        true
    }

    fn offers(&self, mut contents: Contents) -> Option<Offers> {
        for (name, bytes) in contents.iter_mut().filter(|(name, _)| name == UTF8) {
            (*name, *bytes) = (PLAIN.into(), wire(bytes)?.into());
        }
        if contents.iter().all(|(name, _)| name != PLAIN) {
            let link = contents.iter().find(|(name, _)| name == LINK).map(|(_, link)| link.clone());
            contents.extend(link.map(|link| (PLAIN.into(), link)));
        }
        contents.sort_by_key(|(name, _)| !MARKS.contains(&name.as_str()));
        let offer = |(name, bytes): (String, Arc<[u8]>)| {
            let bytes = if TERMINATED.contains(&name.as_str()) { [&bytes, &[0][..]].concat().into() } else { bytes };
            let fits = !bytes.is_empty() && bytes.len() <= limit(&name);
            let format = fits.then(|| self.format(&name)).flatten()?;
            Some((format, bytes))
        };
        contents.into_iter().map(offer).collect()
    }

    fn open(&self, writing: bool) -> Option<S::Owner> {
        let end = match self.stage.replace(Stage::Failed) {
            Stage::Trying(end) => end,
            other => {
                self.stage.set(other);
                return None;
            }
        };
        let owner = self.system.open(writing);
        if owner.is_none() && Instant::now() < end {
            thread::sleep(PAUSE);
            self.stage.set(Stage::Busy(end));
        }
        owner
    }

    fn listed(&self) -> Vec<u32> {
        let mut formats = self.system.formats();
        if synthesized(&formats) {
            formats.retain(|format| *format != BITMAP_V5);
        }
        formats
    }

    fn link_alone(&self, formats: &[u32]) -> bool {
        !formats.contains(&TEXT) && self.system.register(LINK).is_some_and(|link| formats.contains(&link))
    }

    fn format(&self, name: &str) -> Option<u32> {
        let standard = STANDARD.iter().find(|(standard, _)| *standard == name);
        standard.map_or_else(|| self.system.register(name), |(_, format)| Some(*format))
    }

    fn name(&self, format: u32) -> Option<String> {
        if let Some((name, _)) = STANDARD.iter().find(|(_, standard)| *standard == format) {
            return Some((*name).into());
        }
        let name = self.system.name(format).filter(|name| !name.contains('\n') && STANDARD.iter().all(|(standard, _)| standard != name))?;
        let known = MARKS.iter().chain(&TERMINATED).chain(&PICTURES).chain([&LINK]).find(|known| known.eq_ignore_ascii_case(&name));
        Some(known.map_or(name, |known| (*known).into()))
    }

    pub(super) fn formats(&self) -> Vec<String> {
        let formats = self.listed();
        let mut names: Vec<String> = formats.iter().filter_map(|format| self.name(*format)).collect();
        if self.link_alone(&formats) {
            names.push(PLAIN.into());
        }
        names
    }

    pub(super) fn read(&self, name: &str, most: usize) -> Option<Vec<u8>> {
        let owner = self.open(false)?;
        let result = (|| {
            let sequence = self.system.sequence();
            let source = if name == PLAIN && self.link_alone(&self.system.formats()) { LINK } else { name };
            let (format, most) = (self.format(source)?, most.min(limit(source)));
            let offered = format != BITMAP_V5 || self.listed().contains(&format);
            let size = if offered { self.system.size(format) } else { 0 };
            if size == 0 || size > most {
                return None;
            }
            let current = |bytes: &mut [u8]| self.system.read(format, size, bytes) && self.system.sequence() == sequence;
            let mut header = [0; FIELDS];
            if format == BITMAP_V5 && !(current(&mut header) && fits(size, &header)) {
                return None;
            }
            let mut bytes = vec![0; size];
            current(&mut bytes).then_some(bytes)
        })();
        if !self.system.close(owner) {
            return None;
        }
        let mut bytes = result?;
        self.stage.set(Stage::Read);
        if TERMINATED.contains(&name) {
            bytes.truncate(bytes.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1));
        }
        Some(bytes)
    }

    pub(super) fn offer(&self, contents: Contents) -> bool {
        self.publish(contents, None)
    }
}

fn limit(name: &str) -> usize {
    match name {
        LINK => LINK_LIMIT,
        "CF_DIB" | "CF_DIBV5" => BITMAP_LIMIT,
        name if PICTURES.contains(&name) => PICTURE_LIMIT,
        _ => LIMIT,
    }
}

fn synthesized(formats: &[u32]) -> bool {
    let before = formats.iter().position(|format| *format == BITMAP_V5).map_or(&[][..], |index| &formats[..index]);
    before.contains(&BITMAP) && before.contains(&DEVICE_BITMAP)
}

fn field(header: &[u8], offset: usize) -> Option<i64> {
    let bytes = header.get(offset..offset + 4)?;
    Some(i64::from(i32::from_le_bytes(bytes.try_into().ok()?)))
}

fn fits(size: usize, header: &[u8]) -> bool {
    if size < HEADER || header.len() != FIELDS {
        return false;
    }
    let (Some(length), Some(width), Some(height)) = (field(header, 0), field(header, 4), field(header, 8)) else {
        return false;
    };
    let height = height.abs();
    length == HEADER as i64 && width > 0 && height > 0 && width <= BITMAP_LIMIT as i64 / 4 / height
}

fn wire(text: &[u8]) -> Option<Vec<u8>> {
    if text.len() > LIMIT * 2 || text.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(text).ok()?;
    let mut units = Vec::with_capacity(text.len() + 1);
    let mut returned = false;
    for unit in text.encode_utf16() {
        let feed = unit == u16::from(b'\n');
        if !(feed && returned) {
            if feed || unit == u16::from(b'\r') {
                units.extend([u16::from(b'\r'), u16::from(b'\n')]);
            } else {
                units.push(unit);
            }
        }
        returned = unit == u16::from(b'\r');
    }
    if units.len() >= LIMIT / 2 {
        return None;
    }
    units.push(0);
    Some(units.into_iter().flat_map(u16::to_le_bytes).collect())
}

#[cfg(test)]
mod tests {
    use super::{
        BITMAP, BITMAP_LIMIT, BITMAP_V5, Board, Contents, DEVICE_BITMAP, FILES, LIMIT, LINK, MARKS, PLAIN, System, TERMINATED, TEXT, Turn, UTF8,
        fits, limit, synthesized, wire,
    };
    use std::{
        sync::{Mutex, MutexGuard},
        time::{Duration, Instant},
    };

    #[derive(Default)]
    struct State {
        sequence: u32,
        offers: Vec<(u32, Vec<u8>)>,
        order: Option<Vec<u32>>,
        names: Vec<String>,
        contention: usize,
        busy_until: Option<Instant>,
        opens: usize,
        closes: usize,
        reads: usize,
        asked: Vec<u32>,
        reported: Option<usize>,
        fails: Option<u32>,
        taken: Option<Vec<(u32, Vec<u8>)>>,
        changes_when_read: bool,
        lost: bool,
        cancelled: bool,
        cancels_when_opened: Option<usize>,
        cancels_when_read: bool,
    }

    #[derive(Default)]
    struct Fake(Mutex<State>);

    impl Fake {
        fn state(&self) -> MutexGuard<'_, State> {
            self.0.lock().unwrap()
        }
    }

    impl System for Fake {
        type Owner = ();

        fn sequence(&self) -> u32 {
            self.state().sequence
        }

        fn formats(&self) -> Vec<u32> {
            let state = self.state();
            state.order.clone().unwrap_or_else(|| state.offers.iter().map(|(format, _)| *format).collect())
        }

        fn name(&self, format: u32) -> Option<String> {
            self.state().names.get(format.checked_sub(0xc000)? as usize).cloned()
        }

        fn register(&self, name: &str) -> Option<u32> {
            let names = &mut self.state().names;
            let found = names.iter().position(|known| known.eq_ignore_ascii_case(name)).unwrap_or(names.len());
            if found == names.len() {
                names.push(name.into());
            }
            Some(0xc000 + found as u32)
        }

        fn open(&self, _: bool) -> Option<()> {
            let mut state = self.state();
            state.opens += 1;
            state.cancelled |= state.cancels_when_opened == Some(state.opens);
            if let Some(taken) = state.taken.take() {
                state.offers = taken;
                state.sequence += 1;
            }
            (state.opens > state.contention && state.busy_until.is_none_or(|end| Instant::now() >= end)).then_some(())
        }

        fn close(&self, (): ()) -> bool {
            let mut state = self.state();
            state.closes += 1;
            !state.lost
        }

        fn empty(&self) -> bool {
            let mut state = self.state();
            state.sequence += 1;
            state.offers.clear();
            true
        }

        fn size(&self, format: u32) -> usize {
            let mut state = self.state();
            state.asked.push(format);
            let size = state.offers.iter().find(|(offered, _)| *offered == format).map(|(_, bytes)| bytes.len());
            size.map_or(0, |size| state.reported.unwrap_or(size))
        }

        fn read(&self, format: u32, size: usize, bytes: &mut [u8]) -> bool {
            let mut state = self.state();
            state.reads += 1;
            state.sequence += u32::from(state.changes_when_read);
            state.cancelled |= state.cancels_when_read;
            let Some((_, offered)) = state.offers.iter().find(|(offered, block)| *offered == format && block.len() == size && bytes.len() <= size) else {
                return false;
            };
            bytes.copy_from_slice(&offered[..bytes.len()]);
            true
        }

        fn write(&self, format: u32, bytes: &[u8]) -> bool {
            let mut state = self.state();
            let taken = state.fails != Some(format);
            if taken {
                state.offers.push((format, bytes.into()));
            }
            taken
        }
    }

    fn board() -> Board<Fake> {
        Board::new(Fake::default())
    }

    fn counts(board: &Board<Fake>) -> (usize, usize) {
        let state = board.system.state();
        (state.opens, state.closes)
    }

    fn contents(parts: &[(&str, &[u8])]) -> Contents {
        parts.iter().map(|(name, bytes)| ((*name).into(), (*bytes).into())).collect()
    }

    fn hold(board: &Board<Fake>, parts: &[(&str, &[u8])]) {
        let offers = parts.iter().map(|(name, bytes)| (board.format(name).unwrap(), bytes.to_vec())).collect();
        board.system.state().offers = offers;
    }

    fn held(board: &Board<Fake>, name: &str) -> Option<Vec<u8>> {
        let format = board.format(name);
        board.system.state().offers.iter().find(|(offered, _)| Some(*offered) == format).map(|(_, bytes)| bytes.clone())
    }

    fn finish<T>(board: &Board<Fake>, mut attempt: impl FnMut() -> Option<T>) -> Option<T> {
        let mut result = None;
        for _ in 0..1000 {
            let cancelled = board.system.state().cancelled;
            match board.turn(cancelled) {
                Turn::Try => result = attempt(),
                Turn::Done => return result,
                Turn::Over => return None,
            }
        }
        panic!("the wait has no end")
    }

    fn publish(board: &Board<Fake>, contents: Contents, expected: Option<u32>) -> bool {
        finish(board, || board.publish(contents.clone(), expected).then_some(())).is_some()
    }

    fn offer(board: &Board<Fake>, contents: Contents) -> bool {
        finish(board, || board.offer(contents.clone()).then_some(())).is_some()
    }

    fn copy(board: &Board<Fake>, text: &[u8]) -> bool {
        offer(board, contents(&[(UTF8, text)]))
    }

    fn read(board: &Board<Fake>, name: &str) -> Option<Vec<u8>> {
        read_up_to(board, name, usize::MAX)
    }

    fn read_up_to(board: &Board<Fake>, name: &str, most: usize) -> Option<Vec<u8>> {
        finish(board, || board.read(name, most))
    }

    fn encoded(text: &str) -> Vec<u8> {
        text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    fn header(length: i32, width: i32, height: i32) -> Vec<u8> {
        [length, width, height].into_iter().flat_map(i32::to_le_bytes).collect()
    }

    #[test]
    fn unicode_text_is_encoded_and_nul_is_refused() {
        let value = "Grüße 👩🏾‍💻\nمرحبا 你好";
        assert_eq!(wire(value.as_bytes()), Some(encoded(&value.replace('\n', "\r\n"))));
        assert_eq!(wire("truncate\0here".as_bytes()), None);
        assert_eq!(wire(b""), Some(vec![0, 0]));
        assert_eq!(wire(&[0xff, 0xfe]), None);
    }

    #[test]
    fn unicode_text_normalizes_cr_and_lf() {
        let expected = "A\r\nB\r\nC\r\nD\r\n\r\n🌍\r\n";
        assert_eq!(wire("A\rB\r\nC\nD\r\r\n🌍\r".as_bytes()), Some(encoded(expected)));
        assert_eq!(wire(b"\n\r"), Some(encoded("\r\n\r\n")));
        assert_eq!(wire(b"\r\n\n"), Some(encoded("\r\n\r\n")));
    }

    #[test]
    fn text_is_bounded_before_and_after_it_is_encoded() {
        let most = LIMIT / 2 - 1;
        assert_eq!(wire(&vec![b'a'; most]).map(|bytes| bytes.len()), Some(LIMIT));
        assert_eq!(wire(&vec![b'a'; most + 1]), None);
        assert_eq!(wire(&vec![b'\n'; most / 2]).map(|bytes| bytes.len()), Some(most / 2 * 4 + 2));
        assert_eq!(wire(&vec![b'\n'; most / 2 + 1]), None);
        let wide = "€".repeat(LIMIT * 2 / 3);
        assert_eq!(wide.len(), LIMIT * 2 - 2);
        assert_eq!(wire(wide.as_bytes()), None);
        assert_eq!(wire(&vec![b'a'; LIMIT * 2 + 1]), None);
    }

    #[test]
    fn every_format_has_its_limit() {
        assert_eq!(limit("CF_UNICODETEXT"), 4 << 20);
        assert_eq!(limit("CF_HDROP"), 4 << 20);
        assert_eq!(limit("CF_DIB"), 128 << 20);
        assert_eq!(limit("CF_DIBV5"), 128 << 20);
        assert_eq!(limit("UniformResourceLocatorW"), 128 << 10);
        for name in ["PNG", "JFIF", "image/jpeg", "image/tiff", "Portable Document Format"] {
            assert_eq!(limit(name), 64 << 20, "{name}");
        }
        assert_eq!(limit("png"), 4 << 20);
        assert_eq!(limit("HTML Format"), 4 << 20);
        assert_eq!(limit(""), 4 << 20);
    }

    #[test]
    fn a_bitmap_that_windows_made_is_not_offered() {
        assert!(synthesized(&[DEVICE_BITMAP, BITMAP, BITMAP_V5]));
        assert!(synthesized(&[BITMAP, 0, DEVICE_BITMAP, BITMAP_V5, TEXT]));
        assert!(!synthesized(&[BITMAP_V5, BITMAP, DEVICE_BITMAP]));
        assert!(!synthesized(&[BITMAP, BITMAP_V5, DEVICE_BITMAP]));
        assert!(!synthesized(&[DEVICE_BITMAP, BITMAP]));
        assert!(!synthesized(&[]));
    }

    #[test]
    fn a_bitmap_header_must_describe_what_fits() {
        let pixels = (BITMAP_LIMIT / 4) as i32;
        assert!(fits(124, &header(124, 1, 1)));
        assert!(fits(124, &header(124, pixels, -1)));
        assert!(fits(124, &header(124, pixels / 2, 2)));
        assert!(!fits(124, &header(124, pixels + 1, 1)));
        assert!(!fits(124, &header(124, pixels / 2 + 1, -2)));
        assert!(!fits(123, &header(124, 1, 1)));
        assert!(!fits(124, &header(40, 1, 1)));
        assert!(!fits(124, &header(124, 0, 1)));
        assert!(!fits(124, &header(124, -1, 1)));
        assert!(!fits(124, &header(124, 1, 0)));
        assert!(!fits(124, &header(124, 1, i32::MIN)));
        assert!(fits(usize::MAX, &header(124, 1, pixels)));
        assert!(!fits(124, &header(124, 2, i32::MAX)));
        assert!(!fits(124, &header(124, 1, 1)[..11]));
        assert!(!fits(124, &[header(124, 1, 1), vec![0]].concat()));
    }

    #[test]
    fn a_copy_tries_until_the_clipboard_opens_and_refuses_a_nul() {
        let (board, value) = (board(), "Grüße 👩🏾‍💻\nمرحبا 你好");
        let wire = encoded(&value.replace('\n', "\r\n"));
        board.system.state().contention = 2;
        assert!(copy(&board, value.as_bytes()));
        assert_eq!((counts(&board), board.sequence()), ((3, 1), 1));
        assert_eq!(read(&board, PLAIN), Some(wire.clone()));
        assert!(!copy(&board, b"truncate\0here"));
        board.system.state().contention = usize::MAX;
        assert!(!copy(&board, b"busy"));
        assert_eq!(counts(&board).1, 2);
        board.system.state().contention = 0;
        assert_eq!(read(&board, PLAIN), Some(wire));
    }

    #[test]
    fn a_copy_and_a_read_wait_for_a_program_that_holds_the_clipboard() {
        let board = board();
        let busy = |time| board.system.state().busy_until = Some(Instant::now() + time);
        assert!(copy(&board, b"old"));
        assert!(offer(&board, Vec::new()));
        assert!(board.formats().is_empty());
        busy(Duration::from_millis(50));
        assert!(copy(&board, b"new"));
        busy(Duration::from_millis(50));
        assert_eq!(read(&board, PLAIN), Some(encoded("new")));
        let start = Instant::now();
        busy(Duration::from_secs(3600));
        assert!(!copy(&board, b"stuck"));
        assert!(start.elapsed() < Duration::from_secs(1));
        busy(Duration::ZERO);
        assert_eq!(read(&board, PLAIN), Some(encoded("new")));
    }

    #[test]
    fn a_block_of_another_size_is_refused_and_a_made_bitmap_is_never_asked_for() {
        let board = board();
        hold(&board, &[(PLAIN, &[0x41, 0, 0, 0])]);
        board.system.state().reported = Some(isize::MAX as usize);
        assert_eq!(read(&board, PLAIN), None);
        assert_eq!(board.system.state().reads, 0);
        board.system.state().reported = Some(2);
        assert_eq!(read(&board, PLAIN), None);
        board.system.state().order = Some(vec![DEVICE_BITMAP, BITMAP, BITMAP_V5]);
        board.system.state().asked.clear();
        assert_eq!(read(&board, "CF_DIBV5"), None);
        assert!(board.system.state().asked.is_empty(), "asking for a CF_DIBV5 that Windows makes shifts the CF_DIB read afterwards");
    }

    #[test]
    fn an_answer_of_another_copy_is_dropped() {
        let board = board();
        assert!(copy(&board, b"live"));
        hold(&board, &[(PLAIN, &encoded("live")), ("CF_DIBV5", &bitmap(124, 1, u32::MAX))]);
        board.system.state().changes_when_read = true;
        assert_eq!(read(&board, PLAIN), None);
        assert_eq!(read(&board, "CF_DIBV5"), None);
        assert_eq!(board.system.state().reads, 2);
        assert_eq!(counts(&board).0, counts(&board).1);
        board.system.state().lost = true;
        assert!(!copy(&board, b"lost"));
    }

    #[test]
    fn a_cancelled_copy_leaves_what_was_there() {
        let board = board();
        board.system.state().cancelled = true;
        assert!(!copy(&board, b"cancel"));
        assert_eq!((counts(&board), board.sequence()), ((0, 0), 0));
        board.system.state().cancelled = false;
        assert!(copy(&board, b"live"));
        let (sequence, start) = (board.sequence(), Instant::now());
        board.system.state().busy_until = Some(start + Duration::from_secs(3600));
        board.system.state().cancels_when_opened = Some(3);
        assert!(!copy(&board, b"cancel"));
        assert_eq!((counts(&board), board.sequence()), ((3, 1), sequence));
        assert!(start.elapsed() < Duration::from_millis(100));
        let mut state = board.system.state();
        (state.busy_until, state.cancels_when_opened, state.cancelled) = (None, None, false);
        drop(state);
        assert_eq!(read(&board, PLAIN), Some(encoded("live")));
        assert!(copy(&board, b"next"));
        assert_eq!(read(&board, PLAIN), Some(encoded("next")));
    }

    #[test]
    fn cancellation_on_successful_open_preserves_the_previous_copy() {
        let board = board();
        assert!(copy(&board, b"live"));
        let sequence = board.sequence();
        board.system.state().cancels_when_opened = Some(2);
        assert!(!copy(&board, b"cancelled"));
        assert_eq!((counts(&board), board.sequence()), ((2, 2), sequence));
        board.system.state().cancelled = false;
        assert_eq!(read(&board, PLAIN), Some(encoded("live")));
        assert!(copy(&board, b"next"));
        assert_eq!(read(&board, PLAIN), Some(encoded("next")));
    }

    #[test]
    fn a_read_cancelled_in_progress_returns_no_data() {
        let board = board();
        assert!(copy(&board, b"live"));
        board.system.state().cancels_when_read = true;
        assert_eq!(read(&board, PLAIN), None);
        assert_eq!((counts(&board), board.system.state().reads), ((2, 2), 1));
        assert_eq!(read(&board, PLAIN), None);
        assert_eq!((counts(&board), board.system.state().reads), ((2, 2), 1));
        let mut state = board.system.state();
        (state.cancels_when_read, state.cancelled) = (false, false);
        drop(state);
        assert_eq!(read(&board, PLAIN), Some(encoded("live")));
    }

    #[test]
    fn formatted_text_the_text_of_the_app_and_plain_text_share_one_offer() {
        let (board, html, rtf) = (board(), "<b>Grüße</b> <a href=\"https://example.org/\">東京</a>".as_bytes(), br"{\rtf1\ansi {\b Gr\u252?\u223?e}}");
        let (payload, plain) = ([0, 0xff, 0, 1], encoded("Grüße 東京 👋"));
        let names = ["TelegramTextPboardType", "HTML Format", "Rich Text Format", PLAIN];
        assert!(offer(&board, contents(&[(names[0], &payload), (names[1], html), (names[2], rtf), (PLAIN, &plain)])));
        assert_eq!((board.formats(), counts(&board), board.sequence()), (names.map(String::from).to_vec(), (1, 1), 1));
        assert_eq!(held(&board, names[1]), Some([html, &[0]].concat()));
        assert_eq!(held(&board, names[2]), Some([rtf, &[0][..]].concat()));
        for (name, bytes) in [(names[0], &payload[..]), (names[1], html), (names[2], rtf), (PLAIN, &plain)] {
            assert_eq!(read(&board, name).as_deref(), Some(bytes), "{name}");
        }
        hold(&board, &[(names[2], &[rtf, &[0, 0, 0][..]].concat()), (names[0], &[1, 0, 0])]);
        assert_eq!(read(&board, names[2]).as_deref(), Some(&rtf[..]));
        assert_eq!(read(&board, names[0]), Some(vec![1, 0, 0]));
        assert!(copy(&board, b"Another app"));
        assert_eq!(board.formats(), [PLAIN]);
        assert_eq!(read(&board, names[0]), None);
    }

    #[test]
    fn a_copy_made_while_ours_waits_for_the_clipboard_is_kept() {
        let board = board();
        assert!(copy(&board, b"ours"));
        for part in ["HTML Format", "org.nspasteboard.ConcealedType"] {
            let ((opens, closes), sequence) = (counts(&board), board.sequence());
            board.system.state().contention = opens + 1;
            board.system.state().taken = Some(vec![(TEXT, encoded("theirs"))]);
            assert!(!publish(&board, contents(&[(PLAIN, &encoded("ours")), (part, b"ours")]), Some(sequence)));
            assert_eq!(counts(&board).1, closes + 1);
            assert_eq!(board.formats(), [PLAIN]);
            assert_eq!(read(&board, PLAIN), Some(encoded("theirs")));
            assert!(copy(&board, b"ours"));
        }
        assert_eq!(read(&board, PLAIN), Some(encoded("ours")));
        assert!(publish(&board, contents(&[(PLAIN, &encoded("more"))]), Some(board.sequence())));
        assert_eq!(read(&board, PLAIN), Some(encoded("more")));
    }

    #[test]
    fn a_concealed_copy_carries_its_marks_before_the_text() {
        for text in ["private", ""] {
            let board = board();
            let parts = [(PLAIN, encoded(text)), (TERMINATED[3], text.into()), (MARKS[0], vec![]), (MARKS[1], vec![0; 4]), (MARKS[2], vec![0; 4])];
            assert!(offer(&board, contents(&parts.each_ref().map(|(name, bytes)| (*name, &bytes[..])))));
            assert_eq!(board.formats(), [MARKS[0], MARKS[1], MARKS[2], PLAIN, "org.nspasteboard.ConcealedType"]);
            assert_eq!(held(&board, MARKS[0]), Some(vec![0]));
            assert_eq!(held(&board, MARKS[1]), Some(vec![0; 4]));
            assert_eq!(held(&board, MARKS[2]), Some(vec![0; 4]));
            assert_eq!(read(&board, TERMINATED[3]).as_deref(), Some(text.as_bytes()));
            assert!(copy(&board, b"public"));
            assert_eq!(board.formats(), [PLAIN]);
        }
    }

    #[test]
    fn an_offer_without_its_marks_is_never_published() {
        let (board, private) = (board(), encoded("private"));
        let marked = || contents(&[(PLAIN, &private), (MARKS[0], &[]), (MARKS[1], &[0; 4]), (MARKS[2], &[0; 4])]);
        for mark in MARKS {
            assert!(copy(&board, b"open"));
            let format = board.format(mark);
            board.system.state().fails = format;
            assert!(!offer(&board, marked()));
            assert!(board.system.state().offers.is_empty());
            board.system.state().fails = None;
            assert!(offer(&board, marked()));
            assert_eq!(board.formats(), [MARKS[0], MARKS[1], MARKS[2], PLAIN]);
        }
    }

    #[test]
    fn a_copy_that_fails_halfway_leaves_nothing_behind() {
        let board = board();
        assert!(offer(&board, contents(&[("HTML Format", b"<b>a</b>")])));
        board.system.state().fails = Some(TEXT);
        assert!(!offer(&board, contents(&[("HTML Format", b"<b>a</b>"), (PLAIN, &encoded("a"))])));
        assert!(board.system.state().offers.is_empty());
        assert_eq!(counts(&board), (2, 2));
    }

    #[test]
    fn a_link_is_offered_as_text_until_the_copy_has_its_own() {
        let (board, link, own) = (board(), encoded("https://example.org/?x=1#c"), encoded("Example"));
        assert!(offer(&board, contents(&[(LINK, &link)])));
        assert_eq!(board.formats(), [LINK, PLAIN]);
        assert_eq!(held(&board, PLAIN), Some(link.clone()));
        assert!(offer(&board, contents(&[(LINK, &link), (PLAIN, &own)])));
        assert_eq!(board.formats(), [LINK, PLAIN]);
        assert_eq!(read(&board, PLAIN), Some(own));
        assert_eq!(read(&board, LINK), Some(link.clone()));
        hold(&board, &[(LINK, &link)]);
        assert_eq!(board.formats(), [LINK, PLAIN]);
        assert_eq!(read(&board, PLAIN), Some(link));
    }

    #[test]
    fn text_fallback_uses_the_formats_present_when_the_clipboard_opens() {
        let board = board();
        hold(&board, &[(LINK, &encoded("https://example.org/"))]);
        let link = board.format(LINK).unwrap();
        board.system.state().taken = Some(vec![(link, encoded("https://example.net/")), (TEXT, encoded("new text"))]);
        assert_eq!(read(&board, PLAIN), Some(encoded("new text")));
    }

    #[test]
    fn listing_reads_nothing_and_knows_names_in_any_case() {
        let board = board();
        let names = ["Png", "HTML format", "TelegramRichTextMessagePboardType", "CF_HDROP", "Ole Private Data"];
        hold(&board, &names.map(|name| (name, &[1][..])));
        assert_eq!(board.formats(), ["PNG", "HTML Format", "TelegramRichTextMessagePboardType", "CF_HDROP", "Ole Private Data"]);
        let odd = ["CF_DIB", "Two\nlines"].map(|name| board.system.register(name).unwrap());
        board.system.state().order = Some([&[1, DEVICE_BITMAP, FILES, 0x80, 0xffff][..], &odd].concat());
        assert_eq!(board.formats(), ["CF_HDROP"]);
        let reads = board.system.state().reads;
        assert_eq!((reads, counts(&board)), (0, (0, 0)));
    }

    fn bitmap(size: u32, width: u32, height: u32) -> Vec<u8> {
        let words = [size, width, height, 0x0020_0001, 3, 4, 0, 0, 0, 0, 0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];
        [&words.map(u32::to_le_bytes).concat()[..], &[0; 68], &[0, 0, 255, 128]].concat()
    }

    #[test]
    fn a_bitmap_with_transparency_is_read_when_the_program_offered_it_itself() {
        let (board, own, flat) = (board(), bitmap(124, 1, u32::MAX), vec![40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        hold(&board, &[("CF_DIBV5", &own)]);
        assert_eq!(board.formats(), ["CF_DIBV5"]);
        assert_eq!(read(&board, "CF_DIBV5"), Some(own.clone()));
        hold(&board, &[("CF_DIBV5", &own), ("CF_DIB", &flat)]);
        for made in [[BITMAP, DEVICE_BITMAP, BITMAP_V5], [DEVICE_BITMAP, BITMAP, BITMAP_V5]] {
            board.system.state().order = Some(made.into());
            assert_eq!(board.formats(), ["CF_DIB"]);
            assert_eq!((read(&board, "CF_DIBV5"), read(&board, "CF_DIB")), (None, Some(flat.clone())));
        }
        for order in [[BITMAP_V5, DEVICE_BITMAP, BITMAP], [BITMAP, BITMAP_V5, DEVICE_BITMAP], [DEVICE_BITMAP, BITMAP_V5, BITMAP]] {
            board.system.state().order = Some(order.into());
            assert_eq!(board.formats().len(), 2);
            assert_eq!(read(&board, "CF_DIBV5"), Some(own.clone()));
        }
        board.system.state().order = None;
        for malformed in [bitmap(40, 1, u32::MAX), bitmap(124, 1, 0x8000_0000), bitmap(124, 0x7fff_ffff, 0x7fff_ffff)] {
            hold(&board, &[("CF_DIBV5", &malformed), ("CF_DIB", &flat)]);
            assert_eq!((read(&board, "CF_DIBV5"), read(&board, "CF_DIB")), (None, Some(flat.clone())));
        }
    }

    #[test]
    fn a_block_over_its_limit_is_neither_read_nor_offered() {
        let board = board();
        let limits = [
            (PLAIN, 4 << 20),
            ("HTML Format", 4 << 20),
            ("Rich Text Format", 4 << 20),
            ("CF_HDROP", 4 << 20),
            ("TelegramTextPboardType", 4 << 20),
            (LINK, 128 << 10),
            ("PNG", 64 << 20),
            ("Portable Document Format", 64 << 20),
            ("CF_DIB", 128 << 20),
            ("CF_DIBV5", 128 << 20),
        ];
        for (name, most) in limits {
            assert_eq!(limit(name), most);
            hold(&board, &[(name, &[0x41, 0])]);
            board.system.state().reported = Some(most + 1);
            assert_eq!(read(&board, name), None, "{name}");
        }
        assert_eq!(board.system.state().reads, 0);
        board.system.state().reported = None;
        assert!(copy(&board, b"before"));
        assert!(!copy(&board, &vec![b'a'; 2 << 20]));
        assert!(!offer(&board, contents(&[(PLAIN, &encoded(&"a".repeat(2 << 20)))])));
        assert_eq!(read(&board, PLAIN), Some(encoded("before")));
        assert_eq!((read_up_to(&board, PLAIN, 13), read_up_to(&board, PLAIN, 14)), (None, Some(encoded("before"))));
    }
}
