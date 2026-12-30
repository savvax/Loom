use safer_ffi::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::iter::Peekable;
use std::str::Chars;

const LEDGER_LIMIT: usize = 1 << 20;
const NAME_COUNT_LIMIT: usize = 4096;
const NAME_SIZE_LIMIT: usize = 1024;

const SERVICES: u32 = 0;
const ACCOUNTS: u32 = 1;
const READ: u32 = 2;
const ADD: u32 = 3;
const REPLACE: u32 = 4;
const REMOVE: u32 = 5;

const DONE: u32 = 0;
const FAILED: u32 = 1;
const REFUSED: u32 = 2;
const OWN: u32 = 10;
const EARLIER: u32 = 20;
const LEDGER_READ: u32 = 30;
const LEDGER_WRITE: u32 = 31;

const ANSWERED: u32 = 0;
const ABSENT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Failed,
    Refused,
    Ask,
}

type Parts = Vec<Vec<u8>>;
type Reply = Result<Option<Parts>, Stop>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    service: String,
    account: String,
}

struct Reader<'a> {
    text: Peekable<Chars<'a>>,
}

impl Reader<'_> {
    fn eat(&mut self, expected: char) -> bool {
        while self.text.next_if(|next| matches!(next, ' ' | '\n' | '\r' | '\t')).is_some() {}
        self.text.next_if_eq(&expected).is_some()
    }

    fn hex(&mut self) -> Option<u32> {
        let mut value = 0;
        for _ in 0..4 {
            value = value * 16 + self.text.next()?.to_digit(16)?;
        }
        Some(value)
    }

    fn escape(&mut self) -> Option<char> {
        match self.text.next()? {
            'n' => Some('\n'),
            't' => Some('\t'),
            'r' => Some('\r'),
            'b' => Some('\u{8}'),
            'f' => Some('\u{c}'),
            'u' => self.scalar(),
            other => Some(other).filter(|other| matches!(other, '"' | '\\' | '/')),
        }
    }

    fn scalar(&mut self) -> Option<char> {
        let first = self.hex()?;
        if !(0xD800..0xDC00).contains(&first) {
            return char::from_u32(first);
        }
        if self.text.next()? != '\\' || self.text.next()? != 'u' {
            return None;
        }
        let second = self.hex()?;
        if !(0xDC00..0xE000).contains(&second) {
            return None;
        }
        char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat('"') {
            return None;
        }
        let mut value = String::new();
        loop {
            match self.text.next()? {
                '"' => return Some(value),
                '\\' => value.push(self.escape()?),
                next => value.push(Some(next).filter(|next| *next >= ' ')?),
            }
            if value.len() > NAME_SIZE_LIMIT {
                return None;
            }
        }
    }

    fn name(&mut self) -> Option<Name> {
        if !self.eat('{') {
            return None;
        }
        let mut service = None;
        let mut account = None;
        loop {
            let key = self.string()?;
            if !self.eat(':') {
                return None;
            }
            let value = self.string()?;
            match key.as_str() {
                "service" if service.is_none() => service = Some(value),
                "account" if account.is_none() => account = Some(value),
                "service" | "account" => return None,
                _ => {}
            }
            if self.eat('}') {
                return Some(Name { service: service?, account: account? });
            }
            if !self.eat(',') {
                return None;
            }
        }
    }
}

fn parse(bytes: &[u8]) -> Option<BTreeSet<Name>> {
    if bytes.len() > LEDGER_LIMIT {
        return None;
    }
    let mut reader = Reader { text: std::str::from_utf8(bytes).ok()?.chars().peekable() };
    let mut names = BTreeSet::new();
    if !reader.eat('[') {
        return None;
    }
    let mut open = !reader.eat(']');
    let mut count = 0;
    while open {
        count += 1;
        if count > NAME_COUNT_LIMIT {
            return None;
        }
        names.insert(reader.name()?);
        open = !reader.eat(']');
        if open && !reader.eat(',') {
            return None;
        }
    }
    reader.text.all(|next| matches!(next, ' ' | '\n' | '\r' | '\t')).then_some(names)
}

fn quoted(value: &str, text: &mut String) {
    text.push('"');
    for next in value.chars() {
        match next {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            next if next < ' ' => text.push_str(&format!("\\u{:04x}", next as u32)),
            next => text.push(next),
        }
    }
    text.push('"');
}

fn encode(names: &BTreeSet<Name>) -> Option<Vec<u8>> {
    let mut text = String::from("[");
    for (index, name) in names.iter().enumerate() {
        if name.service.len() > NAME_SIZE_LIMIT || name.account.len() > NAME_SIZE_LIMIT {
            return None;
        }
        text.push_str(if index == 0 { "{\"account\":" } else { ",{\"account\":" });
        quoted(&name.account, &mut text);
        text.push_str(",\"service\":");
        quoted(&name.service, &mut text);
        text.push('}');
    }
    text.push(']');
    Some(text.into_bytes()).filter(|bytes| names.len() <= NAME_COUNT_LIMIT && bytes.len() <= LEDGER_LIMIT)
}

struct Rule<'a> {
    replies: &'a [Reply],
    next: usize,
    request: u32,
    asked: Parts,
    taken: Option<BTreeSet<Name>>,
}

fn texts(parts: Option<Parts>) -> Result<Vec<String>, Stop> {
    parts.ok_or(Stop::Failed)?.into_iter().map(|part| String::from_utf8(part).map_err(|_| Stop::Failed)).collect()
}

fn ledger(stop: Stop) -> Stop {
    if stop == Stop::Ask {
        Stop::Ask
    } else {
        Stop::Failed
    }
}

impl Rule<'_> {
    fn ask(&mut self, request: u32, arguments: &[&[u8]]) -> Reply {
        if let Some(reply) = self.replies.get(self.next) {
            self.next += 1;
            return reply.clone();
        }
        self.request = request;
        self.asked = arguments.iter().map(|argument| argument.to_vec()).collect();
        Err(Stop::Ask)
    }

    fn taken(&mut self) -> Result<BTreeSet<Name>, Stop> {
        if let Some(names) = &self.taken {
            return Ok(names.clone());
        }
        let names = match self.ask(LEDGER_READ, &[]).map_err(ledger)? {
            Some(parts) if parts.len() == 1 => parse(&parts[0]).ok_or(Stop::Failed)?,
            Some(_) => return Err(Stop::Failed),
            None => BTreeSet::new(),
        };
        self.taken = Some(names.clone());
        Ok(names)
    }

    fn take(&mut self, name: Name) -> Result<(), Stop> {
        let mut names = self.taken()?;
        if !names.insert(name) {
            return Ok(());
        }
        let bytes = encode(&names).ok_or(Stop::Failed)?;
        self.ask(LEDGER_WRITE, &[&bytes]).map_err(ledger)?.ok_or(Stop::Failed)?;
        self.taken = Some(names);
        Ok(())
    }

    fn left(&mut self, service: &str) -> Result<Vec<String>, Stop> {
        let names = self.taken()?;
        let accounts = texts(self.ask(EARLIER + ACCOUNTS, &[service.as_bytes()])?)?;
        Ok(accounts.into_iter().filter(|account| !names.contains(&Name { service: service.to_owned(), account: account.clone() })).collect())
    }

    fn services(&mut self, prefix: &str) -> Result<BTreeSet<String>, Stop> {
        let mut found = BTreeSet::new();
        for service in texts(self.ask(EARLIER + SERVICES, &[prefix.as_bytes()])?)? {
            if !self.left(&service)?.is_empty() {
                found.insert(service);
            }
        }
        found.extend(texts(self.ask(OWN + SERVICES, &[prefix.as_bytes()])?)?);
        Ok(found)
    }

    fn accounts(&mut self, service: &str) -> Result<BTreeSet<String>, Stop> {
        let mut found: BTreeSet<String> = texts(self.ask(OWN + ACCOUNTS, &[service.as_bytes()])?)?.into_iter().collect();
        found.extend(self.left(service)?);
        Ok(found)
    }

    fn secret(&mut self, store: u32, names: &[&[u8]]) -> Result<Option<Vec<u8>>, Stop> {
        match self.ask(store + READ, names)? {
            Some(mut parts) if parts.len() == 1 => Ok(parts.pop()),
            Some(_) => Err(Stop::Failed),
            None => Ok(None),
        }
    }

    fn read(&mut self, service: &str, account: &str) -> Result<Option<Vec<u8>>, Stop> {
        let names = [service.as_bytes(), account.as_bytes()];
        if let Some(secret) = self.secret(OWN, &names)? {
            return Ok(Some(secret));
        }
        let name = Name { service: service.to_owned(), account: account.to_owned() };
        if self.taken()?.contains(&name) {
            return Ok(None);
        }
        let Some(secret) = self.secret(EARLIER, &names)? else {
            return Ok(None);
        };
        match self.ask(OWN + ADD, &[&secret, names[0], names[1]]) {
            Ok(Some(_)) => {
                if let Err(Stop::Ask) = self.take(name) {
                    return Err(Stop::Ask);
                }
            }
            Err(Stop::Refused) => return Ok(self.secret(OWN, &names)?.or(Some(secret))),
            Err(stop) => return Err(stop),
            Ok(None) => return Err(Stop::Failed),
        }
        Ok(Some(secret))
    }

    fn remove(&mut self, service: &str, account: &str) -> Result<(), Stop> {
        if self.left(service)?.iter().any(|left| left == account) {
            self.take(Name { service: service.to_owned(), account: account.to_owned() })?;
        }
        self.ask(OWN + REMOVE, &[service.as_bytes(), account.as_bytes()])?;
        Ok(())
    }

    fn run(&mut self, operation: u32, arguments: &[Vec<u8>]) -> Result<Parts, Stop> {
        let text = |index: usize| arguments.get(index).and_then(|bytes| std::str::from_utf8(bytes).ok()).ok_or(Stop::Failed);
        let listed = |names: BTreeSet<String>| names.into_iter().map(String::into_bytes).collect();
        match operation {
            SERVICES if arguments.len() == 1 => self.services(text(0)?).map(listed),
            ACCOUNTS if arguments.len() == 1 => self.accounts(text(0)?).map(listed),
            READ if arguments.len() == 2 => Ok(self.read(text(0)?, text(1)?)?.into_iter().collect()),
            ADD | REPLACE if arguments.len() == 3 => {
                let changed = self.ask(OWN + operation, &[&arguments[0], text(1)?.as_bytes(), text(2)?.as_bytes()])?;
                Ok(changed.into_iter().map(|_| Vec::new()).collect())
            }
            REMOVE if arguments.len() == 2 => self.remove(text(0)?, text(1)?).map(|_| Vec::new()),
            _ => Err(Stop::Failed),
        }
    }
}

#[derive(Default)]
struct Session {
    operation: u32,
    started: bool,
    arguments: Parts,
    given: Parts,
    replies: Vec<Reply>,
    output: Parts,
}

impl Session {
    fn step(&mut self, status: u32) -> u32 {
        let given = std::mem::take(&mut self.given);
        if !self.started {
            self.arguments = given;
        } else if status == ANSWERED {
            self.replies.push(Ok(Some(given)));
        } else if status == ABSENT {
            self.replies.push(Ok(None));
        } else {
            self.replies.push(Err(Stop::Refused));
        }
        self.started = true;
        let mut rule = Rule { replies: &self.replies, next: 0, request: DONE, asked: Vec::new(), taken: None };
        let result = rule.run(self.operation, &self.arguments);
        let request = rule.request;
        self.output = rule.asked;
        match result {
            Ok(parts) => {
                self.output = parts;
                DONE
            }
            Err(Stop::Ask) => request,
            Err(Stop::Refused) => REFUSED,
            Err(Stop::Failed) => FAILED,
        }
    }
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
}

#[ffi_export]
pub fn loom_inherited_begin(operation: u32) {
    SESSION.with(|session| *session.borrow_mut() = Session { operation, ..Session::default() });
}

#[ffi_export]
pub fn loom_inherited_argument(bytes: c_slice::Ref<'_, u8>) {
    SESSION.with(|session| session.borrow_mut().given.push(bytes.to_vec()));
}

#[ffi_export]
pub fn loom_inherited_step(status: u32) -> u32 {
    SESSION.with(|session| session.borrow_mut().step(status))
}

#[ffi_export]
pub fn loom_inherited_count() -> usize {
    SESSION.with(|session| session.borrow().output.len())
}

#[ffi_export]
pub fn loom_inherited_size(index: usize) -> usize {
    SESSION.with(|session| session.borrow().output.get(index).map_or(0, Vec::len))
}

#[ffi_export]
pub fn loom_inherited_read(index: usize, mut bytes: c_slice::Mut<'_, u8>) -> bool {
    SESSION.with(|session| {
        let session = session.borrow();
        let part = session.output.get(index).filter(|part| part.len() == bytes.len());
        if let Some(part) = part {
            bytes.copy_from_slice(part);
        }
        part.is_some()
    })
}

#[ffi_export]
pub fn loom_inherited_finish() {
    SESSION.with(|session| *session.borrow_mut() = Session::default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Stores {
        own: BTreeMap<(Vec<u8>, Vec<u8>), Vec<u8>>,
        earlier: BTreeMap<(Vec<u8>, Vec<u8>), Vec<u8>>,
        ledger: Option<Vec<u8>>,
        fails_to_write: bool,
        refused: Option<u32>,
        concurrent_add: Option<Vec<u8>>,
        asked: Vec<u32>,
    }

    impl Stores {
        fn answer(&mut self, request: u32, parts: Parts) -> Result<Option<Parts>, ()> {
            self.asked.push(request);
            if self.refused == Some(request) {
                return Err(());
            }
            if request == LEDGER_READ {
                return Ok(self.ledger.clone().map(|ledger| vec![ledger]));
            }
            if request == LEDGER_WRITE {
                self.ledger = parts.into_iter().next();
                return Ok(Some(Vec::new()));
            }
            let fails = self.fails_to_write && request == OWN + ADD;
            let store = if request < EARLIER { &mut self.own } else { &mut self.earlier };
            let pair = |first: usize| (parts[first].clone(), parts[first + 1].clone());
            match request % 10 {
                SERVICES => {
                    let services: BTreeSet<Vec<u8>> = store.keys().map(|key| key.0.clone()).filter(|service| service.starts_with(&parts[0])).collect();
                    Ok(Some(services.into_iter().collect()))
                }
                ACCOUNTS => Ok(Some(store.keys().filter(|key| key.0 == parts[0]).map(|key| key.1.clone()).collect())),
                READ => Ok(store.get(&pair(0)).map(|secret| vec![secret.clone()])),
                ADD if self.concurrent_add.is_some() => {
                    store.insert(pair(1), self.concurrent_add.take().unwrap());
                    Err(())
                }
                ADD if fails => Err(()),
                ADD => {
                    store.insert(pair(1), parts[0].clone());
                    Ok(Some(Vec::new()))
                }
                REPLACE => Ok(store.get_mut(&pair(1)).map(|secret| {
                    *secret = parts[0].clone();
                    Vec::new()
                })),
                _ => {
                    store.remove(&pair(0));
                    Ok(Some(Vec::new()))
                }
            }
        }

        fn call(&mut self, operation: u32, arguments: &[&[u8]]) -> Result<Parts, u32> {
            loom_inherited_begin(operation);
            for argument in arguments {
                loom_inherited_argument((*argument).into());
            }
            let mut status = ANSWERED;
            loop {
                let request = loom_inherited_step(status);
                let mut parts = Vec::new();
                for index in 0..loom_inherited_count() {
                    let mut part = vec![0; loom_inherited_size(index)];
                    assert!(loom_inherited_read(index, part.as_mut_slice().into()));
                    parts.push(part);
                }
                if request == DONE {
                    loom_inherited_finish();
                    return Ok(parts);
                }
                if request == FAILED || request == REFUSED {
                    loom_inherited_finish();
                    return Err(request);
                }
                status = ANSWERED;
                match self.answer(request, parts) {
                    Ok(Some(answer)) => answer.iter().for_each(|part| loom_inherited_argument(part.as_slice().into())),
                    Ok(None) => status = ABSENT,
                    Err(()) => status = 2,
                }
            }
        }

        fn read(&mut self, service: &str, account: &str) -> Option<Vec<u8>> {
            self.call(READ, &[service.as_bytes(), account.as_bytes()]).unwrap().into_iter().next()
        }

        fn remove(&mut self, service: &str, account: &str) -> Result<Parts, u32> {
            self.call(REMOVE, &[service.as_bytes(), account.as_bytes()])
        }

        fn listed(&mut self, operation: u32, name: &str) -> Vec<String> {
            self.call(operation, &[name.as_bytes()]).unwrap().into_iter().map(|part| String::from_utf8(part).unwrap()).collect()
        }
    }

    fn key(service: &str, account: &str) -> (Vec<u8>, Vec<u8>) {
        (service.as_bytes().to_vec(), account.as_bytes().to_vec())
    }

    fn name(service: &str, account: &str) -> Name {
        Name { service: service.to_owned(), account: account.to_owned() }
    }

    #[test]
    fn a_secret_of_the_earlier_id_is_found_and_copied_and_stays_there() {
        let mut stores = Stores::default();
        stores.earlier.insert(key("databases", "main"), vec![1, 2, 3]);
        assert_eq!(stores.read("databases", "main"), Some(vec![1, 2, 3]));
        assert_eq!(stores.own.get(&key("databases", "main")), Some(&vec![1, 2, 3]));
        assert_eq!(stores.earlier.get(&key("databases", "main")), Some(&vec![1, 2, 3]));
    }

    #[test]
    fn a_secret_that_was_removed_does_not_come_back() {
        let mut stores = Stores::default();
        stores.earlier.insert(key("s", "a"), vec![1]);
        stores.earlier.insert(key("s", "b"), vec![2]);
        assert_eq!(stores.read("s", "a"), Some(vec![1]));
        assert_eq!(stores.remove("s", "a"), Ok(Vec::new()));
        stores.asked.clear();
        assert_eq!(stores.read("s", "a"), None);
        assert_eq!(stores.asked, [OWN + READ, LEDGER_READ]);
        assert_eq!(stores.listed(ACCOUNTS, "s"), ["b"]);
        assert_eq!(stores.read("s", "b"), Some(vec![2]));
        let mut restarted = Stores { own: stores.own.clone(), earlier: stores.earlier.clone(), ledger: stores.ledger.clone(), ..Stores::default() };
        assert_eq!(restarted.listed(ACCOUNTS, "s"), ["b"]);
        assert_eq!(stores.earlier.get(&key("s", "a")), Some(&vec![1]));
    }

    #[test]
    fn a_secret_that_was_never_read_is_gone_when_it_is_removed() {
        let mut stores = Stores::default();
        stores.earlier.insert(key("s", "a"), vec![1]);
        stores.earlier.insert(key("t", "a"), vec![2]);
        assert_eq!(stores.listed(SERVICES, ""), ["s", "t"]);
        assert_eq!(stores.remove("s", "a"), Ok(Vec::new()));
        assert_eq!(stores.read("s", "a"), None);
        assert_eq!(stores.listed(SERVICES, ""), ["t"]);
        assert_eq!(stores.read("t", "a"), Some(vec![2]));
    }

    #[test]
    fn the_own_secret_wins_and_a_change_stays_in_the_own_folder() {
        let mut stores = Stores::default();
        stores.earlier.insert(key("s", "a"), vec![1]);
        stores.own.insert(key("s", "a"), vec![2]);
        assert_eq!(stores.read("s", "a"), Some(vec![2]));
        assert_eq!(stores.call(REPLACE, &[&[3], b"s", b"a"]), Ok(vec![Vec::new()]));
        assert_eq!(stores.earlier.get(&key("s", "a")), Some(&vec![1]));
        assert_eq!(stores.own.get(&key("s", "a")), Some(&vec![3]));
        assert_eq!(stores.call(REPLACE, &[&[4], b"s", b"missing"]), Ok(Vec::new()));
        assert_eq!(stores.call(ADD, &[&[5], b"s", b"new"]), Ok(vec![Vec::new()]));
        assert_eq!(stores.own.get(&key("s", "new")), Some(&vec![5]));
    }

    #[test]
    fn a_secret_that_nobody_has_is_nil_and_a_failing_copy_still_answers_and_is_tried_again() {
        let mut stores = Stores::default();
        assert_eq!(stores.read("s", "a"), None);
        stores.earlier.insert(key("s", "a"), vec![9]);
        stores.fails_to_write = true;
        assert_eq!(stores.read("s", "a"), Some(vec![9]));
        assert_eq!(stores.listed(ACCOUNTS, "s"), ["a"]);
        assert_eq!(stores.call(ADD, &[&[7], b"s", b"other"]), Err(REFUSED));
        stores.fails_to_write = false;
        assert_eq!(stores.read("s", "a"), Some(vec![9]));
        assert_eq!(stores.own.get(&key("s", "a")), Some(&vec![9]));
    }

    #[test]
    fn the_list_of_taken_names_is_read_as_json_and_written_back() {
        let written = br#" [ {"service":"s\n\"\u00e9\ud83c\udf0d","account":"a\/b","more":"x"} , {"account":"b","service":"s"} ] "#;
        let names = parse(written).unwrap();
        assert_eq!(names, BTreeSet::from([name("s\n\"é🌍", "a/b"), name("s", "b")]));
        assert_eq!(parse(&encode(&names).unwrap()), Some(names));
        assert_eq!(encode(&BTreeSet::from([name("s\u{1}", "a\\")])).unwrap(), br#"[{"account":"a\\","service":"s\u0001"}]"#);
        assert_eq!(parse(b"[]"), Some(BTreeSet::new()));
        for broken in ["", "[", "{}", "[{}]", r#"[{"service":"s"}]"#, r#"[{"service":"s","account":1}]"#, r#"[{"service":"s","account":"a"}]x"#, r#"[{"service":"s","account":"\ud83c"}]"#, r#"[{"service":"s","account":"a"},]"#] {
            assert_eq!(parse(broken.as_bytes()), None, "{broken}");
        }
        assert_eq!(parse(&[b'[', 0xff, b']']), None);
    }

    #[test]
    fn a_list_of_taken_names_that_cannot_be_read_fails_the_call() {
        let mut stores = Stores { ledger: Some(b"not json".to_vec()), ..Stores::default() };
        stores.earlier.insert(key("s", "a"), vec![1]);
        assert_eq!(stores.call(READ, &[b"s", b"a"]), Err(FAILED));
        assert_eq!(stores.call(ACCOUNTS, &[b"s"]), Err(FAILED));
        assert_eq!(stores.remove("s", "a"), Err(FAILED));
        assert_eq!(stores.call(READ, &[b"s", &[0xff]]), Err(FAILED));
        assert_eq!(stores.call(9, &[b"s"]), Err(FAILED));
    }

    #[test]
    fn a_list_of_taken_names_over_the_length_limit_is_refused() {
        let entry = r#"{"service":"s","account":"a"}"#;
        let padded = |length: usize| format!("[{entry}{}]", " ".repeat(length - entry.len() - 2)).into_bytes();
        assert_eq!(parse(&padded(LEDGER_LIMIT)), Some(BTreeSet::from([name("s", "a")])));
        assert_eq!(parse(&padded(LEDGER_LIMIT + 1)), None);
    }

    #[test]
    fn a_list_of_taken_names_over_the_count_limit_is_refused() {
        let numbered = |count: usize| (0..count).map(|index| name("s", &index.to_string())).collect::<BTreeSet<Name>>();
        let full = encode(&numbered(NAME_COUNT_LIMIT)).unwrap();
        assert_eq!(parse(&full).map(|names| names.len()), Some(NAME_COUNT_LIMIT));
        assert_eq!(encode(&numbered(NAME_COUNT_LIMIT + 1)), None);
        let over = String::from_utf8(full.clone()).unwrap().replacen('[', r#"[{"account":"x","service":"s"},"#, 1);
        assert_eq!(parse(over.as_bytes()), None);
        let mut stores = Stores { ledger: Some(full.clone()), ..Stores::default() };
        stores.earlier.insert(key("s", "x"), vec![1]);
        assert_eq!(stores.remove("s", "x"), Err(FAILED));
        assert_eq!(stores.read("s", "x"), Some(vec![1]));
        assert_eq!(stores.ledger, Some(full));
    }

    #[test]
    fn a_name_over_the_size_limit_is_refused() {
        let ledger = |size: usize| format!(r#"[{{"service":"s","account":"{}"}}]"#, "a".repeat(size)).into_bytes();
        assert_eq!(parse(&ledger(NAME_SIZE_LIMIT)), Some(BTreeSet::from([name("s", &"a".repeat(NAME_SIZE_LIMIT))])));
        assert_eq!(parse(&ledger(NAME_SIZE_LIMIT + 1)), None);
        assert_eq!(encode(&BTreeSet::from([name(&"s".repeat(NAME_SIZE_LIMIT + 1), "a")])), None);
        let long = "a".repeat(NAME_SIZE_LIMIT + 1);
        let mut stores = Stores::default();
        stores.earlier.insert(key("s", &long), vec![1]);
        assert_eq!(stores.remove("s", &long), Err(FAILED));
        assert_eq!(stores.ledger, None);
    }

    #[test]
    fn a_newer_own_value_wins_even_when_it_arrives_during_the_copy() {
        let mut stores = Stores { concurrent_add: Some(vec![2]), ..Stores::default() };
        stores.earlier.insert(key("s", "a"), vec![1]);
        assert_eq!(stores.read("s", "a"), Some(vec![2]));
        assert_eq!(stores.asked, [OWN + READ, LEDGER_READ, EARLIER + READ, OWN + ADD, OWN + READ]);
        assert!(stores.ledger.is_none());
        assert_eq!(stores.earlier[&key("s", "a")], [1]);
    }

    #[test]
    fn failure_is_neither_absence_nor_permission_to_erase() {
        let mut stores = Stores::default();
        stores.earlier.insert(key("s", "a"), vec![1]);
        stores.own.insert(key("s", "a"), Vec::new());
        stores.refused = Some(OWN + READ);
        assert_eq!(stores.call(READ, &[b"s", b"a"]), Err(REFUSED));
        assert_eq!(stores.asked, [OWN + READ]);
        for failed in [LEDGER_READ, LEDGER_WRITE, EARLIER + ACCOUNTS] {
            stores.refused = Some(failed);
            stores.asked.clear();
            assert!(stores.remove("s", "a").is_err());
            assert!(!stores.asked.contains(&(OWN + REMOVE)));
            assert_eq!(stores.read("s", "a"), Some(Vec::new()));
            assert!(stores.ledger.is_none());
        }
        stores.refused = Some(OWN + REMOVE);
        assert_eq!(stores.remove("s", "a"), Err(REFUSED));
        assert_eq!(stores.read("s", "a"), Some(Vec::new()));
        stores.refused = None;
        stores.remove("s", "a").unwrap();
        assert_eq!(stores.read("s", "a"), None);
        assert_eq!(stores.earlier[&key("s", "a")], [1]);
    }

    #[test]
    fn ambiguous_or_unreadable_names_never_allow_an_earlier_read() {
        for ledger in [
            None,
            Some(br#"[{"service":"s","account":"a","acc\u006funt":"b"}]"#.to_vec()),
            Some(br#"[{"service":"s","account":"a","service":"t"}]"#.to_vec()),
            Some(br#"[{"service":"s","account":"a"},"#.to_vec()),
        ] {
            let refused = ledger.is_none().then_some(LEDGER_READ);
            let mut stores = Stores { ledger, refused, ..Stores::default() };
            stores.earlier.insert(key("s", "a"), vec![1]);
            assert_eq!(stores.call(READ, &[b"s", b"a"]), Err(FAILED));
            assert_eq!(stores.asked, [OWN + READ, LEDGER_READ]);
            assert_eq!(stores.call(SERVICES, &[b""]), Err(FAILED));
            assert_eq!(stores.call(ACCOUNTS, &[b"s"]), Err(FAILED));
            assert_eq!(stores.remove("s", "a"), Err(FAILED));
            assert!(stores.own.is_empty());
            assert!(!stores.asked.contains(&LEDGER_WRITE));
        }
    }

    #[test]
    fn names_and_values_are_never_interchanged() {
        let mut stores = Stores::default();
        assert_eq!(stores.call(ADD, &[b"private", &[0xff], b"a"]), Err(FAILED));
        assert_eq!(stores.call(REPLACE, &[b"private", b"s", &[0xff]]), Err(FAILED));
        assert_eq!(stores.call(READ, &[b"private", b"s", b"a"]), Err(FAILED));
        assert!(stores.asked.is_empty());
        let pair = key("s\0é", "🐤");
        stores.earlier.insert(pair.clone(), vec![0, 0xff, 7]);
        stores.refused = Some(LEDGER_WRITE);
        assert_eq!(stores.read("s\0é", "🐤"), Some(vec![0, 0xff, 7]));
        assert!(stores.ledger.is_none());
        assert!(stores.remove("s\0é", "🐤").is_err());
        assert_eq!(stores.own[&pair], stores.earlier[&pair]);
        stores.refused = None;
        stores.remove("s\0é", "🐤").unwrap();
        assert_eq!(parse(stores.ledger.as_ref().unwrap()), Some(BTreeSet::from([name("s\0é", "🐤")])));
        assert_eq!(stores.read("s\0é", "🐤"), None);
    }
}
