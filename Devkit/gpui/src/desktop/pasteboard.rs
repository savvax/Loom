use safer_ffi::prelude::*;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "windows")]
mod win32;
#[cfg(any(target_os = "windows", test))]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
use linux::{Changes, FORMAT_LIMIT, PATIENCE, TRANSFER_TIME, clipboard, receive, send};
#[cfg(target_os = "windows")]
use win32::clipboard;
#[cfg(target_os = "windows")]
use windows::Turn;

type Contents = Vec<(String, Arc<[u8]>)>;

trait Clipboard: Send + Sync {
    fn formats(&self) -> Vec<String>;
    fn read(&self, format: &str, limit: usize) -> Option<Vec<u8>>;
    fn offer(&self, contents: Contents) -> bool;
    #[cfg(target_os = "linux")]
    fn keep(&self) {}
}

#[derive(Default)]
struct Exchange {
    given: Contents,
    result: Vec<u8>,
}

static EXCHANGE: Mutex<Exchange> = Mutex::new(Exchange { given: Vec::new(), result: Vec::new() });

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn report(formats: &[String], found: extern "C" fn(char_p::Raw)) {
    if let Ok(formats) = char_p::Box::try_from(formats.join("\n")) {
        found(formats.as_ref().into());
    }
}

fn given() -> Contents {
    let given = &mut locked(&EXCHANGE).given;
    if cfg!(target_os = "windows") { given.clone() } else { std::mem::take(given) }
}

fn answer(result: Option<Vec<u8>>) -> i64 {
    let Some(result) = result else { return -1 };
    let size = result.len().try_into().unwrap_or(-1);
    locked(&EXCHANGE).result = result;
    size
}

#[cfg(target_os = "linux")]
pub(super) fn keep() {
    if let Some(clipboard) = clipboard() {
        clipboard.keep();
    }
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_connect(changed: extern "C" fn(char_p::Raw)) -> bool {
    linux::connect(Changes(changed))
}

#[ffi_export]
pub fn loom_pasteboard_formats(found: extern "C" fn(char_p::Raw)) {
    report(&clipboard().map(|clipboard| clipboard.formats()).unwrap_or_default(), found);
}

#[ffi_export]
pub fn loom_pasteboard_add(format: char_p::Ref<'_>, bytes: c_slice::Ref<'_, u8>) {
    locked(&EXCHANGE).given.push((format.to_str().into(), bytes.as_slice().into()));
}

#[ffi_export]
pub fn loom_pasteboard_offer() -> bool {
    let contents = given();
    clipboard().is_some_and(|clipboard| clipboard.offer(contents))
}

#[ffi_export]
pub fn loom_pasteboard_read(format: char_p::Ref<'_>, limit: usize) -> i64 {
    answer(clipboard().and_then(|clipboard| clipboard.read(format.to_str(), limit)))
}

#[cfg(target_os = "linux")]
#[ffi_export]
pub fn loom_pasteboard_png(width: u32, height: u32, bytes: c_slice::Ref<'_, u8>) -> i64 {
    answer(linux::png(width, height, &bytes))
}

#[ffi_export]
pub fn loom_pasteboard_result(mut bytes: c_slice::Mut<'_, u8>) -> bool {
    let result = std::mem::take(&mut locked(&EXCHANGE).result);
    let fits = result.len() == bytes.len();
    if fits {
        bytes.copy_from_slice(&result);
    }
    fits
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_sequence() -> u32 {
    win32::BOARD.sequence()
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_replace(sequence: u32) -> bool {
    win32::BOARD.publish(given(), Some(sequence))
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_pasteboard_turn(cancelled: bool) -> u32 {
    let turn = win32::BOARD.turn(cancelled);
    let mut exchange = locked(&EXCHANGE);
    if turn != Turn::Try {
        exchange.given = Vec::new();
    }
    if turn == Turn::Over {
        exchange.result = Vec::new();
    }
    turn as u32
}
