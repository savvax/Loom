use safer_ffi::prelude::*;

const FILE: &str = "file:";
const PATH_LIMIT: usize = 32768;
const ADDRESS_LIMIT: usize = 9 * PATH_LIMIT;

fn valid_path(path: &str) -> bool {
    if path.encode_utf16().count() >= PATH_LIMIT || path.bytes().any(|byte| byte < 32 || byte == b'/') {
        return false;
    }
    if let Some(share) = path.strip_prefix("\\\\") {
        let parts: Vec<&str> = share.splitn(3, '\\').collect();
        return parts.len() >= 2 && !parts[0].is_empty() && !parts[1].is_empty() && parts[0] != "." && parts[0] != "?";
    }
    has_drive(path.as_bytes()) && path.as_bytes().get(2) == Some(&b'\\')
}

fn has_drive(path: &[u8]) -> bool {
    path.first().is_some_and(|letter| (b'A'..=b'Z').contains(&(letter & 0xdf))) && path.get(1) == Some(&b':')
}

fn has_drive_root(path: &[u8]) -> bool {
    has_drive(path) && matches!(path.get(2), Some(b'/' | b'\\'))
}

fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte != b'%' {
            bytes.push(byte);
            rest = tail;
            continue;
        }
        let digits = std::str::from_utf8(tail.get(..2)?).ok()?;
        if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
        rest = &tail[2..];
    }
    String::from_utf8(bytes).ok()
}

fn bounded(address: &[u8]) -> Option<&str> {
    if address.len() > ADDRESS_LIMIT {
        return None;
    }
    std::str::from_utf8(address).ok()
}

fn file_path(address: &[u8]) -> Option<String> {
    let address = bounded(address)?;
    let scheme = address.get(..FILE.len())?;
    if !scheme.eq_ignore_ascii_case(FILE) || address.contains(['?', '#']) {
        return None;
    }
    let rest = &address[FILE.len()..];
    let (authority, encoded) = match rest.strip_prefix("//") {
        Some(rest) => rest.split_at(rest.find('/').unwrap_or(rest.len())),
        None => ("", rest),
    };
    let lowered = encoded.to_ascii_lowercase();
    if encoded.contains('\\') || lowered.contains("%2f") || lowered.contains("%5c") {
        return None;
    }
    let named = authority.rsplit('@').next().unwrap_or_default();
    let named = match named.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|digit| digit.is_ascii_digit()) => name,
        _ => named,
    };
    let host = decoded(named)?;
    if host.contains(['/', '\\']) {
        return None;
    }
    let path = decoded(encoded)?;
    let local = host.eq_ignore_ascii_case("localhost") && has_drive_root(path.as_bytes().get(1..).unwrap_or_default());
    let path = if !host.is_empty() && !local {
        format!("//{host}{path}")
    } else if path.starts_with('/') && !path.starts_with("//") {
        path[1..].to_owned()
    } else {
        path
    };
    let path = path.replace('/', "\\");
    valid_path(&path).then_some(path)
}

#[ffi_export]
pub fn loom_clipboard_file_path(address: c_slice::Ref<'_, u8>, mut path: c_slice::Mut<'_, u8>) -> usize {
    let Some(found) = file_path(&address).filter(|found| found.len() <= path.len()) else {
        return 0;
    };
    path[..found.len()].copy_from_slice(found.as_bytes());
    found.len()
}

#[cfg(test)]
mod tests {
    use super::{bounded, file_path, loom_clipboard_file_path, valid_path, ADDRESS_LIMIT, PATH_LIMIT};

    #[test]
    fn network_paths_keep_combining_marks_at_component_starts() {
        let cases = [
            (r"\\host\share\two.txt", "host/share/two.txt"),
            ("\\\\host\\\u{0301}share", "host/%CC%81share"),
            ("\\\\host\\\u{0301}share\\\u{0308}e\u{0301}.txt", "host/%CC%81share/%CC%88e%CC%81.txt"),
        ];
        for (path, address) in cases {
            for prefix in ["file://", "file:////"] {
                assert_eq!(file_path(format!("{prefix}{address}").as_bytes()).as_deref(), Some(path));
            }
        }
    }

    #[test]
    fn paths_of_files() {
        for (address, path) in [
            ("file:///D:/my%20%231/%F0%9F%8E%A8.png", r"D:\my #1\🎨.png"),
            ("file:///C:/%CC%81file", "C:\\\u{0301}file"),
            ("file://localhost/C:/photo.jpg", r"C:\photo.jpg"),
            ("file://LOCALHOST/D:/dir/a%20b.txt", r"D:\dir\a b.txt"),
            ("file://localhost/share/two.txt", r"\\localhost\share\two.txt"),
        ] {
            assert_eq!(file_path(address.as_bytes()).as_deref(), Some(path));
        }
        for address in [
            "https://example.org",
            "file:///relative",
            "file:///C:/a%2Fb",
            "file:///C:/a%5Cb",
            "file:///C:/a?b",
            "file:////host",
            "file:////%3F/share/file",
        ] {
            assert_eq!(file_path(address.as_bytes()), None, "{address}");
        }
    }

    #[test]
    fn addresses_that_are_not_plain_files_are_refused() {
        for address in [
            "",
            "file",
            "file:///C:/a#b",
            "file:///C:/a%2fb",
            "file:///C:/a%5cb",
            "file:///C:/a%",
            "file:///C:/a%4",
            "file:///C:/a%zz",
            "file:///C:/a%FF",
            "file:///C:/a%00b",
            "file:///C:/a%0Ab",
            "file://%FFhost/share/a",
            "file://%5Chost/share/a",
            "file://host%5Cdir/share/a",
            "file://host%2fdir/share/a",
            r"file://host\dir/share/a",
            r"file:///C:\a",
            "file://./share/a",
            "file://host/",
            "file://host//a",
            "file:///C:",
            "file:///1:/a",
        ] {
            assert_eq!(file_path(address.as_bytes()), None, "{address}");
        }
        assert_eq!(file_path(b"file:///C:/a\xff"), None);
        for address in ["file://user@host/share/a", "file://user:word@host/share/a", "file://host:80/share/a", "file://%68ost/share/a"] {
            assert_eq!(file_path(address.as_bytes()).as_deref(), Some(r"\\host\share\a"), "{address}");
        }
        assert_eq!(file_path(b"file://[::1]/share/a").as_deref(), Some(r"\\[::1]\share\a"));
        assert_eq!(file_path(b"FILE:/c:/a").as_deref(), Some(r"c:\a"));
        assert_eq!(file_path(b"file:C:/a/").as_deref(), Some(r"C:\a\"));
        assert_eq!(file_path(b"file://localhost/C:").as_deref(), Some(r"\\localhost\C:"));
    }

    #[test]
    fn a_path_is_shorter_than_the_longest_windows_path() {
        let longest = format!(r"C:\{}", "a".repeat(PATH_LIMIT - 4));
        assert!(valid_path(&longest));
        assert!(!valid_path(&format!("{longest}a")));
        let wide = format!(r"C:\{}", "😀".repeat((PATH_LIMIT - 2) / 2));
        assert!(!valid_path(&wide));
        assert!(valid_path(&wide[..wide.len() - 4]));
        assert_eq!(file_path(format!("file:///C:/{}", "a".repeat(PATH_LIMIT - 4)).as_bytes()), Some(longest));
        assert_eq!(file_path(format!("file:///C:/{}", "a".repeat(PATH_LIMIT - 3)).as_bytes()), None);
    }

    #[test]
    fn an_address_over_the_limit_is_refused_and_the_longest_path_is_under_it() {
        let prefix = "file://localhost/C:/";
        let longest = format!("{prefix}{}", "%E2%82%AC".repeat(PATH_LIMIT - 4));
        assert!(longest.len() < ADDRESS_LIMIT);
        assert_eq!(file_path(longest.as_bytes()), Some(format!(r"C:\{}", "€".repeat(PATH_LIMIT - 4))));
        assert_eq!(file_path(format!("{longest}%E2%82%AC").as_bytes()), None);
        let padded = format!("{prefix}{}", "a".repeat(ADDRESS_LIMIT - prefix.len()));
        assert_eq!(bounded(padded.as_bytes()), Some(padded.as_str()));
        assert_eq!(bounded(format!("{padded}a").as_bytes()), None);
        assert_eq!(file_path(format!("{padded}a").as_bytes()), None);
    }

    #[test]
    fn a_path_is_written_only_into_a_buffer_that_holds_it() {
        let address = "file://host/share/%CC%81.txt";
        let path = "\\\\host\\share\\\u{0301}.txt";
        let mut small = vec![7; path.len() - 1];
        assert_eq!(loom_clipboard_file_path(address.as_bytes().into(), (&mut small[..]).into()), 0);
        assert_eq!(small, vec![7; path.len() - 1]);
        let mut large = vec![7; path.len() + 2];
        assert_eq!(loom_clipboard_file_path(address.as_bytes().into(), (&mut large[..]).into()), path.len());
        assert_eq!(large, [path.as_bytes(), &[7, 7]].concat());
        assert_eq!(loom_clipboard_file_path(b"file:///relative"[..].into(), (&mut large[..]).into()), 0);
    }
}
