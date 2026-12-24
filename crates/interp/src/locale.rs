//! Locales (Stage 13b, ADR-0021): the formatting data of the locales SwiftPeek previews in.
//!
//! The data are the CLDR conventions Foundation applies on iOS (decimal and grouping
//! separators, native digits, percent and currency placement, month and weekday names, the
//! date patterns behind `Date.FormatStyle`'s `numeric` / `abbreviated` / `long` / `complete`
//! styles, 12 or 24 hour time). They are an approximation of ICU, enough for previews:
//! calendars other than the Gregorian one, plural rules and the `.dateTime` field builder in
//! other locales than `en_US` are not modelled.
//!
//! Every formatter of the interpreter produces the `en_US` form first; [`Locale::number`],
//! [`Locale::percent`] and [`Locale::currency`] rewrite it for the locale, and
//! [`Locale::date`] formats dates from the locale's patterns.

/// A locale's formatting data.
#[derive(Debug, PartialEq, Eq)]
pub struct Locale {
    /// Identifier (`fr_FR`).
    pub id: &'static str,
    /// English name (menus, `capabilities`).
    pub name: &'static str,
    /// Written right to left (`LayoutDirection.rightToLeft` by default).
    pub rtl: bool,
    decimal: &'static str,
    group: &'static str,
    /// Integer digits from which grouping applies (Spanish groups from 5 digits).
    group_min: usize,
    /// Native digits, `None` for ASCII digits.
    digits: Option<[char; 10]>,
    /// Between a number and `%` (`""`, NBSP or NNBSP), and the percent sign.
    percent: (&'static str, &'static str),
    /// Currency symbol after the number (`1 234,50 €`) rather than before (`$1,234.50`).
    currency_after: bool,
    /// Between the symbol and the number.
    currency_gap: &'static str,
    months: [&'static str; 12],
    months_abbr: [&'static str; 12],
    weekdays: [&'static str; 7],
    weekdays_abbr: [&'static str; 7],
    /// Date patterns: `numeric`, `abbreviated`, `long`, `complete` (tokens `{d}`, `{dd}`,
    /// `{M}`, `{MM}`, `{MMM}`, `{MMMM}`, `{y}`, `{EEEE}`).
    patterns: [&'static str; 4],
    /// 24-hour time.
    h24: bool,
    /// AM / PM symbols, and what separates them from the time (they come before it in Chinese and
    /// Korean).
    ampm: (&'static str, &'static str, &'static str),
    /// Between a date and a time: after a numeric date, after the other styles.
    joiners: (&'static str, &'static str),
}

const NBSP: &str = "\u{a0}";
const NNBSP: &str = "\u{202f}";

const EN_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const EN_MONTHS_ABBR: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const EN_WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const EN_WEEKDAYS_ABBR: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// `en_US`, the default.
pub const EN_US: Locale = Locale {
    id: "en_US",
    name: "English (United States)",
    rtl: false,
    decimal: ".",
    group: ",",
    group_min: 4,
    digits: None,
    percent: ("", "%"),
    currency_after: false,
    currency_gap: "",
    months: EN_MONTHS,
    months_abbr: EN_MONTHS_ABBR,
    weekdays: EN_WEEKDAYS,
    weekdays_abbr: EN_WEEKDAYS_ABBR,
    patterns: [
        "{M}/{d}/{y}",
        "{MMM} {d}, {y}",
        "{MMMM} {d}, {y}",
        "{EEEE}, {MMMM} {d}, {y}",
    ],
    h24: false,
    ampm: ("AM", "PM", NNBSP),
    joiners: (", ", " at "),
};

const EN_GB: Locale = Locale {
    id: "en_GB",
    name: "English (United Kingdom)",
    patterns: [
        "{dd}/{MM}/{y}",
        "{d} {MMM} {y}",
        "{d} {MMMM} {y}",
        "{EEEE} {d} {MMMM} {y}",
    ],
    h24: true,
    ampm: ("am", "pm", NNBSP),
    ..EN_US
};

const FR_FR: Locale = Locale {
    id: "fr_FR",
    name: "French (France)",
    rtl: false,
    decimal: ",",
    group: NNBSP,
    group_min: 4,
    digits: None,
    percent: (NNBSP, "%"),
    currency_after: true,
    currency_gap: NBSP,
    months: [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ],
    months_abbr: [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ],
    weekdays: [
        "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
    ],
    weekdays_abbr: ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."],
    patterns: [
        "{dd}/{MM}/{y}",
        "{d} {MMM} {y}",
        "{d} {MMMM} {y}",
        "{EEEE} {d} {MMMM} {y}",
    ],
    h24: true,
    ampm: ("AM", "PM", " "),
    joiners: (" ", " à "),
};

const DE_DE: Locale = Locale {
    id: "de_DE",
    name: "German (Germany)",
    decimal: ",",
    group: ".",
    percent: (NBSP, "%"),
    months: [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
    months_abbr: [
        "Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.",
        "Dez.",
    ],
    weekdays: [
        "Sonntag",
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
    ],
    weekdays_abbr: ["So.", "Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa."],
    patterns: [
        "{dd}.{MM}.{y}",
        "{d}. {MMM} {y}",
        "{d}. {MMMM} {y}",
        "{EEEE}, {d}. {MMMM} {y}",
    ],
    joiners: (", ", " um "),
    ..FR_FR
};

const ES_ES: Locale = Locale {
    id: "es_ES",
    name: "Spanish (Spain)",
    decimal: ",",
    group: ".",
    group_min: 5,
    percent: (NBSP, "%"),
    months: [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ],
    months_abbr: [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
    ],
    weekdays: [
        "domingo",
        "lunes",
        "martes",
        "miércoles",
        "jueves",
        "viernes",
        "sábado",
    ],
    weekdays_abbr: ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"],
    patterns: [
        "{d}/{M}/{y}",
        "{d} {MMM} {y}",
        "{d} de {MMMM} de {y}",
        "{EEEE}, {d} de {MMMM} de {y}",
    ],
    joiners: (", ", ", "),
    ..FR_FR
};

const IT_IT: Locale = Locale {
    id: "it_IT",
    name: "Italian (Italy)",
    decimal: ",",
    group: ".",
    percent: ("", "%"),
    months: [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ],
    months_abbr: [
        "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
    ],
    weekdays: [
        "domenica",
        "lunedì",
        "martedì",
        "mercoledì",
        "giovedì",
        "venerdì",
        "sabato",
    ],
    weekdays_abbr: ["dom", "lun", "mar", "mer", "gio", "ven", "sab"],
    patterns: [
        "{d}/{M}/{y}",
        "{d} {MMM} {y}",
        "{d} {MMMM} {y}",
        "{EEEE} {d} {MMMM} {y}",
    ],
    joiners: (", ", " alle ore "),
    ..FR_FR
};

const PT_BR: Locale = Locale {
    id: "pt_BR",
    name: "Portuguese (Brazil)",
    decimal: ",",
    group: ".",
    percent: ("", "%"),
    currency_after: false,
    currency_gap: NBSP,
    months: [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    months_abbr: [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ],
    weekdays: [
        "domingo",
        "segunda-feira",
        "terça-feira",
        "quarta-feira",
        "quinta-feira",
        "sexta-feira",
        "sábado",
    ],
    weekdays_abbr: ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."],
    patterns: [
        "{dd}/{MM}/{y}",
        "{d} de {MMM} de {y}",
        "{d} de {MMMM} de {y}",
        "{EEEE}, {d} de {MMMM} de {y}",
    ],
    joiners: (", ", " às "),
    ..FR_FR
};

const JA_JP: Locale = Locale {
    id: "ja_JP",
    name: "Japanese (Japan)",
    months: [
        "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
    ],
    months_abbr: [
        "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
    ],
    weekdays: [
        "日曜日",
        "月曜日",
        "火曜日",
        "水曜日",
        "木曜日",
        "金曜日",
        "土曜日",
    ],
    weekdays_abbr: ["日", "月", "火", "水", "木", "金", "土"],
    patterns: [
        "{y}/{MM}/{dd}",
        "{y}/{MM}/{dd}",
        "{y}年{M}月{d}日",
        "{y}年{M}月{d}日 {EEEE}",
    ],
    h24: true,
    ampm: ("午前", "午後", ""),
    joiners: (" ", " "),
    ..EN_US
};

const ZH_CN: Locale = Locale {
    id: "zh_CN",
    name: "Chinese, Simplified (China)",
    months: [
        "一月",
        "二月",
        "三月",
        "四月",
        "五月",
        "六月",
        "七月",
        "八月",
        "九月",
        "十月",
        "十一月",
        "十二月",
    ],
    months_abbr: JA_JP.months_abbr,
    weekdays: [
        "星期日",
        "星期一",
        "星期二",
        "星期三",
        "星期四",
        "星期五",
        "星期六",
    ],
    weekdays_abbr: ["周日", "周一", "周二", "周三", "周四", "周五", "周六"],
    patterns: [
        "{y}/{M}/{d}",
        "{y}年{M}月{d}日",
        "{y}年{M}月{d}日",
        "{y}年{M}月{d}日 {EEEE}",
    ],
    h24: true,
    ampm: ("上午", "下午", ""),
    joiners: (" ", " "),
    ..EN_US
};

const ZH_TW: Locale = Locale {
    id: "zh_TW",
    name: "Chinese, Traditional (Taiwan)",
    months: JA_JP.months,
    weekdays_abbr: ["週日", "週一", "週二", "週三", "週四", "週五", "週六"],
    h24: false,
    ..ZH_CN
};

const KO_KR: Locale = Locale {
    id: "ko_KR",
    name: "Korean (South Korea)",
    months: [
        "1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월",
    ],
    months_abbr: [
        "1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월",
    ],
    weekdays: [
        "일요일",
        "월요일",
        "화요일",
        "수요일",
        "목요일",
        "금요일",
        "토요일",
    ],
    weekdays_abbr: ["일", "월", "화", "수", "목", "금", "토"],
    patterns: [
        "{y}. {M}. {d}.",
        "{y}년 {M}월 {d}일",
        "{y}년 {M}월 {d}일",
        "{y}년 {M}월 {d}일 {EEEE}",
    ],
    ampm: ("오전", "오후", " "),
    joiners: (" ", " "),
    ..EN_US
};

const AR: Locale = Locale {
    id: "ar",
    name: "Arabic",
    rtl: true,
    decimal: "٫",
    group: "٬",
    group_min: 4,
    digits: Some(['٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩']),
    percent: ("", "٪"),
    currency_after: true,
    currency_gap: NBSP,
    months: [
        "يناير",
        "فبراير",
        "مارس",
        "أبريل",
        "مايو",
        "يونيو",
        "يوليو",
        "أغسطس",
        "سبتمبر",
        "أكتوبر",
        "نوفمبر",
        "ديسمبر",
    ],
    months_abbr: [
        "يناير",
        "فبراير",
        "مارس",
        "أبريل",
        "مايو",
        "يونيو",
        "يوليو",
        "أغسطس",
        "سبتمبر",
        "أكتوبر",
        "نوفمبر",
        "ديسمبر",
    ],
    weekdays: [
        "الأحد",
        "الاثنين",
        "الثلاثاء",
        "الأربعاء",
        "الخميس",
        "الجمعة",
        "السبت",
    ],
    weekdays_abbr: [
        "الأحد",
        "الاثنين",
        "الثلاثاء",
        "الأربعاء",
        "الخميس",
        "الجمعة",
        "السبت",
    ],
    patterns: [
        "{d}/{M}/{y}",
        "{d} {MMM} {y}",
        "{d} {MMMM} {y}",
        "{EEEE}، {d} {MMMM} {y}",
    ],
    h24: false,
    ampm: ("ص", "م", " "),
    joiners: ("، ", " في "),
};

const HE_IL: Locale = Locale {
    id: "he_IL",
    name: "Hebrew (Israel)",
    rtl: true,
    decimal: ".",
    group: ",",
    group_min: 4,
    digits: None,
    percent: ("", "%"),
    currency_after: true,
    currency_gap: NBSP,
    months: [
        "ינואר",
        "פברואר",
        "מרץ",
        "אפריל",
        "מאי",
        "יוני",
        "יולי",
        "אוגוסט",
        "ספטמבר",
        "אוקטובר",
        "נובמבר",
        "דצמבר",
    ],
    months_abbr: [
        "בינו׳",
        "בפבר׳",
        "במרץ",
        "באפר׳",
        "במאי",
        "ביוני",
        "ביולי",
        "באוג׳",
        "בספט׳",
        "באוק׳",
        "בנוב׳",
        "בדצמ׳",
    ],
    weekdays: [
        "יום ראשון",
        "יום שני",
        "יום שלישי",
        "יום רביעי",
        "יום חמישי",
        "יום שישי",
        "יום שבת",
    ],
    weekdays_abbr: [
        "יום א׳",
        "יום ב׳",
        "יום ג׳",
        "יום ד׳",
        "יום ה׳",
        "יום ו׳",
        "שבת",
    ],
    patterns: [
        "{d}.{M}.{y}",
        "{d} {MMM} {y}",
        "{d} ב{MMMM} {y}",
        "{EEEE}, {d} ב{MMMM} {y}",
    ],
    h24: true,
    ampm: ("לפנה״צ", "אחה״צ", " "),
    joiners: (", ", " בשעה "),
};

/// Every supported locale, `en_US` first.
pub const ALL: [&Locale; 13] = [
    &EN_US, &EN_GB, &FR_FR, &DE_DE, &ES_ES, &IT_IT, &PT_BR, &JA_JP, &ZH_CN, &ZH_TW, &KO_KR, &AR,
    &HE_IL,
];

/// The locale of an identifier: exact (`fr_FR`, `fr-FR`), else by language (`fr`, `fr_CA`,
/// `ar_SA`, `iw`; `zh_Hant`, `zh_HK`: traditional Chinese); `None` for an unknown language.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static Locale> {
    let norm = id.trim().replace('-', "_");
    if let Some(l) = ALL.iter().find(|l| l.id.eq_ignore_ascii_case(&norm)) {
        return Some(l);
    }
    let lang = norm.split('_').next().unwrap_or("").to_ascii_lowercase();
    let lang = match lang.as_str() {
        "iw" => "he",
        "zh" => {
            // The script, else the one of the region.
            let next = norm.split('_').nth(1).unwrap_or("");
            let traditional = ["Hant", "HK", "MO"]
                .iter()
                .any(|t| next.eq_ignore_ascii_case(t));
            return Some(if traditional { &ZH_TW } else { &ZH_CN });
        }
        "en" if norm.len() > 2 && !norm.eq_ignore_ascii_case("en_US") => {
            // English outside the US: the British conventions (day first, 24 h).
            return Some(&EN_GB);
        }
        other => other,
    };
    ALL.iter()
        .find(|l| l.id.split('_').next() == Some(lang))
        .copied()
}

/// The parts of a date the patterns use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DateParts {
    pub(crate) year: i64,
    pub(crate) month: i64,
    pub(crate) day: i64,
    pub(crate) hour: i64,
    pub(crate) minute: i64,
    pub(crate) second: i64,
    /// 1 = Sunday.
    pub(crate) weekday: i64,
}

fn pick<'a>(list: &'a [&'a str], one_based: i64) -> &'a str {
    usize::try_from(one_based - 1)
        .ok()
        .and_then(|i| list.get(i))
        .copied()
        .unwrap_or("")
}

impl Locale {
    /// The language code (`fr`).
    #[must_use]
    pub fn language(&self) -> &'static str {
        self.id.split('_').next().unwrap_or(self.id)
    }

    /// AM and PM.
    pub(crate) fn am_pm(&self) -> (&'static str, &'static str) {
        (self.ampm.0, self.ampm.1)
    }

    /// Dates with a month name start with the day (`9 juin`).
    pub(crate) fn day_first(&self) -> bool {
        self.patterns[1].starts_with("{d")
    }

    /// 24-hour time.
    pub(crate) fn is_24_hour(&self) -> bool {
        self.h24
    }

    /// The month names (`Calendar.monthSymbols`), wide or abbreviated.
    #[must_use]
    pub fn month_names(&self, abbreviated: bool) -> &[&'static str; 12] {
        if abbreviated {
            &self.months_abbr
        } else {
            &self.months
        }
    }

    /// The weekday names, Sunday first, wide or abbreviated.
    #[must_use]
    pub fn weekday_names(&self, abbreviated: bool) -> &[&'static str; 7] {
        if abbreviated {
            &self.weekdays_abbr
        } else {
            &self.weekdays
        }
    }

    /// ASCII digits replaced by the locale's native digits.
    #[must_use]
    pub fn digits(&self, s: &str) -> String {
        match self.digits {
            None => s.to_owned(),
            Some(d) => s
                .chars()
                .map(|c| {
                    c.to_digit(10)
                        .and_then(|i| d.get(i as usize))
                        .copied()
                        .unwrap_or(c)
                })
                .collect(),
        }
    }

    /// An `en_US` number (`-1,234.5`, `∞`) in this locale's separators and digits.
    #[must_use]
    pub fn number(&self, en: &str) -> String {
        if self.id == EN_US.id {
            return en.to_owned();
        }
        let (int_part, frac) = en.split_once('.').map_or((en, None), |(i, f)| (i, Some(f)));
        let digits_only: String = int_part.chars().filter(char::is_ascii_digit).collect();
        let grouped = digits_only.len() >= self.group_min;
        let mut out = String::new();
        for c in int_part.chars() {
            match c {
                ',' if grouped => out.push_str(self.group),
                ',' => {}
                c => out.push(c),
            }
        }
        if let Some(f) = frac {
            out.push_str(self.decimal);
            out.push_str(f);
        }
        self.digits(&out)
    }

    /// An `en_US` percentage (`12.5%`) in this locale.
    #[must_use]
    pub fn percent(&self, en: &str) -> String {
        if self.id == EN_US.id {
            return en.to_owned();
        }
        let n = en.strip_suffix('%').unwrap_or(en);
        format!("{}{}{}", self.number(n), self.percent.0, self.percent.1)
    }

    /// A currency amount: `symbol` and the `en_US` number body (`1,234.50`), negative or
    /// not, placed for this locale.
    #[must_use]
    pub fn currency(&self, negative: bool, symbol: &str, en_body: &str) -> String {
        let sign = if negative { "-" } else { "" };
        let body = self.number(en_body);
        let symbol = symbol.trim_end_matches('\u{a0}');
        if self.currency_after {
            format!("{sign}{body}{}{symbol}", self.currency_gap)
        } else if self.id == EN_US.id && symbol.chars().all(char::is_alphabetic) {
            // `CHF 12.00`, `XYZ 1.00`: a code or alphabetic symbol keeps a space.
            format!("{sign}{symbol}{NBSP}{body}")
        } else {
            format!("{sign}{symbol}{}{body}", self.currency_gap)
        }
    }

    /// A time: `5:16 PM` / `17:16`, with seconds or not.
    pub(crate) fn time(&self, p: &DateParts, seconds: bool) -> String {
        let s = if self.h24 {
            if seconds {
                format!("{:02}:{:02}:{:02}", p.hour, p.minute, p.second)
            } else {
                format!("{:02}:{:02}", p.hour, p.minute)
            }
        } else {
            let h = match p.hour % 12 {
                0 => 12,
                h => h,
            };
            let ampm = if p.hour < 12 {
                self.ampm.0
            } else {
                self.ampm.1
            };
            let sep = self.ampm.2;
            let time = if seconds {
                format!("{h}:{:02}:{:02}", p.minute, p.second)
            } else {
                format!("{h}:{:02}", p.minute)
            };
            // `上午9:41`, `오전 9:41`.
            if matches!(self.language(), "zh" | "ko") {
                format!("{ampm}{sep}{time}")
            } else {
                format!("{time}{sep}{ampm}")
            }
        };
        self.digits(&s)
    }

    /// `date.formatted(date:time:)`: date style (`numeric`, `abbreviated`, `long`,
    /// `complete`) and time style (`shortened`, `standard`, `complete`).
    pub(crate) fn date(&self, p: &DateParts, date: Option<&str>, time: Option<&str>) -> String {
        let d = date.map(|style| {
            let pattern = match style {
                "numeric" => self.patterns[0],
                "abbreviated" => self.patterns[1],
                "long" => self.patterns[2],
                _ => self.patterns[3],
            };
            let s = pattern
                .replace("{EEEE}", pick(&self.weekdays, p.weekday))
                .replace("{MMMM}", pick(&self.months, p.month))
                .replace("{MMM}", pick(&self.months_abbr, p.month))
                .replace("{MM}", &format!("{:02}", p.month))
                .replace("{M}", &p.month.to_string())
                .replace("{dd}", &format!("{:02}", p.day))
                .replace("{d}", &p.day.to_string())
                .replace("{y}", &p.year.to_string());
            self.digits(&s)
        });
        let tm = time.map(|style| match style {
            "standard" => self.time(p, true),
            "complete" => format!("{} GMT", self.time(p, true)),
            _ => self.time(p, false),
        });
        match (d, tm) {
            (Some(d), Some(t)) => {
                let sep = if date == Some("numeric") {
                    self.joiners.0
                } else {
                    self.joiners.1
                };
                format!("{d}{sep}{t}")
            }
            (Some(d), None) => d,
            (None, Some(t)) => t,
            (None, None) => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wednesday 16 December 2026, 17:16:05.
    const P: DateParts = DateParts {
        year: 2026,
        month: 12,
        day: 16,
        hour: 17,
        minute: 16,
        second: 5,
        weekday: 4,
    };

    #[test]
    fn lookup_by_identifier_and_language() {
        assert_eq!(by_id("fr_FR").map(|l| l.id), Some("fr_FR"));
        assert_eq!(by_id("fr-CA").map(|l| l.id), Some("fr_FR"));
        assert_eq!(by_id("ar_SA").map(|l| l.id), Some("ar"));
        assert_eq!(by_id("iw").map(|l| l.id), Some("he_IL"));
        assert_eq!(by_id("en_AU").map(|l| l.id), Some("en_GB"));
        assert_eq!(by_id("en").map(|l| l.id), Some("en_US"));
        assert_eq!(by_id("xx_YY"), None);
        assert!(by_id("he").is_some_and(|l| l.rtl));
        for (id, expected) in [
            ("zh", "zh_CN"),
            ("zh-Hans", "zh_CN"),
            ("zh_Hans_HK", "zh_CN"),
            ("zh_SG", "zh_CN"),
            ("zh-Hant", "zh_TW"),
            ("zh_TW", "zh_TW"),
            ("zh_HK", "zh_TW"),
            ("ko", "ko_KR"),
        ] {
            assert_eq!(by_id(id).map(|l| l.id), Some(expected), "{id}");
        }
    }

    #[test]
    fn numbers_follow_the_separators() {
        assert_eq!(EN_US.number("1,234.5"), "1,234.5");
        assert_eq!(FR_FR.number("-1,234.5"), "-1\u{202f}234,5");
        assert_eq!(DE_DE.number("1,234,567"), "1.234.567");
        assert_eq!(ES_ES.number("1,234"), "1234");
        assert_eq!(ES_ES.number("12,345.25"), "12.345,25");
        assert_eq!(AR.number("1,234.5"), "١٬٢٣٤٫٥");
        assert_eq!(FR_FR.percent("50%"), "50\u{202f}%");
        assert_eq!(DE_DE.currency(false, "€", "1,234.50"), "1.234,50\u{a0}€");
        assert_eq!(PT_BR.currency(false, "R$", "9.90"), "R$\u{a0}9,90");
        assert_eq!(EN_US.currency(true, "$", "3.00"), "-$3.00");
    }

    #[test]
    fn dates_follow_the_patterns() {
        assert_eq!(
            EN_US.date(&P, Some("abbreviated"), Some("shortened")),
            "Dec 16, 2026 at 5:16\u{202f}PM"
        );
        assert_eq!(FR_FR.date(&P, Some("numeric"), None), "16/12/2026");
        assert_eq!(
            FR_FR.date(&P, Some("abbreviated"), Some("shortened")),
            "16 déc. 2026 à 17:16"
        );
        assert_eq!(
            DE_DE.date(&P, Some("complete"), None),
            "Mittwoch, 16. Dezember 2026"
        );
        assert_eq!(
            ES_ES.date(&P, Some("long"), None),
            "16 de diciembre de 2026"
        );
        assert_eq!(JA_JP.date(&P, Some("long"), None), "2026年12月16日");
        assert_eq!(
            ZH_CN.date(&P, Some("complete"), Some("shortened")),
            "2026年12月16日 星期三 17:16"
        );
        assert_eq!(ZH_CN.date(&P, Some("numeric"), None), "2026/12/16");
        assert_eq!(ZH_TW.date(&P, None, Some("shortened")), "下午5:16");
        assert_eq!(
            KO_KR.date(&P, Some("long"), Some("standard")),
            "2026년 12월 16일 오후 5:16:05"
        );
        assert_eq!(AR.date(&P, Some("numeric"), None), "١٦/١٢/٢٠٢٦");
        assert_eq!(HE_IL.date(&P, Some("long"), None), "16 בדצמבר 2026");
        assert_eq!(EN_GB.date(&P, None, Some("standard")), "17:16:05");
    }
}
