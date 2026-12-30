//! What a running project gets from crates.
//!
//! rawr cannot load a crate, and it cannot take a type with operators from
//! us. So the script defines `chrono`, `rust_decimal`, `uuid` and the date
//! picker's types itself, as modules by the same names, and has the real
//! crates do the work through the plain functions in [`exports`].
//!
//! Only the preview has these. The exported project uses the crates.

use crate::database::store::{self, Packed, Row};
use rawr_runtime::Exports;
use rust_decimal::Decimal;
use std::cell::RefCell;
use std::fmt::Write;

/// The stand-ins a script needs, going by what it mentions.
pub fn needed_by(code: &str) -> Vec<(&'static str, &'static str)> {
    let uses = |path: &str| code.contains(path);
    let picker = uses("date_picker::");
    let mut modules = Vec::new();
    if uses("store::") {
        modules.push(("store", STORE));
    }
    if uses("rust_decimal::") {
        modules.push(("rust_decimal", RUST_DECIMAL));
    }
    if uses("chrono::") || picker {
        modules.push(("chrono", CHRONO));
    }
    if uses("uuid::") {
        modules.push(("uuid", UUID));
    }
    if picker {
        modules.push(("widgets", DATE_PICKER));
    }
    modules
}

/// The functions the stand-ins call, as the module `native`.
pub fn exports() -> Exports {
    let mut native = Exports::new("native");
    native
        .add::<Halves>()
        .add::<decimal_parse>()
        .add::<decimal_op>()
        .add::<decimal_cmp>()
        .add::<decimal_text>()
        .add::<decimal_new>()
        .add::<decimal_round>()
        .add::<decimal_normal>()
        .add::<date_new>()
        .add::<date_parse>()
        .add::<date_part>()
        .add::<date_text>()
        .add::<time_parse>()
        .add::<time_text>()
        .add::<time_new>()
        .add::<now>()
        .add::<uuid_new>()
        .add::<uuid_parse>()
        .add::<uuid_text>()
        .add::<store_open>()
        .add::<store_next>()
        .add::<store_text>()
        .add::<store_is_empty>()
        .add::<store_give>()
        .add::<store_give_nothing>()
        .add::<store_change>()
        .add::<store_name>()
        .add::<store_unname>()
        .add::<store_forget>()
        .add::<store_has_name>()
        .add::<store_name_of>()
        .add::<pack_put>()
        .add::<pack_has>()
        .add::<pack_get>();
    native
}

/// The rows on their way into the script, and the values on their way out.
#[derive(Default)]
struct Crossing {
    tables: Vec<Vec<Row>>,
    table: usize,
    /// The number of the row after the one that is looked at.
    next: usize,
    given: Vec<Option<String>>,
}

thread_local!(static CROSSING: RefCell<Crossing> = RefCell::default());

/// Has these rows ready for the script to take.
pub fn hand_over(tables: Vec<Vec<Row>>) {
    CROSSING.set(Crossing { tables, ..Crossing::default() });
}

#[rawr_runtime::export]
pub fn store_open(table: i64) {
    CROSSING.with_borrow_mut(|all| (all.table, all.next) = (table as usize, 0));
}

#[rawr_runtime::export]
pub fn store_next() -> bool {
    CROSSING.with_borrow_mut(|all| {
        all.next += 1;
        all.tables.get(all.table).is_some_and(|table| all.next <= table.len())
    })
}

fn in_row<T: Default>(look: impl Fn(&Row) -> T) -> T {
    CROSSING.with_borrow(|all| {
        let row = all.tables.get(all.table).and_then(|table| table.get(all.next.wrapping_sub(1)));
        row.map(look).unwrap_or_default()
    })
}

#[rawr_runtime::export]
pub fn store_text(at: i64) -> String {
    in_row(|row| row.text(at as usize))
}

#[rawr_runtime::export]
pub fn store_is_empty(at: i64) -> bool {
    in_row(|row| row.is_empty(at as usize))
}

#[rawr_runtime::export]
pub fn store_give(value: String) {
    CROSSING.with_borrow_mut(|all| all.given.push(Some(value)));
}

#[rawr_runtime::export]
pub fn store_give_nothing() {
    CROSSING.with_borrow_mut(|all| all.given.push(None));
}

#[rawr_runtime::export]
pub fn store_change(sql: String) {
    store::change(&sql, CROSSING.with_borrow_mut(|all| std::mem::take(&mut all.given)));
}

#[rawr_runtime::export]
pub fn store_name(table: String, key: String, shown: String) {
    store::name(&table, key, shown);
}

#[rawr_runtime::export]
pub fn store_unname(table: String, key: String) {
    store::unname(&table, &key);
}

#[rawr_runtime::export]
pub fn store_forget(table: String) {
    store::forget(&table);
}

#[rawr_runtime::export]
pub fn store_has_name(table: String, key: String) -> bool {
    store::has_name(&table, &key)
}

#[rawr_runtime::export]
pub fn store_name_of(table: String, key: String) -> String {
    store::name_of(&table, &key)
}

#[rawr_runtime::export]
pub fn pack_put(all: String, name: String, value: String) -> String {
    let mut all = Packed::read(all);
    all.put(&name, value);
    all.text()
}

#[rawr_runtime::export]
pub fn pack_has(all: String, name: String) -> bool {
    Packed::read(all).has(&name)
}

#[rawr_runtime::export]
pub fn pack_get(all: String, name: String) -> String {
    Packed::read(all).get(&name)
}

/// The same as the module of this name in an exported project, but for what
/// the script has no part in.
const STORE: &str = r#"
mod store {
    pub struct Row {}
    impl Row {
        pub fn text(&self, at: i64) -> String { native::store_text(at) }
        pub fn is_empty(&self, at: i64) -> bool { native::store_is_empty(at) }
    }
    pub fn open(table: i64) { native::store_open(table) }
    pub fn next() -> bool { native::store_next() }
    pub fn change(sql: &str, values: Vec<Option<String>>) {
        for value in values {
            match value { Some(text) => native::store_give(text), None => native::store_give_nothing() }
        }
        native::store_change(sql.to_string());
    }
    pub fn name(table: &str, key: String, shown: String) { native::store_name(table.to_string(), key, shown); }
    pub fn unname(table: &str, key: &str) { native::store_unname(table.to_string(), key.to_string()); }
    pub fn forget(table: &str) { native::store_forget(table.to_string()); }
    pub fn has_name(table: &str, key: &str) -> bool { native::store_has_name(table.to_string(), key.to_string()) }
    pub fn name_of(table: &str, key: &str) -> String { native::store_name_of(table.to_string(), key.to_string()) }
    pub struct Packed { all: String }
    impl Packed {
        pub fn new() -> Packed { Packed { all: "{}".to_string() } }
        pub fn read(text: String) -> Packed { Packed { all: text } }
        pub fn put(&mut self, name: &str, value: String) { self.all = native::pack_put(self.all.clone(), name.to_string(), value); }
        pub fn has(&self, name: &str) -> bool { native::pack_has(self.all.clone(), name.to_string()) }
        pub fn get(&self, name: &str) -> String { native::pack_get(self.all.clone(), name.to_string()) }
        pub fn text(&self) -> String { self.all.clone() }
    }
}
"#;

/// A decimal is its sixteen bytes as two whole numbers, so that the script's
/// can be copied like the real one.
fn decimal(high: i64, low: i64) -> Decimal {
    let bits = (i128::from(high) << 64) | i128::from(low as u64);
    Decimal::deserialize(bits.to_be_bytes())
}

/// The way a decimal or an id gets back, if there is one.
#[rawr_runtime::export]
#[derive(Clone, Default)]
pub struct Halves {
    whole: Option<(i64, i64)>,
}

#[rawr_runtime::export]
impl Halves {
    pub fn is_none(&self) -> bool {
        self.whole.is_none()
    }

    pub fn high(&self) -> i64 {
        self.whole.map_or(0, |(high, _)| high)
    }

    pub fn low(&self) -> i64 {
        self.whole.map_or(0, |(_, low)| low)
    }
}

fn halves(value: Decimal) -> Halves {
    let bits = i128::from_be_bytes(value.serialize());
    Halves { whole: Some(((bits >> 64) as i64, bits as i64)) }
}

#[rawr_runtime::export]
pub fn decimal_parse(text: String) -> Halves {
    text.parse().map(halves).unwrap_or_default()
}

#[rawr_runtime::export]
pub fn decimal_op(op: String, ah: i64, al: i64, bh: i64, bl: i64) -> Halves {
    let (a, b) = (decimal(ah, al), decimal(bh, bl));
    let result = match op.as_str() {
        "+" => a.checked_add(b),
        "-" => a.checked_sub(b),
        "*" => a.checked_mul(b),
        "/" => a.checked_div(b),
        "%" => a.checked_rem(b),
        _ => None,
    };
    result.map(halves).unwrap_or_default()
}

#[rawr_runtime::export]
pub fn decimal_cmp(ah: i64, al: i64, bh: i64, bl: i64) -> i64 {
    decimal(ah, al).cmp(&decimal(bh, bl)) as i64
}

/// `places` is what `{:.2}` asks for, or less than nothing.
#[rawr_runtime::export]
pub fn decimal_text(high: i64, low: i64, places: i64) -> String {
    match usize::try_from(places) {
        Ok(places) => format!("{:.places$}", decimal(high, low)),
        Err(_) => decimal(high, low).to_string(),
    }
}

#[rawr_runtime::export]
pub fn decimal_new(num: i64, scale: i64) -> Halves {
    u32::try_from(scale)
        .ok()
        .and_then(|scale| Decimal::try_new(num, scale).ok())
        .map(halves)
        .unwrap_or_default()
}

#[rawr_runtime::export]
pub fn decimal_normal(high: i64, low: i64) -> Halves {
    halves(decimal(high, low).normalize())
}

#[rawr_runtime::export]
pub fn decimal_round(high: i64, low: i64, places: i64) -> Halves {
    halves(decimal(high, low).round_dp(places.max(0) as u32))
}

fn date(days: i64) -> chrono::NaiveDate {
    i32::try_from(days)
        .ok()
        .and_then(chrono::NaiveDate::from_num_days_from_ce_opt)
        .unwrap_or_default()
}

fn days(date: chrono::NaiveDate) -> i64 {
    use chrono::Datelike;
    i64::from(date.num_days_from_ce())
}

fn time(micros: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp_micros(micros).unwrap_or_default().naive_utc()
}

/// A format chrono does not know would panic in `to_string`.
fn written(text: impl std::fmt::Display) -> String {
    let mut out = String::new();
    match write!(out, "{text}") {
        Ok(()) => out,
        Err(_) => String::from("(unknown format)"),
    }
}

#[rawr_runtime::export]
pub fn date_new(year: i64, month: i64, day: i64) -> Option<i64> {
    chrono::NaiveDate::from_ymd_opt(year as i32, month as u32, day as u32).map(days)
}

#[rawr_runtime::export]
pub fn date_parse(text: String, format: String) -> Option<i64> {
    match format.as_str() {
        "" => text.parse().ok(),
        format => chrono::NaiveDate::parse_from_str(&text, format).ok(),
    }
    .map(days)
}

#[rawr_runtime::export]
pub fn date_part(value: i64, part: String) -> i64 {
    use chrono::Datelike;
    let date = date(value);
    match part.as_str() {
        "year" => i64::from(date.year()),
        "month" => i64::from(date.month()),
        _ => i64::from(date.day()),
    }
}

#[rawr_runtime::export]
pub fn date_text(value: i64, format: String) -> String {
    match format.as_str() {
        "" => date(value).to_string(),
        format => written(date(value).format(format)),
    }
}

#[rawr_runtime::export]
pub fn time_parse(text: String, format: String) -> Option<i64> {
    match format.as_str() {
        "" => text.parse().ok(),
        format => chrono::NaiveDateTime::parse_from_str(&text, format).ok(),
    }
    .map(|time: chrono::NaiveDateTime| time.and_utc().timestamp_micros())
}

#[rawr_runtime::export]
pub fn time_text(value: i64, format: String) -> String {
    match format.as_str() {
        "" => time(value).to_string(),
        "?" => format!("{:?}", time(value)),
        format => written(time(value).format(format)),
    }
}

#[rawr_runtime::export]
pub fn time_new(day: i64, hour: i64, minute: i64, second: i64) -> Option<i64> {
    date(day)
        .and_hms_opt(hour as u32, minute as u32, second as u32)
        .map(|time| time.and_utc().timestamp_micros())
}

#[rawr_runtime::export]
pub fn now() -> i64 {
    chrono::Local::now().naive_local().and_utc().timestamp_micros()
}

fn uuid_halves(id: uuid::Uuid) -> Halves {
    let (high, low) = id.as_u64_pair();
    Halves { whole: Some((high as i64, low as i64)) }
}

#[rawr_runtime::export]
pub fn uuid_new() -> Halves {
    uuid_halves(uuid::Uuid::new_v4())
}

#[rawr_runtime::export]
pub fn uuid_parse(text: String) -> Halves {
    uuid::Uuid::parse_str(&text).map(uuid_halves).unwrap_or_default()
}

#[rawr_runtime::export]
pub fn uuid_text(high: i64, low: i64) -> String {
    uuid::Uuid::from_u64_pair(high as u64, low as u64).to_string()
}

const RUST_DECIMAL: &str = r#"
mod rust_decimal {
    use std::cmp::Ordering;
    use std::fmt;
    use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Rem, RemAssign, Sub, SubAssign};

    #[derive(Debug, Clone, PartialEq)]
    pub struct Error { text: String }
    impl fmt::Display for Error { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.text) } }

    #[derive(Clone, Copy)]
    pub struct Decimal { high: i64, low: i64 }

    fn made(halves: native::Halves) -> Decimal {
        if halves.is_none() { panic!("a decimal went out of range, or was divided by zero"); }
        Decimal { high: halves.high(), low: halves.low() }
    }
    fn op(name: &str, a: Decimal, b: Decimal) -> Decimal { made(native::decimal_op(name.to_string(), a.high, a.low, b.high, b.low)) }
    fn checked(name: &str, a: Decimal, b: Decimal) -> Option<Decimal> {
        let halves = native::decimal_op(name.to_string(), a.high, a.low, b.high, b.low);
        if halves.is_none() { None } else { Some(made(halves)) }
    }

    impl Decimal {
        pub const ZERO: Decimal = Decimal { high: 0, low: 0 };
        pub const ONE: Decimal = Decimal { high: 16777216, low: 0 };
        pub fn new(num: i64, scale: u32) -> Self { made(native::decimal_new(num, scale as i64)) }
        pub fn is_zero(&self) -> bool { *self == Decimal::ZERO }
        pub fn is_sign_negative(&self) -> bool { *self < Decimal::ZERO }
        pub fn is_sign_positive(&self) -> bool { *self >= Decimal::ZERO }
        pub fn abs(&self) -> Decimal { if *self < Decimal::ZERO { -*self } else { *self } }
        pub fn round_dp(&self, places: u32) -> Decimal { made(native::decimal_round(self.high, self.low, places as i64)) }
        pub fn round(&self) -> Decimal { self.round_dp(0) }
        pub fn normalize(&self) -> Decimal { made(native::decimal_normal(self.high, self.low)) }
        pub fn min(self, other: Decimal) -> Decimal { if other < self { other } else { self } }
        pub fn max(self, other: Decimal) -> Decimal { if other > self { other } else { self } }
        pub fn checked_add(self, other: Decimal) -> Option<Decimal> { checked("+", self, other) }
        pub fn checked_sub(self, other: Decimal) -> Option<Decimal> { checked("-", self, other) }
        pub fn checked_mul(self, other: Decimal) -> Option<Decimal> { checked("*", self, other) }
        pub fn checked_div(self, other: Decimal) -> Option<Decimal> { checked("/", self, other) }
    }
    impl Default for Decimal { fn default() -> Self { Decimal::ZERO } }
    impl From<i32> for Decimal { fn from(n: i32) -> Self { made(native::decimal_parse(n.to_string())) } }
    impl From<i64> for Decimal { fn from(n: i64) -> Self { made(native::decimal_parse(n.to_string())) } }
    impl From<u32> for Decimal { fn from(n: u32) -> Self { made(native::decimal_parse(n.to_string())) } }
    impl From<u64> for Decimal { fn from(n: u64) -> Self { made(native::decimal_parse(n.to_string())) } }
    impl From<usize> for Decimal { fn from(n: usize) -> Self { made(native::decimal_parse(n.to_string())) } }
    impl PartialEq for Decimal { fn eq(&self, o: &Self) -> bool { native::decimal_cmp(self.high, self.low, o.high, o.low) == 0 } }
    impl Eq for Decimal {}
    impl Ord for Decimal {
        fn cmp(&self, o: &Self) -> Ordering { native::decimal_cmp(self.high, self.low, o.high, o.low).cmp(&0) }
    }
    impl PartialOrd for Decimal { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
    impl Add for Decimal { type Output = Decimal; fn add(self, o: Decimal) -> Decimal { op("+", self, o) } }
    impl Sub for Decimal { type Output = Decimal; fn sub(self, o: Decimal) -> Decimal { op("-", self, o) } }
    impl Mul for Decimal { type Output = Decimal; fn mul(self, o: Decimal) -> Decimal { op("*", self, o) } }
    impl Div for Decimal { type Output = Decimal; fn div(self, o: Decimal) -> Decimal { op("/", self, o) } }
    impl Rem for Decimal { type Output = Decimal; fn rem(self, o: Decimal) -> Decimal { op("%", self, o) } }
    impl Neg for Decimal { type Output = Decimal; fn neg(self) -> Decimal { op("-", Decimal::ZERO, self) } }
    impl AddAssign for Decimal { fn add_assign(&mut self, o: Decimal) { *self = op("+", *self, o); } }
    impl SubAssign for Decimal { fn sub_assign(&mut self, o: Decimal) { *self = op("-", *self, o); } }
    impl MulAssign for Decimal { fn mul_assign(&mut self, o: Decimal) { *self = op("*", *self, o); } }
    impl DivAssign for Decimal { fn div_assign(&mut self, o: Decimal) { *self = op("/", *self, o); } }
    impl RemAssign for Decimal { fn rem_assign(&mut self, o: Decimal) { *self = op("%", *self, o); } }
    impl std::str::FromStr for Decimal {
        type Err = Error;
        fn from_str(text: &str) -> Result<Self, Error> {
            let halves = native::decimal_parse(text.to_string());
            if halves.is_none() { Err(Error { text: "Invalid decimal".to_string() }) } else { Ok(made(halves)) }
        }
    }
    impl fmt::Display for Decimal {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let places = match f.precision() { Some(places) => places as i64, None => -1 };
            let text = native::decimal_text(self.high, self.low, places);
            match f.width() { Some(width) => write!(f, "{:>width$}", text), None => write!(f, "{}", text) }
        }
    }
    impl fmt::Debug for Decimal { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", native::decimal_text(self.high, self.low, -1)) } }
}
"#;

const CHRONO: &str = r#"
mod chrono {
    use std::fmt;
    use std::ops::{Add, Sub};

    #[derive(Debug, Clone, PartialEq)]
    pub struct ParseError { text: String }
    impl fmt::Display for ParseError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.text) } }
    fn unread() -> ParseError { ParseError { text: "input contains invalid characters".to_string() } }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub struct Duration { micros: i64 }
    impl Duration {
        pub fn weeks(n: i64) -> Self { Duration::days(n * 7) }
        pub fn days(n: i64) -> Self { Duration { micros: n * 86400000000 } }
        pub fn hours(n: i64) -> Self { Duration { micros: n * 3600000000 } }
        pub fn minutes(n: i64) -> Self { Duration { micros: n * 60000000 } }
        pub fn seconds(n: i64) -> Self { Duration { micros: n * 1000000 } }
        pub fn num_days(&self) -> i64 { self.micros / 86400000000 }
        pub fn num_hours(&self) -> i64 { self.micros / 3600000000 }
        pub fn num_minutes(&self) -> i64 { self.micros / 60000000 }
        pub fn num_seconds(&self) -> i64 { self.micros / 1000000 }
    }

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub struct NaiveDate { days: i64 }
    impl NaiveDate {
        pub fn from_ymd_opt(year: i32, month: u32, day: u32) -> Option<Self> {
            native::date_new(year as i64, month as i64, day as i64).map(|days| NaiveDate { days })
        }
        pub fn parse_from_str(text: &str, format: &str) -> Result<Self, ParseError> {
            match native::date_parse(text.to_string(), format.to_string()) { Some(days) => Ok(NaiveDate { days }), None => Err(unread()) }
        }
        pub fn format(&self, format: &str) -> String { native::date_text(self.days, format.to_string()) }
        pub fn year(&self) -> i32 { native::date_part(self.days, "year".to_string()) as i32 }
        pub fn month(&self) -> u32 { native::date_part(self.days, "month".to_string()) as u32 }
        pub fn day(&self) -> u32 { native::date_part(self.days, "day".to_string()) as u32 }
        pub fn and_hms_opt(&self, hour: u32, minute: u32, second: u32) -> Option<NaiveDateTime> {
            native::time_new(self.days, hour as i64, minute as i64, second as i64).map(|micros| NaiveDateTime { micros })
        }
        pub fn succ_opt(&self) -> Option<NaiveDate> { Some(NaiveDate { days: self.days + 1 }) }
        pub fn pred_opt(&self) -> Option<NaiveDate> { Some(NaiveDate { days: self.days - 1 }) }
    }
    impl Default for NaiveDate { fn default() -> Self { NaiveDate { days: 719163 } } }
    impl Add<Duration> for NaiveDate { type Output = NaiveDate; fn add(self, by: Duration) -> NaiveDate { NaiveDate { days: self.days + by.num_days() } } }
    impl Sub<Duration> for NaiveDate { type Output = NaiveDate; fn sub(self, by: Duration) -> NaiveDate { NaiveDate { days: self.days - by.num_days() } } }
    impl Sub<NaiveDate> for NaiveDate { type Output = Duration; fn sub(self, from: NaiveDate) -> Duration { Duration::days(self.days - from.days) } }
    impl std::str::FromStr for NaiveDate {
        type Err = ParseError;
        fn from_str(text: &str) -> Result<Self, ParseError> { NaiveDate::parse_from_str(text, "") }
    }
    impl fmt::Display for NaiveDate { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.pad(&native::date_text(self.days, String::new())) } }
    impl fmt::Debug for NaiveDate { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", native::date_text(self.days, String::new())) } }

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
    pub struct NaiveDateTime { micros: i64 }
    impl NaiveDateTime {
        pub fn parse_from_str(text: &str, format: &str) -> Result<Self, ParseError> {
            match native::time_parse(text.to_string(), format.to_string()) { Some(micros) => Ok(NaiveDateTime { micros }), None => Err(unread()) }
        }
        pub fn format(&self, format: &str) -> String { native::time_text(self.micros, format.to_string()) }
        pub fn date(&self) -> NaiveDate { NaiveDate { days: self.micros.div_euclid(86400000000) + 719163 } }
    }
    impl Add<Duration> for NaiveDateTime { type Output = NaiveDateTime; fn add(self, by: Duration) -> NaiveDateTime { NaiveDateTime { micros: self.micros + by.micros } } }
    impl Sub<Duration> for NaiveDateTime { type Output = NaiveDateTime; fn sub(self, by: Duration) -> NaiveDateTime { NaiveDateTime { micros: self.micros - by.micros } } }
    impl Sub<NaiveDateTime> for NaiveDateTime { type Output = Duration; fn sub(self, from: NaiveDateTime) -> Duration { Duration { micros: self.micros - from.micros } } }
    impl std::str::FromStr for NaiveDateTime {
        type Err = ParseError;
        fn from_str(text: &str) -> Result<Self, ParseError> { NaiveDateTime::parse_from_str(text, "") }
    }
    impl fmt::Display for NaiveDateTime { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.pad(&native::time_text(self.micros, String::new())) } }
    impl fmt::Debug for NaiveDateTime { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", native::time_text(self.micros, "?".to_string())) } }

    pub struct Now { micros: i64 }
    impl Now {
        pub fn naive_local(&self) -> NaiveDateTime { NaiveDateTime { micros: self.micros } }
        pub fn date_naive(&self) -> NaiveDate { self.naive_local().date() }
        pub fn format(&self, format: &str) -> String { self.naive_local().format(format) }
    }
    pub struct Local;
    impl Local { pub fn now() -> Now { Now { micros: native::now() } } }
}
"#;

const UUID: &str = r#"
mod uuid {
    use std::fmt;

    #[derive(Debug, Clone, PartialEq)]
    pub struct Error { text: String }
    impl fmt::Display for Error { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.text) } }

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
    pub struct Uuid { high: i64, low: i64 }
    impl Uuid {
        pub fn nil() -> Self { Uuid { high: 0, low: 0 } }
        pub fn new_v4() -> Self { let halves = native::uuid_new(); Uuid { high: halves.high(), low: halves.low() } }
        pub fn is_nil(&self) -> bool { self.high == 0 && self.low == 0 }
        pub fn parse_str(text: &str) -> Result<Self, Error> {
            let halves = native::uuid_parse(text.to_string());
            if halves.is_none() { Err(Error { text: "invalid UUID".to_string() }) } else { Ok(Uuid { high: halves.high(), low: halves.low() }) }
        }
    }
    impl std::str::FromStr for Uuid { type Err = Error; fn from_str(text: &str) -> Result<Self, Error> { Uuid::parse_str(text) } }
    impl fmt::Display for Uuid { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.pad(&native::uuid_text(self.high, self.low)) } }
    impl fmt::Debug for Uuid { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", native::uuid_text(self.high, self.low)) } }
}
"#;

/// The date picker's own types. `read` and `write` are only for the way in
/// and out.
const DATE_PICKER: &str = r#"
mod widgets {
    pub mod date_picker {
        pub use crate::chrono::NaiveDate as Date;
        use crate::chrono::NaiveDate;

        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum DateSelection { Single(Option<NaiveDate>), Range { start: Option<NaiveDate>, end: Option<NaiveDate> } }
        fn day(text: &str) -> Option<NaiveDate> { NaiveDate::parse_from_str(text, "%Y-%m-%d").ok() }
        fn text(day: &Option<NaiveDate>) -> String { match day { Some(day) => day.to_string(), None => String::new() } }
        impl DateSelection {
            pub fn single() -> Self { Self::Single(None) }
            pub fn with_date(date: NaiveDate) -> Self { Self::Single(Some(date)) }
            pub fn range() -> Self { Self::Range { start: None, end: None } }
            pub fn with_range(a: NaiveDate, b: NaiveDate) -> Self {
                if a <= b { Self::Range { start: Some(a), end: Some(b) } } else { Self::Range { start: Some(b), end: Some(a) } }
            }
            pub fn date(&self) -> Option<NaiveDate> { match self { Self::Single(day) => *day, Self::Range { start, .. } => *start } }
            pub fn is_range(&self) -> bool { matches!(self, Self::Range { .. }) }
            pub fn is_empty(&self) -> bool { match self { Self::Single(day) => day.is_none(), Self::Range { start, end } => start.is_none() && end.is_none() } }
            pub fn read(text: String) -> Self {
                let parts: Vec<String> = text.split('|').map(|part| part.to_string()).collect();
                if parts[0] == "range" { Self::Range { start: day(&parts[1]), end: day(&parts[2]) } } else { Self::Single(day(&parts[1])) }
            }
            pub fn write(&self) -> String {
                match self { Self::Single(day) => format!("single|{}", text(day)), Self::Range { start, end } => format!("range|{}|{}", text(start), text(end)) }
            }
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct TimeSelection { pub hour: u32, pub minute: u32 }
        impl TimeSelection {
            pub fn new(hour: u32, minute: u32) -> Self { Self { hour: if hour > 23 { 23 } else { hour }, minute: if minute > 59 { 59 } else { minute } } }
            pub fn read(minutes: i64) -> Self { Self::new((minutes / 60) as u32, (minutes % 60) as u32) }
            pub fn write(&self) -> String { (self.hour * 60 + self.minute).to_string() }
        }
    }
}
"#;
