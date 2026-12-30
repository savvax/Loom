use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    time::Instant,
};

use loom_spelling::Dictionary;

fn dictionary(affixes: &str, words: &str) -> Dictionary {
    Dictionary::read(affixes.as_bytes(), words.as_bytes()).expect("valid dictionary")
}

fn english() -> Dictionary {
    dictionary(
        "SET UTF-8\n\
         TRY esianrtolcdugmphbyfvkwz'\n\
         NOSUGGEST !\n\
         KEEPCASE K\n\
         FORBIDDENWORD F\n\
         ICONV 1\n\
         ICONV ’ '\n\
         REP 3\n\
         REP f ph\n\
         REP ^alot$ a_lot\n\
         REP shun$ tion\n\
         KEY qwertyuiop|asdfghjkl|zxcvbnm\n\
         MAP 1\n\
         MAP aá\n\
         \n\
         PFX U Y 1\n\
         PFX U 0 un .\n\
         \n\
         SFX S Y 4\n\
         SFX S y ies [^aeiou]y\n\
         SFX S 0 s [aeiou]y\n\
         SFX S 0 es [sxzh]\n\
         SFX S 0 s [^sxzhy]\n\
         \n\
         SFX D Y 3\n\
         SFX D 0 d e\n\
         SFX D y ied [^aeiou]y\n\
         SFX D 0 ed [^ey]\n\
         \n\
         SFX M N 1\n\
         SFX M 0 's .\n",
        "17\n\
         a\n\
         lot\n\
         hello\n\
         world/SM\n\
         station/SM\n\
         phone/SDM\n\
         tie/USD\n\
         party/SM\n\
         box/SD\n\
         London/M\n\
         NASA/M\n\
         OpenOffice/M\n\
         kPa/K\n\
         damn/!\n\
         undoubted/F\n\
         doubt/USD\n\
         café\n",
    )
}

fn russian() -> Dictionary {
    dictionary(
        "SET UTF-8\n\
         TRY оаитенрсвйлпкьыяудмзшбчгщюжцёхфэъ\n\
         \n\
         SFX A Y 5\n\
         SFX A а ы а\n\
         SFX A а е а\n\
         SFX A а у а\n\
         SFX A а ой а\n\
         SFX A а 0 [^к]а\n\
         \n\
         SFX V Y 4\n\
         SFX V ть л [аеиоуыюя]ть\n\
         SFX V ть ла [аеиоуыюя]ть\n\
         SFX V ть ю [ая]ть\n\
         SFX V ть ет [ая]ть\n",
        "10\n\
         машина/A\n\
         лампа/A\n\
         Москва/A\n\
         делать/V\n\
         гулять/V\n\
         привет\n\
         кто\n\
         то\n\
         либо\n\
         по-русски\n",
    )
}

fn check(dict: &Dictionary, right: &str, wrong: &str) {
    for word in right.split(' ').filter(|word| !word.is_empty()) {
        assert!(dict.accepts(word), "expected right: {word}");
    }
    for word in wrong.split(' ').filter(|word| !word.is_empty()) {
        assert!(!dict.accepts(word), "expected wrong: {word}");
    }
}

struct Dice {
    state: u64,
}

impl Dice {
    fn new(state: u64) -> Self {
        Self { state }
    }

    fn next(&mut self) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state
    }

    fn number(&mut self, start: usize, end: usize) -> usize {
        start + (self.next() as usize % (end - start))
    }

    fn bool(&mut self) -> bool {
        self.next() & 1 != 0
    }

    fn word(&mut self, letters: &[char], min_len: usize, max_len: usize) -> String {
        let len = self.number(min_len, max_len);
        (0..len)
            .map(|_| letters[self.number(0, letters.len())])
            .collect()
    }
}

#[test]
fn english_forms_follow_the_affix_rules() {
    check(
        &english(),
        "world worlds world's parties boxes boxed phoned untie untied unties doubted",
        "worldes partys boxs tieed unworld unphoned worlds's teh",
    );
}

#[test]
fn russian_forms() {
    check(
        &russian(),
        "машина машины машине машину машиной машин делал делала делаю гуляет привет Привет МАШИНЫ Москве",
        "машинв приветы делати москве гулят мошина",
    );
}

#[test]
fn letter_case() {
    check(
        &english(),
        "Hello HELLO London LONDON LONDON'S NASA NASA's OpenOffice OPENOFFICE kPa",
        "hELLO heLLo london nasa Nasa openoffice Openoffice KPA Kpa",
    );
}

#[test]
fn forbidden_word_beats_the_forms_of_another() {
    check(&english(), "doubted", "undoubted Undoubted UNDOUBTED");
}

#[test]
fn numbers_dots_and_hyphens() {
    check(
        &english(),
        "42 3.14 1,000,000 2-3 world. hello... hello-world -hello hello- phone’s",
        "3..14 hello-teh teh-hello hello--teh",
    );
    check(
        &russian(),
        "по-русски кто-то машина-лампа",
        "по-машине по-рускки",
    );
}

#[test]
fn turkish_keeps_its_two_letters_apart() {
    let dict = dictionary("SET UTF-8\nLANG tr_TR\n", "2\nışık\nizin\n");
    check(&dict, "Işık IŞIK İzin İZİN", "İşık Izin IZIN");
}

#[test]
fn compounds_use_their_places() {
    let dict = dictionary(
        "SET UTF-8\n\
         COMPOUNDMIN 3\n\
         COMPOUNDBEGIN b\n\
         COMPOUNDMIDDLE m\n\
         COMPOUNDEND e\n\
         ONLYINCOMPOUND o\n\
         COMPOUNDPERMITFLAG p\n\
         CHECKCOMPOUNDDUP\n\
         SFX S Y 1\n\
         SFX S 0 s/pbmo .\n\
         SFX N Y 1\n\
         SFX N 0 en/e .\n",
        "4\nArbeit/S\ntag/bme\nzimmer/beN\nhaus/o\n",
    );
    check(
        &dict,
        "Arbeit tag Arbeitstag Arbeitszimmer tagzimmer Arbeitstagzimmer",
        "Arbeits Arbeittag Arbeitzimmer haus tagtag zimmerhaus tagArbeit",
    );
}

#[test]
fn long_hungarian_compounds_follow_their_syllables() {
    let dict = dictionary(
        "SET UTF-8\n\
         LANG hu_HU\n\
         COMPOUNDFLAG Y\n\
         COMPOUNDWORDMAX 2 y\n\
         COMPOUNDROOT y\n\
         COMPOUNDSYLLABLE 6 aáeéiíoóöőuúüű\n\
         PFX X Y 2\n\
         PFX X 0 be .\n\
         PFX X 0 össze .\n\
         SFX K Y 4\n\
         SFX K 0 ok t\n\
         SFX K 0 okkal t\n\
         SFX K 0 beli t\n\
         SFX K 0 ak i\n\
         SFX S Y 3\n\
         SFX S 0 os/K t\n\
         SFX S 0 i/K t\n\
         SFX S 0 nyi/K t\n",
        "7\nvásárló/YX\nközpont/YyKS\nhivatal/Y\nalap/Y\nszik/Y\nkép/Y\nalapszik\n",
    );
    check(
        &dict,
        "bevásárlóközpont bevásárlóközpontok bevásárlóközpontokkal bevásárlóközponti bevásárlóközpontiak vásárlóközpontos",
        "bevásárlóvásárlóközpont bevásárlóközpontos bevásárlóközpontnyi összevásárlóközpontbeli",
    );
    check(
        &dict,
        "összevásárló bevásárlóhivatal",
        "összevásárlóhivatal",
    );
    check(
        &dict,
        "alapszik szikkép képalap szikképalap",
        "alapszikkép képalapszik",
    );
}

#[test]
fn hungarian_compounds_before_a_hyphen_have_fewer_rules() {
    let affixes = "SET UTF-8\n\
        LANG hu_HU\n\
        COMPOUNDFLAG Y\n\
        BREAK 2\n\
        BREAK -\n\
        BREAK –\n\
        COMPOUNDFORBIDFLAG %\n\
        COMPOUNDPERMITFLAG @\n\
        COMPOUNDWORDMAX 2\n\
        COMPOUNDSYLLABLE 6 aáeéiíoóöőuúüű\n\
        SFX S Y 1\n\
        SFX S 0 s/Y .\n\
        SFX K Y 2\n\
        SFX K 0 k/%@T .\n\
        SFX K 0 zik/T .\n\
        SFX T Y 1\n\
        SFX T 0 at .\n\n";
    let words = "11\nelektromos/F\nhálózati/G\nvörös/H\nfizetési/I\nautó/YK\noperáció/S\nrendszer/Y\ntöltő/Y%\nváz/Y\nautóváz\nírnyelv-\n";
    let dict = dictionary(affixes, words);
    check(
        &dict,
        "elektromosautó-töltő Hálózatirendszer-töltő VÖRÖSAUTÓ-VÁZ operációsrendszer-autó írnyelv-töltő váz-írnyelv-autó",
        "elektromosautó operációsrendszer írnyelv töltő-írnyelv",
    );
    check(
        &dict,
        "elektromosautórendszer-váz elektromosautóváz-töltő elektromosautótöltő-váz töltőautó-váz",
        "elektromostöltőautó-váz elektromosautótöltő fizetésiautó-váz töltő-elektromosautó elektromosautó–váz",
    );
    check(
        &dict,
        "vázautók vázautózik vázautózikat váz–autó",
        "vázautókat autókváz",
    );
    let non_hu = dictionary(&affixes.replace("hu_HU", "hun_HU"), words);
    check(&non_hu, "vázautó-töltő", "elektromosautó-váz írnyelv-töltő");
}

#[test]
fn replacements_forbid_a_compound_only_without_anchors() {
    let dict = dictionary(
        "SET UTF-8\n\
         COMPOUNDFLAG c\n\
         COMPOUNDPERMITFLAG p\n\
         CHECKCOMPOUNDREP\n\
         REP 6\n\
         REP ^ind ud\n\
         REP gang$ gænge\n\
         REP j g\n\
         REP e en\n\
         REP d t\n\
         REP g k\n\
         SFX E Y 2\n\
         SFX E 0 e/cp [^a]\n\
         SFX E a e/cp a\n",
        "15\nind/c\ngang/c\nudgang\nindgænge\nvej/c\nnet/c\nvegnet\nfod/c\nnot/E\ntype/c\nfodnoten\nmad/c\nmatnot\nuga/E\nfoduk\n",
    );
    check(
        &dict,
        "indgang vejgang fodnotetype fodugetype",
        "vejnet vejnettype madnotetype fodnote",
    );
}

#[test]
fn capitals_and_triple_letters_in_a_compound_and_hyphens_at_its_edges() {
    let dict = dictionary(
        "SET UTF-8\n\
         COMPOUNDFLAG c\n\
         CHECKCOMPOUNDCASE\n\
         CHECKCOMPOUNDTRIPLE\n\
         SIMPLIFIEDTRIPLE\n\
         FORCEUCASE u\n\
         BREAK 2\n\
         BREAK ^-\n\
         BREAK -$\n",
        "6\nball/c\nlauf/c\nNet/c\nstop-/c\nlau/c\nhut/cu\n",
    );
    check(
        &dict,
        "ballauf ballau Netlauf Ballhut stop-Net -ball ball-",
        "balllauf laufNet ballhut ball-lauf",
    );
}

#[test]
fn the_last_part_of_a_compound_takes_two_suffixes() {
    let affixes = "SET UTF-8\n\
        COMPOUNDMIN 3\n\
        COMPOUNDFLAG c\n\
        COMPOUNDPERMITFLAG p\n\
        SFX A Y 1\n\
        SFX A 0 er/Bcp .\n\
        SFX B Y 1\n\
        SFX B 0 s/cp .\n";
    let words = "3\nwork/Ac\nhome/c\nhelp/D\n";
    check(
        &dictionary(&format!("{affixes}SFX D Y 1\nSFX D 0 er/B .\n"), words),
        "homework homeworker homeworkers workerhome helpers",
        "workershome homehelpers",
    );
    check(
        &dictionary(&format!("{affixes}COMPOUNDMORESUFFIXES\n"), words),
        "homeworkers workershome",
        "",
    );
}

#[test]
fn compound_rules_read_numbers() {
    let dict = dictionary(
        "SET UTF-8\n\
         COMPOUNDMIN 1\n\
         ONLYINCOMPOUND c\n\
         COMPOUNDRULE 2\n\
         COMPOUNDRULE n*1t\n\
         COMPOUNDRULE n*mp\n",
        "6\n0/nm\n1/n1\n2/nm\n1th/tc\n2nd/pc\n1st/pc\n",
    );
    check(&dict, "22nd 101st 1011th 11th", "2th 2st1 nd st");
}

#[test]
fn capital_sharp_s() {
    let dict = dictionary(
        "SET UTF-8\n\
         CHECKSHARPS\n\
         KEEPCASE k\n\
         COMPOUNDFLAG c\n",
        "4\nstraße\nmaß/k\nFuß/c\nball/c\n",
    );
    check(
        &dict,
        "straße Straße STRASSE Maß MASS Fußball FUSSBALL",
        "strasse STRAßEN MASSE Fussball FUSBALL",
    );
}

#[test]
fn aliases_two_letter_flags_and_two_suffixes() {
    let dict = dictionary(
        "SET UTF-8\n\
         FLAG long\n\
         AF 2\n\
         AF AaBb\n\
         AF Cc\n\
         SFX Aa Y 1\n\
         SFX Aa 0 er/2 .\n\
         SFX Bb Y 1\n\
         SFX Bb 0 ing .\n\
         SFX Cc Y 1\n\
         SFX Cc 0 s .\n",
        "1\nwork/1\n",
    );
    check(
        &dict,
        "work worker workers working",
        "works workings workerer",
    );
}

#[test]
fn endings_of_a_circumfix_need_its_start() {
    let dict = dictionary(
        "SET UTF-8\n\
         CIRCUMFIX X\n\
         COMPOUNDFLAG c\n\
         PFX A Y 1\n\
         PFX A 0 ge/Xcp .\n\
         COMPOUNDPERMITFLAG p\n\
         SFX B Y 2\n\
         SFX B 0 t/XC .\n\
         SFX B 0 e/C .\n\
         SFX C Y 1\n\
         SFX C 0 n/X .\n",
        "2\nlach/AB\nhaus/c\n",
    );
    check(
        &dict,
        "lach lache lachen gelacht gelachtn gelach hausgelach hausgelachhaus",
        "lacht lachtn gelache gelachen hauslach",
    );
}

#[test]
fn ignored_letters_stay_in_conditions() {
    let dict = dictionary(
        "SET UTF-8\n\
         IGNORE ()]\n\
         SFX S Y 2\n\
         SFX S 0 en [^r]r\n\
         SFX S 0 s [rn]\n",
        "2\nmeer/S\ntafel/S\nvaar\n",
    );
    check(&dict, "meers meeren va(ar)", "vaaren tafels tafelen");
    let starts = dictionary(
        "SET UTF-8\nPFX P Y 2\nPFX P in im in[ao]\nPFX P 0 un [^i]\n",
        "2\ninact/P\nable/P\n",
    );
    check(&starts, "imact unable", "uninact imable act");
}

#[test]
fn flags_are_bytes_not_letters() {
    let bytes = |text: &str| -> Vec<u8> {
        text.as_bytes()
            .iter()
            .map(|&byte| match byte {
                0x71 => 0xE1,
                0x77 => 0xE2,
                _ => byte,
            })
            .collect()
    };
    let affixes = bytes("SET UTF-8\nSFX q Y 1\nSFX q 0 s .\nSFX w Y 1\nSFX w 0 t .\n");
    let words = bytes("2\ncat/q\ndog/w\n");
    let dict = Dictionary::read(&affixes, &words).expect("valid dictionary");
    check(&dict, "cats dogt", "catt dogs");
}

#[test]
fn old_encodings() {
    let mut affixes = b"SET KOI8-R\nSFX A Y 1\nSFX A ".to_vec();
    affixes.extend_from_slice(&[0xC1, 0x20, 0xD9, 0x20, 0x2E, 0x0A]);
    let words = [0x31, 0x0A, 0xCC, 0xC1, 0xCD, 0xD0, 0xC1, 0x2F, 0x41, 0x0A];
    let dict = Dictionary::read(&affixes, &words).expect("valid KOI8-R dictionary");
    check(&dict, "лампа лампы Лампа", "лампу");
    assert!(Dictionary::read(b"SET ISCII-DEVANAGARI\n", &words).is_none());
    let latin = Dictionary::read(&[], &[0x31, 0x0A, 0x63, 0x61, 0x66, 0xE9, 0x0A])
        .expect("valid Latin-1 dictionary");
    check(&latin, "café Café", "cafe");
}

#[test]
fn byte_order_mark_comments_and_windows_lines() {
    let mut affixes = vec![0xEF, 0xBB, 0xBF];
    affixes.extend_from_slice(
        b"SET UTF-8\r\n# a comment\r\nSFX S Y 1 # plural\r\nSFX S 0 s . # all\r\n",
    );
    let mut words = vec![0xEF, 0xBB, 0xBF];
    words.extend_from_slice(b"2\r\ncat/S po:noun\r\nand\\/or\r\n");
    let dict = Dictionary::read(&affixes, &words).expect("valid BOM dictionary");
    check(&dict, "cat cats and/or", "ands S");
}

#[test]
fn flags_of_patterns_can_be_any_letter() {
    let dict = dictionary(
        "SET UTF-8\n\
         FLAG UTF-8\n\
         COMPOUNDMIN 1\n\
         COMPOUNDRULE 1\n\
         COMPOUNDRULE д*(ж)\n",
        "2\n1/д\nth/ж\n",
    );
    check(&dict, "1th 11th", "th1 1th1");
}

#[test]
fn rule_table_of_repeated_endings_has_a_limit() {
    let rules = (0..6_000)
        .map(|i| format!("SFX A 0 a/AB [a{i}]"))
        .collect::<Vec<_>>()
        .join("\n");
    let more = (0..6_000)
        .map(|i| format!("SFX B 0 a/BA [a{i}]"))
        .collect::<Vec<_>>()
        .join("\n");
    let pairs = (0..4_000)
        .map(|i| format!("REP a {i}a"))
        .collect::<Vec<_>>()
        .join("\n");
    let dict = dictionary(
        &format!(
            "SET UTF-8\nTRY ab\nCHECKCOMPOUNDREP\nCOMPOUNDFLAG C\nCOMPOUNDMIN 1\n\
             REP 4000\n{pairs}\nSFX A Y 6000\n{rules}\nSFX B Y 6000\n{more}\n"
        ),
        "3\na/ABC\naa/ABC\naab/BC\n",
    );
    let word = format!("{}x", "a".repeat(60));
    let start = Instant::now();
    assert!(dict.accepts(&word));
    let _ = dict.suggestions(&word, 8);
    assert!(start.elapsed().as_secs_f64() < 8.0);
}

#[test]
fn long_word_of_repeated_parts_has_a_limit() {
    let dict = dictionary(
        "SET UTF-8\n\
         COMPOUNDMIN 1\n\
         COMPOUNDFLAG c\n\
         COMPOUNDRULE 2\n\
         COMPOUNDRULE a*b*a*b*a*b*x\n\
         COMPOUNDRULE b*a*b*a*x\n",
        "6\na/cab\naa/cab\naaa/cab\naaaa/cab\naaaaa/cab\nx/x\n",
    );
    let start = Instant::now();
    let _ = dict.accepts(&format!("{}b", "a".repeat(127)));
    let _ = dict.accepts(&format!("{}b", "-".repeat(126)));
    let _ = dict.suggestions(&format!("{}b", "a".repeat(60)), 8);
    assert!(start.elapsed().as_secs_f64() < 8.0);
}

#[test]
fn long_rows_of_spaces_are_read_once() {
    let start = Instant::now();
    let spaces = " ".repeat(300_000);
    let dict = dictionary(
        "SET UTF-8\n",
        &format!("2\na{spaces}b\ncat{spaces}po:noun\n"),
    );
    assert!(dict.accepts("cat"));
    assert!(start.elapsed().as_secs_f64() < 5.0);
}

#[test]
fn many_flags_and_breaks_have_a_limit() {
    let flags = (1..=60_000)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let endings = vec!["SFX 65001 0 a ."; 1_000].join("\n");
    let first = dictionary(
        &format!(
            "SET UTF-8\nFLAG num\nAF 1\nAF {flags}\nCOMPOUNDMIN 1\nCOMPOUNDFLAG 1\n\
             SFX 65001 Y 1000\n{endings}\n"
        ),
        "2\na/1\naa/1\n",
    );
    let breaks = (0..60)
        .map(|i| format!("BREAK {}", ["a", "^a", "a$"][i % 3]))
        .collect::<Vec<_>>()
        .join("\n");
    let second = dictionary(&format!("SET UTF-8\nBREAK 60\n{breaks}\n"), "1\nb\n");
    let word = "a".repeat(127);
    let start = Instant::now();
    let _ = first.accepts(&format!("{word}x"));
    let _ = second.accepts(&word);
    assert!(start.elapsed().as_secs_f64() < 5.0);
}

#[test]
fn deep_words_fit_a_small_stack() {
    let rules = "SET UTF-8\nTRY ab\nMAP 1\nMAP ab(aa)(bb)\nCOMPOUNDMIN 1\nCOMPOUNDFLAG c\n\
        CHECKCOMPOUNDREP\nREP 1\nREP a aa\nSIMPLIFIEDTRIPLE\nCOMPOUNDRULE 1\nCOMPOUNDRULE a*b*x\n\
        BREAK 3\nBREAK -\nBREAK ^-\nBREAK -$\nPFX P Y 1\nPFX P 0 a/PS .\nSFX S Y 1\nSFX S 0 a/SP .\n";
    let dict = dictionary(rules, "3\na/cabPS\nb/cab\nx/x\n");
    let handle = std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(move || {
            for word in [
                format!("{}z", "a".repeat(127)),
                format!("{}z", "ab".repeat(63)),
                format!("{}z", "-".repeat(126)),
                format!("{}z", "a-".repeat(63)),
            ] {
                let _ = dict.accepts(&word);
                let _ = dict.suggestions(&word, 8);
            }
        })
        .expect("spawn thread");
    handle.join().expect("thread finished cleanly");
}

#[test]
fn cut_files() {
    let affixes = b"SET UTF-8\nAF 1\nAF 1\nPFX\nSFX A Y 9999\nSFX A 0\nSFX A 0 /\n\
        SFX A 0 a/9 [\nREP\nREP 2\nREP ^$ x\nMAP 1\nMAP (((\nCOMPOUNDRULE 1\n\
        COMPOUNDRULE (((\nBREAK 1\nBREAK ^\nICONV 1\nICONV _ _\nCHECKCOMPOUNDPATTERN 1\n\
        CHECKCOMPOUNDPATTERN / /\n";
    let words = b"99999999999999999999\n/\n//\nab/A/B\n\\/\n\t\nab ph:\nab ph:->\nab ph:x*\n";
    for end in 0..=affixes.len() {
        let Some(dict) = Dictionary::read(&affixes[..end], &words[..end.min(words.len())]) else {
            continue;
        };
        for word in ["", "ab", "aba", "-", "a-b-", "..", "ABA"] {
            let _ = dict.accepts(word);
            let _ = dict.suggestions(word, 8);
        }
    }
}

#[test]
fn random_damage_ends() {
    let affixes = b"SET UTF-8\nTRY ab\nCOMPOUNDFLAG C\nCOMPOUNDMIN 1\nCHECKCOMPOUNDREP\n\
        REP 2\nREP a b\nREP b ab\nPFX P Y 2\nPFX P 0 b/S .\nPFX P a 0/P [^b]\nSFX S Y 3\n\
        SFX S 0 a/SC .\nSFX S a b/S a\nSFX S b 0/P [ab]\nCOMPOUNDRULE 1\nCOMPOUNDRULE S*C?P*\n\
        BREAK 2\nBREAK a\nBREAK b$\n";
    let words = b"4\na/SC\nab/PSC\nbab/S\nb/C\n";
    let mut dice = Dice::new(0x5EED);
    for _ in 0..120 {
        let mut damaged = affixes.to_vec();
        let mut list = words.to_vec();
        let edits = dice.number(1, 7);
        for _ in 0..edits {
            let byte = dice.number(0, 256) as u8;
            if dice.bool() {
                let at = dice.number(0, damaged.len());
                damaged[at] = byte;
            } else {
                let at = dice.number(0, list.len());
                list[at] = byte;
            }
        }
        let Some(dict) = Dictionary::read(&damaged, &list) else {
            continue;
        };
        let _ = dict.accepts("abababababababababa");
        let _ = dict.suggestions("abbabx", 3);
    }
}

struct Ending {
    flag: char,
    strip: String,
    add: String,
    last: BTreeSet<char>,
    next: BTreeSet<char>,
    crosses: bool,
}

impl Ending {
    fn apply(&self, word: &str) -> Option<String> {
        if word.chars().count() <= self.strip.chars().count() || !word.ends_with(&self.strip) {
            return None;
        }
        let letter = word.chars().last()?;
        if !self.last.contains(&letter) {
            return None;
        }
        let base = &word[..word.len() - self.strip.len()];
        Some(format!("{base}{}", self.add))
    }
}

struct Start {
    flag: char,
    add: String,
    next: BTreeSet<char>,
    crosses: bool,
}

fn forms(
    stem: &str,
    flags: &BTreeSet<char>,
    endings: &[Ending],
    starts: &[Start],
) -> Vec<String> {
    let ended = |allowed: &BTreeSet<char>| -> Vec<(String, BTreeSet<char>, bool)> {
        let mut out = Vec::new();
        for ending in endings.iter().filter(|ending| allowed.contains(&ending.flag)) {
            let Some(one) = ending.apply(stem) else {
                continue;
            };
            let first_flags: BTreeSet<char> = flags.union(&ending.next).copied().collect();
            out.push((one.clone(), first_flags.clone(), ending.crosses));
            for other in endings
                .iter()
                .filter(|other| ending.next.contains(&other.flag))
            {
                if let Some(two) = other.apply(&one) {
                    let both_flags: BTreeSet<char> =
                        first_flags.union(&other.next).copied().collect();
                    out.push((two, both_flags, ending.crosses && other.crosses));
                }
            }
        }
        out
    };
    let mut result = vec![stem.to_string()];
    result.extend(ended(flags).into_iter().map(|(word, _, _)| word));
    for start in starts {
        if flags.contains(&start.flag) {
            result.push(format!("{}{stem}", start.add));
        }
        if start.crosses {
            let allowed: BTreeSet<char> = flags.union(&start.next).copied().collect();
            for (word, word_flags, crosses) in ended(&allowed) {
                if crosses && word_flags.contains(&start.flag) {
                    result.push(format!("{}{word}", start.add));
                }
            }
        }
    }
    result
}

#[test]
fn random_dictionary_accepts_exactly_its_forms() {
    let ab = ['a', 'b'];
    let abc = ['a', 'b', 'c'];
    let abcd = ['A', 'B', 'C', 'D'];
    let all_flags = ['A', 'B', 'C', 'D', 'P', 'Q'];
    let mut dice = Dice::new(0xF0F5);
    let mut known = 0;
    for _ in 0..40 {
        let mut endings = Vec::new();
        let mut starts = Vec::new();
        let mut stems: BTreeMap<String, BTreeSet<char>> = BTreeMap::new();
        for flag in abcd {
            let crosses = dice.number(0, 4) > 0;
            let count = dice.number(1, 5);
            for _ in 0..count {
                let strip = dice.word(&ab, 0, 2);
                let last: BTreeSet<char> = if strip.is_empty() {
                    dice.word(&abc, 1, 3).chars().collect()
                } else {
                    strip.chars().collect()
                };
                endings.push(Ending {
                    flag,
                    strip,
                    add: dice.word(&abc, 1, 3),
                    last,
                    next: dice.word(&all_flags, 0, 3).chars().collect(),
                    crosses,
                });
            }
        }
        for flag in ['P', 'Q'] {
            starts.push(Start {
                flag,
                add: dice.word(&abc, 1, 3),
                next: dice.word(&abcd, 0, 2).chars().collect(),
                crosses: dice.number(0, 4) > 0,
            });
        }
        for _ in 0..12 {
            let stem = dice.word(&abc, 1, 5);
            let set: BTreeSet<char> = dice.word(&all_flags, 0, 4).chars().collect();
            stems.insert(stem, set);
        }
        let mut valid = HashSet::new();
        for (stem, set) in &stems {
            valid.extend(forms(stem, set, &endings, &starts));
        }
        let format_flags = |set: &BTreeSet<char>| -> String {
            if set.is_empty() {
                String::new()
            } else {
                format!("/{}", set.iter().collect::<String>())
            }
        };
        let table = |name: &str, flag: char, crosses: bool, rows: &[String]| -> String {
            let cross = if crosses { "Y" } else { "N" };
            let mut out = format!("{name} {flag} {cross} {}\n", rows.len());
            for row in rows {
                out.push_str(&format!("{name} {flag} {row}\n"));
            }
            out
        };
        let mut rules = String::from("SET UTF-8\n");
        for flag in abcd {
            let own: Vec<&Ending> = endings
                .iter()
                .filter(|ending| ending.flag == flag)
                .collect();
            let rows: Vec<String> = own
                .iter()
                .map(|ending| {
                    let strip = if ending.strip.is_empty() {
                        "0"
                    } else {
                        &ending.strip
                    };
                    let cond: String = ending.last.iter().collect();
                    format!("{strip} {}{} [{cond}]", ending.add, format_flags(&ending.next))
                })
                .collect();
            rules.push_str(&table("SFX", flag, own[0].crosses, &rows));
        }
        for start in &starts {
            let row = format!("0 {}{} .", start.add, format_flags(&start.next));
            rules.push_str(&table("PFX", start.flag, start.crosses, &[row]));
        }
        let word_list: String = stems
            .iter()
            .map(|(stem, set)| format!("{stem}{}\n", format_flags(set)))
            .collect();
        let dict = dictionary(&rules, &word_list);
        let mut probes: BTreeSet<String> = valid.iter().cloned().collect();
        for _ in 0..800 {
            probes.insert(dice.word(&abc, 1, 9));
        }
        for word in probes {
            assert_eq!(
                dict.accepts(&word),
                valid.contains(&word),
                "mismatch for {word}\n{rules}{word_list}"
            );
        }
        known += valid.len();
    }
    assert!(known > 1_000);
}

#[test]
fn extra_edge_cases_for_case_flags_seams_and_fullstrip() {
    let apostrophes = dictionary("SET UTF-8\n", "3\nd'Artagnan\nO'Connor\nl'homme\n");
    check(
        &apostrophes,
        "d'Artagnan D'ARTAGNAN O'Connor O'CONNOR l'homme L'HOMME",
        "'ARTAGNAN ARTAGNAN'",
    );

    let warned = dictionary(
        "SET UTF-8\nWARN W\nFORBIDWARN\n",
        "2\nwarned/W\nplain\n",
    );
    check(&warned, "plain", "warned");

    let needs = dictionary(
        "SET UTF-8\nNEEDAFFIX N\nPFX P Y 1\nPFX P 0 un .\nPFX R Y 1\nPFX R 0 re/N .\nSFX S Y 1\nSFX S 0 ed .\nSFX Q Y 1\nSFX Q 0 s/N .\n",
        "2\nstem/NPSQ\nonly/NPRQ\n",
    );
    check(
        &needs,
        "unstem stemed unstemed unonly unonlys",
        "stem only onlys reonly reonlys",
    );

    let full = dictionary(
        "SET UTF-8\nFULLSTRIP\nPFX P Y 1\nPFX P a b a\nSFX S Y 1\nSFX S c d c\n",
        "2\na/P\nc/S\n",
    );
    check(&full, "a b c d", "e");

    let seams = dictionary(
        "SET UTF-8\n\
         COMPOUNDMIN 2\n\
         COMPOUNDFLAG c\n\
         FORCEUCASE U\n\
         CHECKCOMPOUNDPATTERN 3\n\
         CHECKCOMPOUNDPATTERN 0/A b\n\
         CHECKCOMPOUNDPATTERN a/A b/B\n\
         CHECKCOMPOUNDPATTERN xa yb xayb\n",
        "6\nma/cA\nbo/cB\nxa/c\nyb/c\nka/c\nzu/cU\n",
    );
    check(&seams, "xayb Kazu", "mabo kazu");

    let sharp_keep = dictionary(
        "SET UTF-8\nCHECKSHARPS\nKEEPCASE k\n",
        "2\nstraße/k\nmaße/k\n",
    );
    check(&sharp_keep, "straße Straße STRASSE", "STRAßE");

    let long_compound = dictionary(
        "SET UTF-8\nCOMPOUNDMIN 1\nCOMPOUNDFLAG c\n",
        "4\na/c\naa/c\nab/c\nzz/c\n",
    );
    check(
        &long_compound,
        "abababababababababzz",
        "abababababababababzy",
    );

    let long_word = "x".repeat(129);
    assert!(english().accepts(&long_word));
    assert!(english().accepts(""));
    assert!(english().accepts("..."));
}

#[test]
fn encoding_named_drops_grapheme_extended_ascii() {
    assert!(Dictionary::read(b"SET UTF-8\xCC\x81\n", b"1\ncat\n").is_none());
    let dict_b = Dictionary::read(b"SET UTF-8A\xCC\x81\n", b"1\ncat\n").expect("UTF-8A+U+0301");
    assert!(dict_b.accepts("cat"));
    let dict_c =
        Dictionary::read("SET \u{0600}AUTF-8\n".as_bytes(), b"1\ncat\n").expect("Prepend+A");
    assert!(dict_c.accepts("cat"));
}

#[test]
fn repeated_bracket_condition_deduplicates_quickly() {
    let bang = "!".repeat(100_000);
    let aff = format!(
        "SET UTF-8\nCOMPOUNDMIN 1\nCOMPOUNDFLAG C\nSFX A Y 1\nSFX A 0 a/A [{bang}]\n"
    );
    let dict = dictionary(&aff, "4\nb/AC\na/C\naa/C\naaa/C\n");
    let query = format!("b{}", "a".repeat(127));
    let start = Instant::now();
    assert!(dict.accepts(&query));
    assert!(start.elapsed().as_secs_f64() < 30.0);
    let aff2 = format!("SET UTF-8\nSFX A Y 1\nSFX A 0 s [a{bang}]\n");
    let dict2 = dictionary(&aff2, "2\nba/A\nbb/A\n");
    assert!(dict2.accepts("bas"));
    assert!(!dict2.accepts("bbs"));
}

#[test]
fn large_alias_with_many_cased_words_and_continued_affixes_finishes_quickly() {
    let flags = (1..=60_000)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let sfx_lines = "SFX 1 0 a/1 .\n".repeat(20_000);
    let aff = format!(
        "SET UTF-8\nFLAG num\nAF 1\nAF {flags}\nSFX 1 Y 20000\n{sfx_lines}"
    );
    let dic = format!("2000\n{}", "aB/1\n".repeat(2_000));
    let start = Instant::now();
    let dict = dictionary(&aff, &dic);
    assert!(dict.accepts("aB"));
    assert!(dict.accepts("AB"));
    assert!(start.elapsed().as_secs_f64() < 30.0);
}

#[test]
fn oversized_escaped_line_and_byte_flags_finish_quickly() {
    let escaped = "\\/".repeat(50_000);
    let many_flags = "A".repeat(100_000);
    let dic = format!("3\n{escaped}\na/{many_flags}\ncat\n");
    let start = Instant::now();
    let dict = dictionary("SET UTF-8\nSFX A Y 1\nSFX A 0 s .\n", &dic);
    assert!(dict.accepts("cat"));
    assert!(dict.accepts("as"));
    assert!(start.elapsed().as_secs_f64() < 30.0);
}

#[test]
fn checker_reuses_reader_and_handles_raw_utf16() {
    let dict = english();
    let mut checker = dict.checker();
    let utf16 = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
    assert!(checker.accepts(&utf16("world")));
    assert!(checker.accepts(&utf16("worlds")));
    assert!(checker.accepts(&utf16("London")));
    assert!(checker.accepts(&utf16("hello-world")));
    assert!(!checker.accepts(&utf16("undoubted")));
    assert!(!checker.accepts(&utf16("teh")));
    assert!(!checker.accepts(&[0xD800, 0x0061, 0xDC00]));

    let tired_sfx_a = (0..120)
        .map(|i| format!("SFX A 0 k/AB [k{i}]"))
        .collect::<Vec<_>>()
        .join("\n");
    let tired_sfx_b = (0..120)
        .map(|i| format!("SFX B 0 k/BA [k{i}]"))
        .collect::<Vec<_>>()
        .join("\n");
    let tired_aff = format!(
        "SET UTF-8\nCOMPOUNDMIN 1\nCOMPOUNDFLAG c\nSFX A Y 120\n{tired_sfx_a}\nSFX B Y 120\n{tired_sfx_b}\n"
    );
    let tired = dictionary(&tired_aff, "2\nk/cAB\nkk/cAB\n");
    let mut tired_checker = tired.checker();
    let mut word = vec![b'k' as u16; 40];
    word.push(b'q' as u16);
    assert!(tired_checker.accepts(&word));
}

#[test]
fn word_file_limit_is_64_mib_and_affix_limit_stays_16_mib() {
    let aff = b"SET UTF-8\nLANG tr_TR\n";
    let mut at_limit = vec![b' '; Dictionary::LARGEST_WORD_FILE];
    let head = "2\nışık\ncat".as_bytes();
    at_limit[..head.len()].copy_from_slice(head);
    let dict = Dictionary::read(aff, &at_limit).expect("64 MiB word file is accepted");
    assert_eq!(dict.word_count(), 2);
    assert!(dict.accepts("cat"));
    assert!(dict.accepts("IŞIK"));
    assert!(!dict.accepts("İşık"));

    at_limit.push(b' ');
    assert!(Dictionary::read(aff, &at_limit).is_none());

    let mut over_affix = vec![b' '; (16 << 20) + 1];
    over_affix[..10].copy_from_slice(b"SET UTF-8\n");
    assert!(Dictionary::read(&over_affix, b"1\ncat\n").is_none());
}

#[test]
fn hostile_64_mib_word_files_end_cleanly() {
    let limit = Dictionary::LARGEST_WORD_FILE;

    let mut many_short = Vec::with_capacity(limit);
    while many_short.len() + 2 <= limit {
        many_short.extend_from_slice(b"a\n");
    }
    assert!(Dictionary::read(b"SET UTF-8\n", &many_short).is_none());

    let mut many_letters = Vec::with_capacity(limit / 2);
    let mut mixed = vec![b'a'; 125];
    mixed.extend_from_slice(b"B\n");
    for _ in 0..260_000 {
        many_letters.extend_from_slice(&mixed);
    }
    assert!(Dictionary::read(b"SET UTF-8\n", &many_letters).is_none());

    let endless_ascii = vec![b'a'; limit];
    let empty = Dictionary::read(b"SET UTF-8\n", &endless_ascii).expect("overlong word skipped");
    assert_eq!(empty.word_count(), 0);

    let mut ignore_overlong = vec![b'a'; limit];
    ignore_overlong[0] = b'\\';
    ignore_overlong[1] = b'/';
    let ignored_empty = Dictionary::read(b"SET UTF-8\nIGNORE !\n", &ignore_overlong)
        .expect("overlong word with IGNORE skipped");
    assert_eq!(ignored_empty.word_count(), 0);

    let mut ignore_chunks = Vec::new();
    ignore_chunks.extend_from_slice(b"2\n");
    ignore_chunks.extend_from_slice(&vec![b'!'; 510]);
    ignore_chunks.extend_from_slice("é".as_bytes());
    ignore_chunks.extend_from_slice(&vec![b'!'; 509]);
    ignore_chunks.extend_from_slice(b"\\/");
    ignore_chunks.extend_from_slice(&vec![b'!'; 509]);
    ignore_chunks.extend_from_slice("ş\ncat\n".as_bytes());
    let chunked =
        Dictionary::read(b"SET UTF-8\nIGNORE !\n", &ignore_chunks).expect("chunked IGNORE word");
    assert!(chunked.accepts("é/ş"));
    assert!(chunked.accepts("cat"));

    let mut endless_ph = vec![b'x'; limit];
    endless_ph[..5].copy_from_slice(b"a\tph:");
    let ph_dict = Dictionary::read(b"SET UTF-8\n", &endless_ph).expect("long ph field skipped");
    assert!(ph_dict.accepts("a"));

    let mut byte_flags = vec![b'A'; limit];
    byte_flags[..2].copy_from_slice(b"a/");
    let byte_dict = Dictionary::read(b"SET UTF-8\nSFX A Y 1\nSFX A 0 s .\n", &byte_flags)
        .expect("long byte flags");
    assert!(byte_dict.accepts("as"));

    let mut long_flags = vec![b'A'; limit];
    long_flags[..2].copy_from_slice(b"a/");
    let long_dict = Dictionary::read(
        b"SET UTF-8\nFLAG long\nSFX AA Y 1\nSFX AA 0 s .\n",
        &long_flags,
    )
    .expect("long 2-byte flags");
    assert!(long_dict.accepts("as"));

    let mut num_flags = Vec::with_capacity(limit);
    num_flags.extend_from_slice(b"a/");
    while num_flags.len() + 2 <= limit {
        num_flags.extend_from_slice(b"1,");
    }
    num_flags.resize(limit, b'1');
    let num_dict = Dictionary::read(
        b"SET UTF-8\nFLAG num\nSFX 1 Y 1\nSFX 1 0 s .\n",
        &num_flags,
    )
    .expect("long num flags");
    assert!(num_dict.accepts("as"));

    let mut utf8_flags = Vec::with_capacity(limit);
    utf8_flags.extend_from_slice(b"a/");
    utf8_flags.extend(std::iter::repeat_n(b'b', 509));
    utf8_flags.extend_from_slice("ж".as_bytes());
    utf8_flags.resize(limit, b'b');
    let utf8_dict = Dictionary::read(
        "SET UTF-8\nFLAG UTF-8\nSFX ж Y 1\nSFX ж 0 s .\n".as_bytes(),
        &utf8_flags,
    )
    .expect("long utf8 flags");
    assert!(utf8_dict.accepts("as"));

    let mut many_sets = Vec::with_capacity(510_000 * 7);
    let mut made = 0usize;
    'sets: for a in 0..90u8 {
        for b in (a + 1)..90 {
            for c in (b + 1)..90 {
                for d in (c + 1)..90 {
                    many_sets.extend_from_slice(&[b'a', b'/', b'!' + a, b'!' + b, b'!' + c, b'!' + d, b'\n']);
                    made += 1;
                    if made == 510_000 {
                        break 'sets;
                    }
                }
            }
        }
    }
    assert!(Dictionary::read(b"SET UTF-8\n", &many_sets).is_none());

    let mut many_flags = Vec::with_capacity(510 * 64_003);
    for line in 0..510usize {
        many_flags.extend_from_slice(b"a/");
        for i in 0..32_000usize {
            let v = i + line * 15;
            many_flags.push(0x30 + (v % 200) as u8);
            many_flags.push(0x30 + (v / 200) as u8);
        }
        many_flags.push(b'\n');
    }
    assert!(Dictionary::read(b"SET UTF-8\nFLAG long\n", &many_flags).is_none());
}
